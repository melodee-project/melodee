//! Database migration commands for operators and deployment preflight.
//!
//! `melodee-api migrate --check` inspects the schema without writing, detects an
//! edited or unknown applied migration, and lists pending versions. The normal
//! `melodee-api migrate` applies the compiled forward set. Containers can run the
//! check before replacing a binary and apply the migrations in an init job.

use std::fmt::Write as _;

use crate::{Database, Settings, config::ConfigError, store::migrate};

/// Usage text.
pub const USAGE: &str = "\
Usage: melodee-api migrate [--check] [--require-current]

Applies the compiled forward migrations, or with --check only reports the state.
--require-current fails when any compiled migration is pending (deployment gate).

";
/// Run the migration command.
///
/// # Errors
/// Returns a human-readable message for configuration, preflight or apply
/// failure.
pub async fn run(
    settings: &Settings,
    check: bool,
    require_current: bool,
) -> Result<String, String> {
    let database = settings
        .database()
        .ok_or(ConfigError::EmptyValue {
            variable: crate::config::ENV_DATABASE_URL,
        })
        .map_err(|error| error.to_string())?;
    let db = Database::connect(database.expose())
        .await
        .map_err(|error| error.to_string())?;
    if check {
        let preflight = migrate::preflight(db.pool())
            .await
            .map_err(|error| error.to_string())?;
        let mut report = format!(
            "melodee-api migrate: ledger {}, {} applied, {} pending\n",
            if preflight.ledger_present {
                "present"
            } else {
                "absent"
            },
            preflight.applied,
            preflight.pending.len()
        );
        for (version, description) in &preflight.pending {
            let _ = writeln!(report, "  pending {version:04} {description}");
        }
        if require_current && !preflight.pending.is_empty() {
            return Err(format!(
                "{} migration(s) are pending; run `melodee-api migrate` first",
                preflight.pending.len()
            ));
        }
        return Ok(report);
    }
    db.apply_migrations()
        .await
        .map_err(|error| error.to_string())?;
    let preflight = migrate::preflight(db.pool())
        .await
        .map_err(|error| error.to_string())?;
    Ok(format!(
        "melodee-api migrate: applied; {} migrations current, {} pending\n",
        preflight.applied,
        preflight.pending.len()
    ))
}
