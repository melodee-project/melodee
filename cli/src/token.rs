//! Bearer token acquisition for the C3 secured slice.
//!
//! C3 uses the upstream documented disposable automation credential only. Full
//! production authentication and persistent credential storage are C4. A token
//! may come from `MELODEE_AUTOMATION_TOKEN` (process-scoped, test/automation
//! convenience) or from a `--token-file` whose permissions are private on Unix.
//! The token is never accepted as a command-line value, stored in TOML, echoed
//! in a diagnostic, or written to stdout/stderr.

use crate::error::{CliError, Result};
use std::{env, fmt, fs, path::Path};

/// Environment variable carrying the automation token.
pub const TOKEN_ENV: &str = "MELODEE_AUTOMATION_TOKEN";
/// Source labels used in non-secret diagnostics.
pub const SOURCE_ENVIRONMENT: &str = "environment";
pub const SOURCE_FILE: &str = "token-file";
/// Upper bound for a token file and a token value.
const TOKEN_LIMIT: usize = 4096;

/// An opaque bearer token whose `Debug` output is redacted.
#[derive(Clone, PartialEq, Eq)]
pub struct Token(String);

impl Token {
    /// Validate a token value. The permitted character set is deliberately
    /// narrow: printable ASCII, no whitespace or control characters.
    pub fn parse(value: &str) -> Result<Self> {
        if value.len() < 16 || value.len() > TOKEN_LIMIT {
            return Err(CliError::config(format!(
                "automation token must be 16–{TOKEN_LIMIT} characters"
            )));
        }
        if !value.bytes().all(|byte| byte.is_ascii_graphic()) {
            return Err(CliError::config(
                "automation token contains whitespace or non-ASCII characters",
            ));
        }
        Ok(Self(value.to_owned()))
    }

    /// Borrow the token for a request header. Callers must never print it.
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Token {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("Token(<redacted>)")
    }
}

/// Describe an active explicit token source without reading the value.
pub fn source(explicit_file: Option<&Path>) -> Option<&'static str> {
    if explicit_file.is_some() {
        return Some(SOURCE_FILE);
    }
    std::env::var(TOKEN_ENV)
        .ok()
        .filter(|value| !value.trim().is_empty())
        .map(|_| SOURCE_ENVIRONMENT)
}

/// Resolve the token source. `--token-file` and the environment variable are
/// mutually exclusive to avoid silently picking one.
pub fn resolve(explicit_file: Option<&Path>) -> Result<Option<Token>> {
    let environment = env::var(TOKEN_ENV).ok();
    match (explicit_file, environment) {
        (Some(_), Some(_)) => Err(CliError::config(format!(
            "choose one token source: --token-file or {TOKEN_ENV}, not both"
        ))),
        (Some(path), None) => read_file(path).map(Some),
        (None, Some(value)) => {
            if value.trim().is_empty() {
                return Ok(None);
            }
            Token::parse(value.trim()).map(Some)
        }
        (None, None) => Ok(None),
    }
}

fn read_file(path: &Path) -> Result<Token> {
    let metadata =
        fs::symlink_metadata(path).map_err(|_| CliError::config("token file is not readable"))?;
    if !metadata.is_file() {
        return Err(CliError::config(
            "token file must be a regular file, not a symlink or directory",
        ));
    }
    if metadata.len() > TOKEN_LIMIT as u64 {
        return Err(CliError::config("token file exceeds the size limit"));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if metadata.permissions().mode() & 0o077 != 0 {
            return Err(CliError::config(
                "token file must not be group- or world-accessible (mode 0600)",
            ));
        }
    }
    let bytes = fs::read(path).map_err(|_| CliError::config("token file is not readable"))?;
    let text =
        std::str::from_utf8(&bytes).map_err(|_| CliError::config("token file is not UTF-8"))?;
    let value = text.trim_end_matches(['\r', '\n']);
    if value.is_empty() {
        return Err(CliError::config("token file is empty"));
    }
    Token::parse(value)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn token_values_are_redacted_and_strict() {
        let token = Token::parse("0123456789abcdef").unwrap();
        assert_eq!(format!("{token:?}"), "Token(<redacted>)");
        assert_eq!(token.expose(), "0123456789abcdef");
        assert!(Token::parse("short").is_err());
        assert!(Token::parse("0123456789abcde ").is_err());
        assert!(Token::parse("0123456789abcde\u{00e9}").is_err());
    }

    #[cfg(unix)]
    #[test]
    fn token_file_requires_private_permissions() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("token");
        let mut file = fs::File::create(&path).unwrap();
        file.write_all(b"0123456789abcdef\n").unwrap();
        file.flush().unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
        assert_eq!(read_file(&path).unwrap().expose(), "0123456789abcdef");
        fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
        assert!(read_file(&path).is_err());
        let link = dir.path().join("link");
        std::os::unix::fs::symlink(&path, &link).unwrap();
        assert!(read_file(&link).is_err());
    }
}
