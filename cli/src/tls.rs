//! Additional trust anchors for private certificate authorities.
//!
//! The CLI always verifies TLS. This module only *adds* roots from an operator
//! supplied PEM bundle so a private development CA (for example a local
//! `melodee.localhost` gateway) can be used without `--insecure`, without
//! disabling validation and without breaking the bundled public roots.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use reqwest::Certificate;
use reqwest::blocking::ClientBuilder;

/// Primary environment variable naming the PEM bundle of additional roots.
pub const ENV_CA_FILE: &str = "MELODEE_CA_FILE";
/// Alias accepted by the packaged launcher / container entrypoint.
pub const ENV_CA_BUNDLE: &str = "MELODEE_CA_BUNDLE";
/// Conventional OpenSSL/container trust-bundle variable, accepted as an
/// additional-roots source. It never replaces or disables verification.
pub const ENV_SSL_CERT_FILE: &str = "SSL_CERT_FILE";

static CONFIGURED: OnceLock<PathBuf> = OnceLock::new();

/// Record the `--ca-file` value for this process.
///
/// The environment variable remains supported when no flag is given.
pub fn configure(path: Option<PathBuf>) {
    if let Some(path) = path {
        let _ = CONFIGURED.set(path);
    }
}

/// Resolve the additional-roots bundle from the flag and accepted env names.
///
/// Precedence: `--ca-file`, then `MELODEE_CA_FILE`, then `MELODEE_CA_BUNDLE`,
/// then `SSL_CERT_FILE`. Every source is additive; there is deliberately no
/// variable, flag or environment setting that disables verification.
fn ca_file_from(
    flag: Option<PathBuf>,
    ca_file: Option<OsString>,
    ca_bundle: Option<OsString>,
    ssl_cert_file: Option<OsString>,
) -> Option<PathBuf> {
    if flag.is_some() {
        return flag;
    }
    [ca_file, ca_bundle, ssl_cert_file]
        .into_iter()
        .flatten()
        .find(|value| !value.is_empty())
        .map(PathBuf::from)
}

/// The CA bundle this process should trust, if any.
fn ca_file() -> Option<PathBuf> {
    if let Some(configured) = CONFIGURED.get() {
        return Some(configured.clone());
    }
    ca_file_from(
        None,
        std::env::var_os(ENV_CA_FILE),
        std::env::var_os(ENV_CA_BUNDLE),
        std::env::var_os(ENV_SSL_CERT_FILE),
    )
}

/// Parse every certificate in a PEM bundle.
///
/// Accepts concatenated certificates such as a root plus intermediate.
fn parse_bundle(path: &Path, pem: &[u8]) -> Result<Vec<Certificate>, String> {
    let text = std::str::from_utf8(pem)
        .map_err(|_| format!("{} is not a UTF-8 PEM file", path.display()))?;
    let mut certificates = Vec::new();
    for block in text.split("-----END CERTIFICATE-----") {
        if !block.contains("-----BEGIN CERTIFICATE-----") {
            continue;
        }
        let start = block.find("-----BEGIN CERTIFICATE-----").unwrap_or(0);
        let candidate = format!("{}-----END CERTIFICATE-----\n", &block[start..]);
        let certificate = Certificate::from_pem(candidate.as_bytes()).map_err(|error| {
            format!(
                "{} contains an invalid certificate: {error}",
                path.display()
            )
        })?;
        certificates.push(certificate);
    }
    if certificates.is_empty() {
        return Err(format!(
            "{} contains no PEM certificates (expected one or more CERTIFICATE blocks)",
            path.display()
        ));
    }
    Ok(certificates)
}

/// Build an HTTP client that keeps default verification and, when configured,
/// also trusts the operator's private CA.
///
/// # Errors
/// Returns a message for an unreadable or malformed CA bundle, or an invalid
/// client configuration. Certificate verification is never disabled.
pub fn client(timeout_secs: u64) -> Result<reqwest::blocking::Client, String> {
    let mut builder = ClientBuilder::new()
        .timeout(std::time::Duration::from_secs(timeout_secs))
        .connect_timeout(std::time::Duration::from_secs(timeout_secs.min(5)))
        .redirect(reqwest::redirect::Policy::none())
        .user_agent(concat!("melodee-cli/", env!("CARGO_PKG_VERSION")));
    if let Some(path) = ca_file() {
        let pem = std::fs::read(&path)
            .map_err(|error| format!("cannot read CA file {}: {error}", path.display()))?;
        for certificate in parse_bundle(&path, &pem)? {
            builder = builder.add_root_certificate(certificate);
        }
    }
    builder.build().map_err(|error| {
        format!("cannot initialize HTTP client (TLS trust or configuration): {error}")
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn additional_roots_precedence_is_explicit_and_additive() {
        let path = |value: &str| Some(OsString::from(value));
        assert_eq!(
            ca_file_from(
                Some(PathBuf::from("/flag.pem")),
                path("/a"),
                path("/b"),
                path("/c")
            ),
            Some(PathBuf::from("/flag.pem"))
        );
        assert_eq!(
            ca_file_from(None, path("/a"), path("/b"), path("/c")),
            Some(PathBuf::from("/a"))
        );
        assert_eq!(
            ca_file_from(None, None, path("/b"), path("/c")),
            Some(PathBuf::from("/b"))
        );
        assert_eq!(
            ca_file_from(None, None, None, path("/c")),
            Some(PathBuf::from("/c"))
        );
        assert_eq!(ca_file_from(None, None, None, None), None);
        // An empty forwarded variable is treated as unset, not as a path.
        assert_eq!(
            ca_file_from(None, Some(OsString::new()), path("/b"), None),
            Some(PathBuf::from("/b"))
        );
    }

    #[test]
    fn there_is_no_setting_that_disables_verification() {
        // The client is always built with reqwest's default certificate
        // verification; this test pins the absence of an opt-out in the module.
        let source = include_str!("tls.rs");
        // Split the needles so this test's own text cannot satisfy the search.
        assert!(!source.contains(concat!("danger_accept_invalid_", "certs")));
        assert!(!source.contains(concat!("danger_accept_invalid_", "hostnames")));
        assert!(!source.contains(concat!("tls_", "danger")));
        assert!(source.contains("add_root_certificate"));
    }

    #[test]
    fn empty_bundle_is_rejected_with_the_path() {
        let error = parse_bundle(Path::new("/tmp/empty.pem"), b"not a certificate").unwrap_err();
        assert!(error.contains("/tmp/empty.pem"), "{error}");
        assert!(error.contains("no PEM certificates"), "{error}");
    }
}
