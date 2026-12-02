//! Operator bootstrap command for an empty installation (A5).
//!
//! `melodee-api bootstrap` is a local administrative command: it requires the
//! configured database and prints the one-time challenge to standard output. The
//! challenge is never logged through `tracing`, never stored in cleartext and is
//! invalidated as soon as it is consumed or replaced.
//!
//! The command is idempotent in the safe direction: re-running it while a
//! bootstrap is pending replaces the challenge (the previous code stops working),
//! and a completed installation with a verified sign-in path is refused.

use crate::store::bootstrap::{self, BootstrapError};
use crate::{Database, Settings, config::ConfigError, store::StoreError};

/// Default challenge lifetime.
pub const DEFAULT_TTL_MINUTES: u64 = 30;
/// Maximum accepted challenge lifetime.
pub const MAX_TTL_MINUTES: u64 = 24 * 60;

/// Parsed bootstrap command options.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BootstrapOptions {
    /// Administrator display name.
    pub display_name: String,
    /// Challenge lifetime in minutes.
    pub ttl_minutes: u64,
    /// Explicitly re-open a completed but still pathless installation.
    pub reset: bool,
}

/// Usage text for the operator.
pub const USAGE: &str = "\
Usage: melodee-api bootstrap --name \"<administrator display name>\" [options]

Creates the first administrator account for an empty installation and prints a
one-time challenge. Complete the challenge at POST /api/v1/auth/bootstrap, then
enroll a passkey or verify a contact address with that session.

Options:
  --name <name>          Administrator display name (1-200 characters).
  --ttl-minutes <1-1440> Challenge lifetime, default 30.
  --reset                Re-open a completed installation that has no verified
                         sign-in path yet (recovery from an interrupted run).
  -h, --help             Show this help.
";

/// Parse bootstrap arguments.
///
/// # Errors
/// Returns a human-readable message for an invalid invocation.
pub fn parse_options(args: &[String]) -> Result<Option<BootstrapOptions>, String> {
    let mut display_name: Option<String> = None;
    let mut ttl_minutes = DEFAULT_TTL_MINUTES;
    let mut reset = false;
    let mut index = 0;
    while index < args.len() {
        match args[index].as_str() {
            "-h" | "--help" => return Ok(None),
            "--reset" => reset = true,
            "--name" => {
                index += 1;
                let value = args
                    .get(index)
                    .ok_or_else(|| "--name requires a value".to_owned())?;
                display_name = Some(value.trim().to_owned());
            }
            "--ttl-minutes" => {
                index += 1;
                let value = args
                    .get(index)
                    .ok_or_else(|| "--ttl-minutes requires a value".to_owned())?;
                ttl_minutes = value
                    .parse::<u64>()
                    .map_err(|_| "--ttl-minutes must be an integer".to_owned())?;
            }
            other => {
                return Err(format!("unknown bootstrap option {other:?}"));
            }
        }
        index += 1;
    }
    let Some(display_name) = display_name else {
        return Err("--name is required".to_owned());
    };
    if display_name.is_empty() || display_name.chars().count() > 200 {
        return Err("--name must be 1-200 characters".to_owned());
    }
    if ttl_minutes == 0 || ttl_minutes > MAX_TTL_MINUTES {
        return Err(format!("--ttl-minutes must be 1-{MAX_TTL_MINUTES}"));
    }
    Ok(Some(BootstrapOptions {
        display_name,
        ttl_minutes,
        reset,
    }))
}

/// Run the bootstrap command.
///
/// # Errors
/// Returns a human-readable message for configuration, migration or bootstrap
/// failure.
pub async fn run(settings: &Settings, options: &BootstrapOptions) -> Result<String, String> {
    let database = settings
        .database()
        .ok_or(ConfigError::EmptyValue {
            variable: crate::config::ENV_DATABASE_URL,
        })
        .map_err(|error| error.to_string())?;
    let db = Database::connect(database.expose())
        .await
        .map_err(|error: StoreError| error.to_string())?;
    db.apply_migrations()
        .await
        .map_err(|error: StoreError| error.to_string())?;
    let now = melodee_domain::reporting::Timestamp::from_millis(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |duration| {
                u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)
            }),
    );
    let challenge = bootstrap::provision(
        db.pool(),
        &options.display_name,
        now,
        options.ttl_minutes * 60 * 1_000,
        options.reset,
    )
    .await
    .map_err(|error| match error {
        BootstrapError::AlreadyComplete => {
            "the installation is already bootstrapped and has a verified sign-in path; \
             recover access through the normal account-recovery flow"
                .to_owned()
        }
        other => other.to_string(),
    })?;
    let base = settings.public_base_url().trim_end_matches('/');
    let resumed = if challenge.resumed {
        "resumed pending bootstrap; the previous challenge is no longer valid"
    } else {
        "installation initialized"
    };
    Ok(format!(
        "melodee-api bootstrap: {resumed}\n\
         Administrator account: {account}\n\
         Challenge valid for {minutes} minutes; it is shown once and stored only as a digest.\n\
         \n\
         Complete it in the Auth UI (browser session cookie):\n\
         \x20 POST {base}/api/v1/auth/bootstrap\n\
         \x20 Content-Type: application/json\n\
         \x20 {{\"code\":\"{code}\"}}\n\
         \n\
         Native client (bearer session):\n\
         \x20 curl -sS -X POST {base}/api/v1/auth/bootstrap \\\n\
         \x20   -H 'content-type: application/json' --data '{{\"code\":\"{code}\"}}'\n\
         \n\
         Then, with that session, enroll a passkey or verify a contact address so the\n\
         installation has a real sign-in path. Do not paste this challenge into logs.\n",
        account = challenge.account_id,
        minutes = options.ttl_minutes,
        code = challenge.code,
        base = base,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| (*value).to_owned()).collect()
    }

    #[test]
    fn help_and_validation_are_bounded() {
        assert_eq!(parse_options(&args(&["--help"])), Ok(None));
        assert!(parse_options(&args(&[])).is_err());
        assert!(parse_options(&args(&["--name", ""])).is_err());
        assert!(parse_options(&args(&["--name", "x", "--ttl-minutes", "0"])).is_err());
        assert!(parse_options(&args(&["--name", "x", "--ttl-minutes", "9999"])).is_err());
        assert!(parse_options(&args(&["--name", "x", "--unknown"])).is_err());
        assert_eq!(
            parse_options(&args(&[
                "--name",
                "Ada Admin",
                "--ttl-minutes",
                "15",
                "--reset"
            ])),
            Ok(Some(BootstrapOptions {
                display_name: "Ada Admin".to_owned(),
                ttl_minutes: 15,
                reset: true,
            }))
        );
    }
}
