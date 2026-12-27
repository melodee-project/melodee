//! Forward-only migration runner.
//!
//! Deliberately small and repository-owned rather than delegated to a driver's
//! migrator. The reason is the absolute storage rule: the `SQLx` migration ledger
//! stores its checksum in a `BYTEA` column, and Melodee databases may not contain
//! binary columns even for bookkeeping. This runner records a hexadecimal digest
//! in a text column instead, so the rule has no exception.
//!
//! Behavior:
//!
//! * migrations are embedded with `include_str!`, so the binary can only apply the
//!   migration set it was built from;
//! * a session advisory lock serializes concurrent deployers;
//! * each migration and its ledger row commit in one transaction;
//! * an applied migration whose text changed is a hard error, not a silent
//!   divergence;
//! * versions are applied in ascending order and never re-run.

use sqlx::{Connection, PgConnection, PgPool};
use std::collections::HashMap;

/// One forward migration.
struct Migration {
    version: i64,
    description: &'static str,
    sql: &'static str,
}

/// The migration set, compiled into the binary.
const MIGRATIONS: &[Migration] = &[
    Migration {
        version: 1,
        description: "catalog_identity",
        sql: include_str!("../../migrations/0001_catalog_identity.sql"),
    },
    Migration {
        version: 2,
        description: "reporting_capture",
        sql: include_str!("../../migrations/0002_reporting_capture.sql"),
    },
    Migration {
        version: 3,
        description: "storage_publication",
        sql: include_str!("../../migrations/0003_storage_publication.sql"),
    },
    Migration {
        version: 4,
        description: "jobs",
        sql: include_str!("../../migrations/0004_jobs.sql"),
    },
    Migration {
        version: 5,
        description: "accounts_favorites",
        sql: include_str!("../../migrations/0005_accounts_favorites.sql"),
    },
    Migration {
        version: 6,
        description: "media_evidence",
        sql: include_str!("../../migrations/0006_media_evidence.sql"),
    },
    Migration {
        version: 7,
        description: "ingestion_review",
        sql: include_str!("../../migrations/0007_ingestion_review.sql"),
    },
    Migration {
        version: 8,
        description: "listening_event_scope",
        sql: include_str!("../../migrations/0008_listening_event_scope.sql"),
    },
    Migration {
        version: 9,
        description: "identity_correction",
        sql: include_str!("../../migrations/0009_identity_correction.sql"),
    },
    Migration {
        version: 10,
        description: "multivolume_lifecycle",
        sql: include_str!("../../migrations/0010_multivolume_lifecycle.sql"),
    },
    Migration {
        version: 11,
        description: "metadata_provider",
        sql: include_str!("../../migrations/0011_metadata_provider.sql"),
    },
    Migration {
        version: 12,
        description: "operations",
        sql: include_str!("../../migrations/0012_operations.sql"),
    },
    Migration {
        version: 13,
        description: "release_revision",
        sql: include_str!("../../migrations/0013_release_revision.sql"),
    },
    Migration {
        version: 14,
        description: "reporting_rollups",
        sql: include_str!("../../migrations/0014_reporting_rollups.sql"),
    },
    Migration {
        version: 15,
        description: "auth_sessions",
        sql: include_str!("../../migrations/0015_auth_sessions.sql"),
    },
    Migration {
        version: 16,
        description: "auth_automation",
        sql: include_str!("../../migrations/0016_auth_automation.sql"),
    },
    Migration {
        version: 17,
        description: "auth_magic_link",
        sql: include_str!("../../migrations/0017_auth_magic_link.sql"),
    },
    Migration {
        version: 18,
        description: "auth_contact_verification",
        sql: include_str!("../../migrations/0018_auth_contact_verification.sql"),
    },
    Migration {
        version: 19,
        description: "auth_events",
        sql: include_str!("../../migrations/0019_auth_events.sql"),
    },
    Migration {
        version: 20,
        description: "artwork",
        sql: include_str!("../../migrations/0020_artwork.sql"),
    },
    Migration {
        version: 21,
        description: "auth_recovery",
        sql: include_str!("../../migrations/0021_auth_recovery.sql"),
    },
    Migration {
        version: 22,
        description: "auth_external_identity",
        sql: include_str!("../../migrations/0022_auth_external_identity.sql"),
    },
    Migration {
        version: 23,
        description: "quality_assessment",
        sql: include_str!("../../migrations/0023_quality_assessment.sql"),
    },
    Migration {
        version: 24,
        description: "air_decision",
        sql: include_str!("../../migrations/0024_air_decision.sql"),
    },
    Migration {
        version: 25,
        description: "report_job",
        sql: include_str!("../../migrations/0025_report_job.sql"),
    },
    Migration {
        version: 26,
        description: "report_snapshot",
        sql: include_str!("../../migrations/0026_report_snapshot.sql"),
    },
    Migration {
        version: 27,
        description: "report_timezone",
        sql: include_str!("../../migrations/0027_report_timezone.sql"),
    },
    Migration {
        version: 28,
        description: "auth_passkey",
        sql: include_str!("../../migrations/0028_auth_passkey.sql"),
    },
    Migration {
        version: 29,
        description: "asset_lineage",
        sql: include_str!("../../migrations/0029_asset_lineage.sql"),
    },
    Migration {
        version: 30,
        description: "google_nonce",
        sql: include_str!("../../migrations/0030_google_nonce.sql"),
    },
    Migration {
        version: 31,
        description: "google_flow",
        sql: include_str!("../../migrations/0031_google_flow.sql"),
    },
    Migration {
        version: 32,
        description: "google_sign_in_flow",
        sql: include_str!("../../migrations/0032_google_sign_in_flow.sql"),
    },
    Migration {
        version: 33,
        description: "passkey_ceremony",
        sql: include_str!("../../migrations/0033_passkey_ceremony.sql"),
    },
    Migration {
        version: 34,
        description: "passkey_sign_in_ceremony",
        sql: include_str!("../../migrations/0034_passkey_sign_in_ceremony.sql"),
    },
    Migration {
        version: 35,
        description: "device_authorization",
        sql: include_str!("../../migrations/0035_device_authorization.sql"),
    },
    Migration {
        version: 36,
        description: "device_attempt_budget",
        sql: include_str!("../../migrations/0036_device_attempt_budget.sql"),
    },
    Migration {
        version: 37,
        description: "job_argument",
        sql: include_str!("../../migrations/0037_job_argument.sql"),
    },
    Migration {
        version: 38,
        description: "provider_circuit",
        sql: include_str!("../../migrations/0038_provider_circuit.sql"),
    },
    Migration {
        version: 39,
        description: "job_schedule_payload",
        sql: include_str!("../../migrations/0039_job_schedule_payload.sql"),
    },
    Migration {
        version: 40,
        description: "asset_quarantine",
        sql: include_str!("../../migrations/0040_asset_quarantine.sql"),
    },
    Migration {
        version: 41,
        description: "automation_admin_scopes",
        sql: include_str!("../../migrations/0041_automation_admin_scopes.sql"),
    },
    Migration {
        version: 42,
        description: "schedule_retirement",
        sql: include_str!("../../migrations/0042_schedule_retirement.sql"),
    },
    Migration {
        version: 43,
        description: "admin_job_inventory",
        sql: include_str!("../../migrations/0043_admin_job_inventory.sql"),
    },
    Migration {
        version: 44,
        description: "asset_inventory",
        sql: include_str!("../../migrations/0044_asset_inventory.sql"),
    },
    Migration {
        version: 45,
        description: "search_trigram_indexes",
        sql: include_str!("../../migrations/0045_search_trigram_indexes.sql"),
    },
    Migration {
        version: 46,
        description: "search_prefix_indexes",
        sql: include_str!("../../migrations/0046_search_prefix_indexes.sql"),
    },
    Migration {
        version: 47,
        description: "notification_delivery",
        sql: include_str!("../../migrations/0047_notification_delivery.sql"),
    },
    Migration {
        version: 48,
        description: "auth_passkey_metadata",
        sql: include_str!("../../migrations/0048_auth_passkey_metadata.sql"),
    },
    Migration {
        version: 49,
        description: "installation_bootstrap",
        sql: include_str!("../../migrations/0049_installation_bootstrap.sql"),
    },
    Migration {
        version: 50,
        description: "google_sign_in_nonce",
        sql: include_str!("../../migrations/0050_google_sign_in_nonce.sql"),
    },
    Migration {
        version: 51,
        description: "listener_state_genres",
        sql: include_str!("../../migrations/0051_listener_state_genres.sql"),
    },
    Migration {
        version: 52,
        description: "playlists",
        sql: include_str!("../../migrations/0052_playlists.sql"),
    },
    Migration {
        version: 53,
        description: "user_state_portability",
        sql: include_str!("../../migrations/0053_user_state_portability.sql"),
    },
    Migration {
        version: 54,
        description: "public_shares",
        sql: include_str!("../../migrations/0054_public_shares.sql"),
    },
    Migration {
        version: 55,
        description: "notification_channels",
        sql: include_str!("../../migrations/0055_notification_channels.sql"),
    },
    Migration {
        version: 56,
        description: "compatibility_credentials",
        sql: include_str!("../../migrations/0056_compatibility_credentials.sql"),
    },
    Migration {
        version: 57,
        description: "listening_report_index",
        sql: include_str!("../../migrations/0057_listening_report_index.sql"),
    },
    Migration {
        version: 58,
        description: "public_share_playback",
        sql: include_str!("../../migrations/0058_public_share_playback.sql"),
    },
    Migration {
        version: 59,
        description: "automation_provider_scopes",
        sql: include_str!("../../migrations/0059_automation_provider_scopes.sql"),
    },
    Migration {
        version: 60,
        description: "listener_automation_scopes",
        sql: include_str!("../../migrations/0060_listener_automation_scopes.sql"),
    },
    Migration {
        version: 61,
        description: "family_reauthentication",
        sql: include_str!("../../migrations/0061_family_reauthentication.sql"),
    },
    Migration {
        version: 62,
        description: "merge_listener_state",
        sql: include_str!("../../migrations/0062_merge_listener_state.sql"),
    },
    Migration {
        version: 70,
        description: "account_invitation",
        sql: include_str!("../../migrations/0070_account_invitation.sql"),
    },
    Migration {
        version: 71,
        description: "canonical_edit_revision",
        sql: include_str!("../../migrations/0071_canonical_edit_revision.sql"),
    },
    Migration {
        version: 74,
        description: "ingestion_rollup_freshness",
        sql: include_str!("../../migrations/0074_ingestion_rollup_freshness.sql"),
    },
    Migration {
        version: 72,
        description: "auth_contact_retirement",
        sql: include_str!("../../migrations/0072_auth_contact_retirement.sql"),
    },
    Migration {
        version: 73,
        description: "auth_mail_delivery_state",
        sql: include_str!("../../migrations/0073_auth_mail_delivery_state.sql"),
    },
    Migration {
        version: 75,
        description: "shared_media_identity",
        sql: include_str!("../../migrations/0075_shared_media_identity.sql"),
    },
    Migration {
        version: 76,
        description: "auto_ingest",
        sql: include_str!("../../migrations/0076_auto_ingest.sql"),
    },
    Migration {
        version: 77,
        description: "artwork_auto_ingest_source",
        sql: include_str!("../../migrations/0077_artwork_auto_ingest_source.sql"),
    },
    Migration {
        version: 78,
        description: "curated_charts",
        sql: include_str!("../../migrations/0078_curated_charts.sql"),
    },
    Migration {
        version: 79,
        description: "dynamic_playlist_definition",
        sql: include_str!("../../migrations/0079_dynamic_playlist_definition.sql"),
    },
    Migration {
        version: 80,
        description: "playlist_evaluations",
        sql: include_str!("../../migrations/0080_playlist_evaluations.sql"),
    },
    Migration {
        version: 81,
        description: "playlist_community_privacy",
        sql: include_str!("../../migrations/0081_playlist_community_privacy.sql"),
    },
    Migration {
        version: 82,
        description: "dynamic_playlist_interchange",
        sql: include_str!("../../migrations/0082_dynamic_playlist_interchange.sql"),
    },
    Migration {
        version: 83,
        description: "entity_listener_state",
        sql: include_str!("../../migrations/0083_entity_listener_state.sql"),
    },
    Migration {
        version: 84,
        description: "portable_entity_state",
        sql: include_str!("../../migrations/0084_portable_entity_state.sql"),
    },
    Migration {
        version: 85,
        description: "entity_dislikes_and_pins",
        sql: include_str!("../../migrations/0085_entity_dislikes_and_pins.sql"),
    },
    Migration {
        version: 86,
        description: "account_avatar",
        sql: include_str!("../../migrations/0086_account_avatar.sql"),
    },
    Migration {
        version: 87,
        description: "ingestion_effect_review_required",
        sql: include_str!("../../migrations/0087_ingestion_effect_review_required.sql"),
    },
    Migration {
        version: 88,
        description: "auto_ingest_seen_signature",
        sql: include_str!("../../migrations/0088_auto_ingest_seen_signature.sql"),
    },
    Migration {
        version: 89,
        description: "source_observation",
        sql: include_str!("../../migrations/0089_source_observation.sql"),
    },
    Migration {
        version: 90,
        description: "artwork_role",
        sql: include_str!("../../migrations/0090_artwork_role.sql"),
    },
    Migration {
        version: 91,
        description: "playback_presence",
        sql: include_str!("../../migrations/0091_playback_presence.sql"),
    },
    Migration {
        version: 92,
        description: "release_edition_folding",
        sql: include_str!("../../migrations/0092_release_edition_folding.sql"),
    },
    Migration {
        version: 93,
        description: "quality_score_lineage",
        sql: include_str!("../../migrations/0093_quality_score_lineage.sql"),
    },
    Migration {
        version: 94,
        description: "media_asset_source_digest",
        sql: include_str!("../../migrations/0094_media_asset_source_digest.sql"),
    },
    Migration {
        version: 95,
        description: "track_edition_folding",
        sql: include_str!("../../migrations/0095_track_edition_folding.sql"),
    },
    Migration {
        version: 96,
        description: "extended_release_edition_folding",
        sql: include_str!("../../migrations/0096_extended_release_edition_folding.sql"),
    },
    Migration {
        version: 97,
        description: "artist_relationships",
        sql: include_str!("../../migrations/0097_artist_relationships.sql"),
    },
    Migration {
        version: 98,
        description: "artwork_current_owner_primary_index",
        sql: include_str!("../../migrations/0098_artwork_current_owner_primary_index.sql"),
    },
    Migration {
        version: 99,
        description: "drop_janitor",
        sql: include_str!("../../migrations/0099_drop_janitor.sql"),
    },
    Migration {
        version: 100,
        description: "track_metadata_editor",
        sql: include_str!("../../migrations/0100_track_metadata_editor.sql"),
    },
    Migration {
        version: 101,
        description: "review_queue_indexes",
        sql: include_str!("../../migrations/0101_review_queue_indexes.sql"),
    },
    Migration {
        version: 102,
        description: "notification_defaults",
        sql: include_str!("../../migrations/0102_notification_defaults.sql"),
    },
    Migration {
        version: 103,
        description: "review_linked_track",
        sql: include_str!("../../migrations/0103_review_linked_track.sql"),
    },
    Migration {
        version: 104,
        description: "artist_merge_report",
        sql: include_str!("../../migrations/0104_artist_merge_report.sql"),
    },
    Migration {
        version: 105,
        description: "release_merge_report",
        sql: include_str!("../../migrations/0105_release_merge_report.sql"),
    },
    Migration {
        version: 106,
        description: "review_reconciliation",
        sql: include_str!("../../migrations/0106_review_reconciliation.sql"),
    },
    Migration {
        version: 107,
        description: "inbound_robustness",
        sql: include_str!("../../migrations/0107_inbound_robustness.sql"),
    },
    Migration {
        version: 108,
        description: "account_public_profile",
        sql: include_str!("../../migrations/0108_account_public_profile.sql"),
    },
    Migration {
        version: 109,
        description: "release_alias",
        sql: include_str!("../../migrations/0109_release_alias.sql"),
    },
    Migration {
        version: 110,
        description: "artwork_manager",
        sql: include_str!("../../migrations/0110_artwork_manager.sql"),
    },
    Migration {
        version: 111,
        description: "artwork_identity_resolution",
        sql: include_str!("../../migrations/0111_artwork_identity_resolution.sql"),
    },
    Migration {
        version: 112,
        description: "artwork_active_lookup",
        sql: include_str!("../../migrations/0112_artwork_active_lookup.sql"),
    },
    Migration {
        version: 113,
        description: "artwork_lookup_waiters",
        sql: include_str!("../../migrations/0113_artwork_lookup_waiters.sql"),
    },
    Migration {
        version: 114,
        description: "artwork_provider_throttle",
        sql: include_str!("../../migrations/0114_artwork_provider_throttle.sql"),
    },
    Migration {
        version: 115,
        description: "artwork_provider_credentials",
        sql: include_str!("../../migrations/0115_artwork_provider_credentials.sql"),
    },
    Migration {
        version: 116,
        description: "artwork_running_lookup",
        sql: include_str!("../../migrations/0116_artwork_running_lookup.sql"),
    },
    Migration {
        version: 117,
        description: "artwork_active_nightly",
        sql: include_str!("../../migrations/0117_artwork_active_nightly.sql"),
    },
    Migration {
        version: 118,
        description: "artwork_provider_attempts",
        sql: include_str!("../../migrations/0118_artwork_provider_attempts.sql"),
    },
    Migration {
        version: 119,
        description: "musicbrainz_sync_job",
        sql: include_str!("../../migrations/0119_musicbrainz_sync_job.sql"),
    },
    Migration {
        version: 120,
        description: "playback_presence_occurrence",
        sql: include_str!("../../migrations/0120_playback_presence_occurrence.sql"),
    },
    Migration {
        version: 121,
        description: "artwork_target_outcome_detail",
        sql: include_str!("../../migrations/0121_artwork_target_outcome_detail.sql"),
    },
    Migration {
        version: 122,
        description: "release_classification_ep_single_remix",
        sql: include_str!("../../migrations/0122_release_classification_ep_single_remix.sql"),
    },
    Migration {
        version: 123,
        description: "runtime_setting",
        sql: include_str!("../../migrations/0123_runtime_setting.sql"),
    },
    Migration {
        version: 124,
        description: "curations",
        sql: include_str!("../../migrations/0124_curations.sql"),
    },
    Migration {
        version: 125,
        description: "curation_source_page_digest",
        sql: include_str!("../../migrations/0125_curation_source_page_digest.sql"),
    },
    Migration {
        version: 126,
        description: "curation_missing_summary",
        sql: include_str!("../../migrations/0126_curation_missing_summary.sql"),
    },
    Migration {
        version: 127,
        description: "media_asset_digest_lookup",
        sql: include_str!("../../migrations/0127_media_asset_digest_lookup.sql"),
    },
    Migration {
        version: 128,
        description: "artist_alias_public_id",
        sql: include_str!("../../migrations/0128_artist_alias_public_id.sql"),
    },
];

/// Bootstrap DDL for the ledger itself.
const LEDGER_DDL: &str = include_str!("../../migrations/0000_migration_ledger.sql");

/// Advisory-lock class for migration application (distinct from identity scopes).
const MIGRATION_LOCK_CLASS: i32 = 7_000_001;
/// Advisory-lock sub-key for migration application.
const MIGRATION_LOCK_KEY: i32 = 1;

/// Failure reasons for migration application.
#[derive(Debug)]
pub enum MigrationError {
    /// The database rejected the ledger or a migration statement.
    Database(sqlx::Error),
    /// An already applied migration's text differs from the compiled set.
    ChecksumMismatch {
        /// The migration version whose text changed.
        version: i64,
    },
    /// The ledger records a version this binary does not contain (a downgrade).
    UnknownAppliedVersion {
        /// The version found in the ledger.
        version: i64,
    },
}

impl core::fmt::Display for MigrationError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Database(error) => write!(formatter, "database error: {error}"),
            Self::ChecksumMismatch { version } => write!(
                formatter,
                "migration {version} was edited after it was applied; add a new forward migration \
                 instead of rewriting history"
            ),
            Self::UnknownAppliedVersion { version } => write!(
                formatter,
                "the database has migration {version}, which this binary does not contain; \
                 refusing to run a downgrade"
            ),
        }
    }
}

impl core::error::Error for MigrationError {
    fn source(&self) -> Option<&(dyn core::error::Error + 'static)> {
        match self {
            Self::Database(error) => Some(error),
            _ => None,
        }
    }
}

impl From<sqlx::Error> for MigrationError {
    fn from(error: sqlx::Error) -> Self {
        Self::Database(error)
    }
}

/// Preflight result for an upgrade.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Preflight {
    /// Whether the ledger exists.
    pub ledger_present: bool,
    /// Applied migration count.
    pub applied: usize,
    /// Pending migrations in order (version, description).
    pub pending: Vec<(i64, &'static str)>,
}

/// Inspect the schema without applying anything.
///
/// Detects an edited applied migration (checksum mismatch) and a downgrade
/// (a ledger version this binary does not contain) before an upgrade starts.
///
/// # Errors
/// Returns [`MigrationError`] for a checksum mismatch, an unknown applied version
/// or database failure.
pub async fn preflight(pool: &PgPool) -> Result<Preflight, MigrationError> {
    let mut connection = pool.acquire().await?;
    let ledger: (Option<String>,) =
        sqlx::query_as("SELECT to_regclass('public.schema_migration')::text")
            .fetch_one(&mut *connection)
            .await?;
    let ledger_present = ledger.0.is_some();
    if !ledger_present {
        return Ok(Preflight {
            ledger_present: false,
            applied: 0,
            pending: MIGRATIONS
                .iter()
                .map(|migration| (migration.version, migration.description))
                .collect(),
        });
    }
    let recorded: Vec<(i64, String)> =
        sqlx::query_as("SELECT version, checksum_sha256 FROM schema_migration ORDER BY version")
            .fetch_all(&mut *connection)
            .await?;
    let recorded: HashMap<i64, String> = recorded.into_iter().collect();
    let mut pending = Vec::new();
    for migration in MIGRATIONS {
        match recorded.get(&migration.version) {
            Some(recorded_checksum) => {
                let current = checksum(connection.as_mut(), migration.sql).await?;
                if current != *recorded_checksum {
                    return Err(MigrationError::ChecksumMismatch {
                        version: migration.version,
                    });
                }
            }
            None => pending.push((migration.version, migration.description)),
        }
    }
    if let Some(version) = recorded
        .keys()
        .find(|version| !MIGRATIONS.iter().any(|m| m.version == **version))
    {
        return Err(MigrationError::UnknownAppliedVersion { version: *version });
    }
    Ok(Preflight {
        ledger_present,
        applied: recorded.len(),
        pending,
    })
}

/// Apply every pending migration.
///
/// # Errors
/// Returns [`MigrationError`] on a checksum mismatch, a downgrade, or a rejected
/// statement. A failed migration leaves its own transaction rolled back.
pub async fn apply(pool: &PgPool) -> Result<(), MigrationError> {
    let mut connection = pool.acquire().await?;

    // Session-level lock: held until explicitly released or the connection drops.
    sqlx::query("SELECT pg_advisory_lock($1::int, $2::int)")
        .bind(MIGRATION_LOCK_CLASS)
        .bind(MIGRATION_LOCK_KEY)
        .execute(&mut *connection)
        .await?;

    let result = apply_locked(&mut connection).await;

    let _ = sqlx::query("SELECT pg_advisory_unlock($1::int, $2::int)")
        .bind(MIGRATION_LOCK_CLASS)
        .bind(MIGRATION_LOCK_KEY)
        .execute(&mut *connection)
        .await;

    result
}

async fn apply_locked(connection: &mut PgConnection) -> Result<(), MigrationError> {
    sqlx::query(LEDGER_DDL).execute(&mut *connection).await?;

    let applied: HashMap<i64, String> =
        sqlx::query_as::<_, (i64, String)>("SELECT version, checksum_sha256 FROM schema_migration")
            .fetch_all(&mut *connection)
            .await?
            .into_iter()
            .collect();

    for version in applied.keys() {
        if !MIGRATIONS
            .iter()
            .any(|migration| migration.version == *version)
        {
            return Err(MigrationError::UnknownAppliedVersion { version: *version });
        }
    }

    for migration in MIGRATIONS {
        if let Some(recorded) = applied.get(&migration.version) {
            let current = checksum(connection, migration.sql).await?;
            if current != *recorded {
                return Err(MigrationError::ChecksumMismatch {
                    version: migration.version,
                });
            }
            continue;
        }

        let digest = checksum(connection, migration.sql).await?;
        let mut transaction = connection.begin().await?;
        // One statement per migration file: PostgreSQL accepts a multi-statement
        // script through the simple query protocol, which `raw_sql` uses.
        sqlx::raw_sql(migration.sql)
            .execute(&mut *transaction)
            .await?;
        sqlx::query(
            "INSERT INTO schema_migration (version, description, checksum_sha256) \
             VALUES ($1, $2, $3)",
        )
        .bind(migration.version)
        .bind(migration.description)
        .bind(digest)
        .execute(&mut *transaction)
        .await?;
        transaction.commit().await?;
    }

    Ok(())
}

/// Compute the hexadecimal SHA-256 of a migration's text in the database.
///
/// Hashing in PostgreSQL avoids a second digest implementation; `encode(...,'hex')`
/// produces text, so nothing binary is stored.
async fn checksum(connection: &mut PgConnection, sql: &str) -> Result<String, sqlx::Error> {
    sqlx::query_scalar("SELECT encode(sha256(convert_to($1, 'UTF8')), 'hex')")
        .bind(sql)
        .fetch_one(&mut *connection)
        .await
}
