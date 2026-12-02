//! Operator command that initialises and registers a Storage Volume (STO-01).
//!
//! This is the supported fresh-install registration path. It is deliberately a
//! local administrative command, not an HTTP route: before the first volume is
//! registered there is no authenticated session that could authorize a remote
//! call, and a browser request must never be able to point the Catalog at an
//! arbitrary filesystem path.
//!
//! The command is idempotent and never destroys state:
//!
//! * an existing `.melodee-volume` marker wins over a generated identifier, so a
//!   re-run cannot silently re-identify a mounted volume;
//! * an existing row for the same `mount_path` is reported instead of replaced;
//! * the mount point itself must already exist — a missing NAS mount is never
//!   turned into an empty volume.

use std::fs;
use std::path::{Path, PathBuf};

use melodee_domain::public_id::{PublicId, kind};

use crate::config::{ConfigError, ENV_DATABASE_URL};
use crate::storage::{MARKER_FILE, Volume};
use crate::store::storage::{NewVolume, register_volume};
use crate::{Database, Settings};

/// Parsed `storage init` options.
#[derive(Debug, Clone)]
pub struct StorageInitOptions {
    /// Display name (1-200 characters).
    pub name: String,
    /// Volume kind (`local`, `nas`, `nfs`, `other`).
    pub kind: String,
    /// Absolute mount path that must already exist.
    pub mount: PathBuf,
    /// Explicit identity, normally taken from the on-disk marker.
    pub public_id: Option<PublicId<kind::StorageVolume>>,
}

/// Usage text for the operator.
pub const USAGE: &str = "\
Usage: melodee-api storage init --name \"<display name>\" --mount <absolute path> [options]

Initialises the volume layout (<mount>/objects, <mount>/.staging) and identity
marker, then registers the volume so the API can store protected objects and
ingest media. Safe to re-run: the on-disk marker decides the identity.

Options:
  --name <name>          Volume display name (1-200 characters).
  --mount <path>         Existing absolute mount path.
  --kind <kind>          local (default), nas, nfs or other.
  --public-id <uuid>     Adopt this identity instead of a generated/marker one.
  -h, --help             Show this help.

The API loads volumes at startup: restart it after registering the first volume.
";

const KINDS: [&str; 4] = ["local", "nas", "nfs", "other"];

/// Parse `storage` arguments.
///
/// # Errors
/// Returns a human-readable message for an invalid invocation.
pub fn parse_options(args: &[String]) -> Result<Option<StorageInitOptions>, String> {
    let Some(subcommand) = args.first() else {
        return Ok(None);
    };
    if subcommand == "-h" || subcommand == "--help" {
        return Ok(None);
    }
    if subcommand != "init" {
        return Err(format!(
            "unknown storage subcommand {subcommand:?}; expected `init`"
        ));
    }
    let mut name: Option<String> = None;
    let mut kind = "local".to_owned();
    let mut mount: Option<PathBuf> = None;
    let mut public_id: Option<PublicId<kind::StorageVolume>> = None;
    let mut index = 1;
    while index < args.len() {
        match args[index].as_str() {
            "-h" | "--help" => return Ok(None),
            "--name" => {
                index += 1;
                let value = args
                    .get(index)
                    .ok_or_else(|| "--name requires a value".to_owned())?;
                name = Some(value.trim().to_owned());
            }
            "--mount" => {
                index += 1;
                let value = args
                    .get(index)
                    .ok_or_else(|| "--mount requires a value".to_owned())?;
                mount = Some(PathBuf::from(value.trim()));
            }
            "--kind" => {
                index += 1;
                let value = args
                    .get(index)
                    .ok_or_else(|| "--kind requires a value".to_owned())?;
                if !KINDS.contains(&value.trim()) {
                    return Err(format!(
                        "--kind {value:?} is not one of {}",
                        KINDS.join(", ")
                    ));
                }
                kind = value.trim().to_owned();
            }
            "--public-id" => {
                index += 1;
                let value = args
                    .get(index)
                    .ok_or_else(|| "--public-id requires a value".to_owned())?;
                public_id = Some(
                    PublicId::parse(value.trim())
                        .map_err(|error| format!("--public-id: {error}"))?,
                );
            }
            other => return Err(format!("unknown option {other:?}")),
        }
        index += 1;
    }
    let name = name.filter(|value| !value.is_empty()).ok_or_else(|| {
        "--name is required: give the volume a name an operator can recognize".to_owned()
    })?;
    if name.chars().count() > 200 {
        return Err("--name must be at most 200 characters".to_owned());
    }
    let mount = mount.ok_or_else(|| "--mount is required".to_owned())?;
    if !mount.is_absolute() {
        return Err(format!("--mount {} must be absolute", mount.display()));
    }
    Ok(Some(StorageInitOptions {
        name,
        kind,
        mount,
        public_id,
    }))
}

/// Identity recorded in an existing marker, when readable.
fn marker_identity(mount: &Path) -> Result<Option<PublicId<kind::StorageVolume>>, String> {
    let marker = mount.join(MARKER_FILE);
    if !marker.exists() {
        return Ok(None);
    }
    let content = fs::read_to_string(&marker)
        .map_err(|error| format!("cannot read {}: {error}", marker.display()))?;
    let value = content.lines().find_map(|line| {
        line.trim()
            .strip_prefix("volume_id=")
            .map(str::trim)
            .filter(|value| !value.is_empty())
    });
    match value {
        Some(value) => PublicId::parse(value)
            .map(Some)
            .map_err(|error| format!("{} contains an invalid identity: {error}", marker.display())),
        None => Err(format!(
            "{} exists but has no volume_id line; refusing to guess the identity",
            marker.display()
        )),
    }
}

/// Run `storage init`.
///
/// # Errors
/// Returns a human-readable message for configuration, filesystem or database
/// failure.
pub async fn run(settings: &Settings, options: &StorageInitOptions) -> Result<String, String> {
    let mount = options.mount.as_path();
    if !mount.is_dir() {
        return Err(format!(
            "{} is not a directory; mount the volume before registering it \
             (a missing mount is never replaced with an empty directory)",
            mount.display()
        ));
    }

    let from_marker = marker_identity(mount)?;
    let public_id = match (options.public_id, from_marker) {
        (Some(explicit), Some(found)) if explicit != found => {
            return Err(format!(
                "{} already belongs to volume {found}; pass `--public-id {found}` to keep it \
                 or choose a different mount",
                mount.display()
            ));
        }
        (Some(explicit), _) => explicit,
        (None, Some(found)) => found,
        (None, None) => PublicId::generate(),
    };

    Volume::initialise(mount, public_id).map_err(|error| error.to_string())?;

    let database = settings
        .database()
        .ok_or(ConfigError::EmptyValue {
            variable: ENV_DATABASE_URL,
        })
        .map_err(|error| error.to_string())?;
    let db = Database::connect(database.expose())
        .await
        .map_err(|error| error.to_string())?;
    db.apply_migrations()
        .await
        .map_err(|error| error.to_string())?;

    let mount_path = mount.to_string_lossy().to_string();
    if let Some((other,)) = sqlx::query_as::<_, (String,)>(
        "SELECT public_id::text FROM storage_volume WHERE mount_path = $1",
    )
    .bind(&mount_path)
    .fetch_optional(db.pool())
    .await
    .map_err(|error| error.to_string())?
    {
        if other != public_id.to_string() {
            return Err(format!(
                "{mount_path} is already registered as volume {other}; \
                 refusing to register a second identity for the same mount"
            ));
        }
    }

    let outcome = register_volume(
        db.pool(),
        &NewVolume {
            public_id,
            name: &options.name,
            kind: &options.kind,
            mount_path: &mount_path,
            identity_marker: MARKER_FILE,
            filesystem_device: None,
        },
    )
    .await
    .map_err(|error| format!("registering the volume failed: {error}"))?;

    let state = if matches!(outcome, crate::store::reporting::RecordOutcome::Recorded(_)) {
        "newly registered"
    } else {
        "already registered"
    };
    Ok(format!(
        "melodee-api storage: volume {public_id} {state}\n\
         \x20 Name:   {name}\n\
         \x20 Kind:   {kind}\n\
         \x20 Mount:  {mount_path}\n\
         \x20 Marker: {marker}\n\
         \n\
         The API loads volumes at startup. Restart it, then check readiness:\n\
         \x20 GET /readyz   (storage must report \"ok\")\n",
        name = options.name,
        kind = options.kind,
        marker = mount.join(MARKER_FILE).display(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| (*value).to_owned()).collect()
    }

    #[test]
    fn help_is_success() {
        assert!(parse_options(&args(&["--help"])).unwrap().is_none());
        assert!(parse_options(&args(&["init", "-h"])).unwrap().is_none());
    }

    #[test]
    fn requires_name_and_absolute_mount() {
        assert!(parse_options(&args(&["init", "--mount", "/media/library"])).is_err());
        assert!(
            parse_options(&args(&["init", "--name", "Library", "--mount", "relative"]))
                .is_err()
        );
    }

    #[test]
    fn rejects_unknown_kind_and_option() {
        assert!(
            parse_options(&args(&[
                "init",
                "--name",
                "Library",
                "--mount",
                "/media/library",
                "--kind",
                "usb",
            ]))
            .is_err()
        );
        assert!(
            parse_options(&args(&[
                "init",
                "--name",
                "Library",
                "--mount",
                "/media/library",
                "--force",
            ]))
            .is_err()
        );
    }

    #[test]
    fn parses_a_valid_invocation() {
        let parsed = parse_options(&args(&[
            "init",
            "--name",
            "Local library",
            "--mount",
            "/media/library",
            "--kind",
            "local",
        ]))
        .unwrap()
        .unwrap();
        assert_eq!(parsed.name, "Local library");
        assert_eq!(parsed.kind, "local");
        assert_eq!(parsed.mount, PathBuf::from("/media/library"));
        assert!(parsed.public_id.is_none());
    }

    #[test]
    fn rejects_unknown_subcommand() {
        assert!(parse_options(&args(&["reset"])).is_err());
    }
}
