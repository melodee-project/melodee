//! Additional trust anchors for private certificate authorities.
//!
//! The CLI always verifies TLS. This module only *adds* roots from an operator
//! supplied PEM bundle so a private development CA (for example a local
//! `melodee.localhost` gateway) can be used without `--insecure`, without
//! disabling validation and without breaking the bundled public roots.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use reqwest::Certificate;
use reqwest::blocking::ClientBuilder;

/// Environment variable naming the PEM bundle of additional roots.
pub const ENV_CA_FILE: &str = "MELODEE_CA_FILE";

static CONFIGURED: OnceLock<PathBuf> = OnceLock::new();

/// Record the `--ca-file` value for this process.
///
/// The environment variable remains supported when no flag is given.
pub fn configure(path: Option<PathBuf>) {
    if let Some(path) = path {
        let _ = CONFIGURED.set(path);
    }
}

/// The CA bundle this process should trust, if any.
fn ca_file() -> Option<PathBuf> {
    if let Some(configured) = CONFIGURED.get() {
        return Some(configured.clone());
    }
    std::env::var_os(ENV_CA_FILE)
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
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
    fn empty_bundle_is_rejected_with_the_path() {
        let error = parse_bundle(Path::new("/tmp/empty.pem"), b"not a certificate").unwrap_err();
        assert!(error.contains("/tmp/empty.pem"), "{error}");
        assert!(error.contains("no PEM certificates"), "{error}");
    }
}
