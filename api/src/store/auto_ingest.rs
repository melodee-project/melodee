//! Durable state for automatic ingestion.
//!
//! A watcher is an ordinary [`crate::store::operations`] job schedule of kind
//! `auto_ingest` whose payload names the storage volume and (optionally) the
//! inbound-relative drop directory. Because watchers are schedules, the existing
//! schedule surface (list, enable/disable, retire, run-due) controls them and
//! the scheduler tick already enqueues them. This module owns two things the
//! schedule surface cannot express:
//!
//! * seeding one watcher per active volume exactly once — an operator-retired
//!   watcher is never recreated, mirroring maintenance-schedule semantics; and
//! * the per-directory scan state: the last content signature seen and the job
//!   that enqueue accepted it, so an unchanged directory never re-enqueues.

use melodee_domain::public_id::{PublicId, kind};
use melodee_domain::reporting::Timestamp;
use sqlx::PgPool;
use sqlx::types::Uuid;

use super::StoreError;

/// Default watcher scan interval (one minute).
pub const AUTO_INGEST_INTERVAL_MS: i64 = 60_000;

/// Source metadata/extraction policy revision stored with watcher scan state.
///
/// Bump this when directory/filename/sidecar parsing or classification changes;
/// terminal-failure states written by an older revision are no longer treated as
/// stable-handled and are re-evaluated once (ADR-0094).
pub const INBOUND_SOURCE_REVISION: i32 = 1;

/// Default drop-janitor cycle interval (one hour). The janitor is bounded per
/// cycle, so a large drop drains across successive cycles (ADR-0067 §9).
pub const DROP_JANITOR_INTERVAL_MS: i64 = 3_600_000;

/// Advisory-lock key that serializes drop-janitor installation.
const DROP_JANITOR_SEED_LOCK_KEY: i64 = 0x4D45_4C4F_444A_414E;

/// Reserved inbound drop directory for auto-ingested releases.
pub const DEFAULT_DROP_DIRECTORY: &str = "incoming";

/// Advisory-lock key that serializes watcher installation.
const AUTO_INGEST_SEED_LOCK_KEY: i64 = 0x4D45_4C4F_4449_4E47;

/// Row shape of the `load_album_states` query.
type AlbumStateRow = (
    String,
    String,
    Option<String>,
    Option<Uuid>,
    Option<String>,
    i32,
    Option<i64>,
    Option<String>,
    Option<String>,
);

/// One directory accepted by a previous scan of a watcher.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AlbumState {
    /// Inbound-relative release directory.
    pub source_path: String,
    /// Content signature recorded at the last accepted scan.
    pub signature: String,
    /// Content signature observed at the last scan, accepted or not (ADR-0051).
    pub seen_signature: Option<String>,
    /// State of the enqueueing job, if the job row still exists.
    pub last_job_state: Option<String>,
    /// Public identity of the enqueueing job, used to resolve its committed
    /// effect when the watcher decides whether the directory was fully ingested.
    pub last_job_public_id: Option<PublicId<kind::Job>>,
    /// Source metadata policy revision that wrote this state (ADR-0094).
    pub source_revision: i32,
    /// Operator ignore/quarantine timestamp in epoch milliseconds (ADR-0094).
    pub ignored_at_ms: Option<i64>,
    /// Operator who ignored the source, when recorded.
    pub ignored_by: Option<String>,
    /// Operator reason for ignoring the source, when recorded.
    pub ignore_reason: Option<String>,
}

impl AlbumState {
    /// Whether this state belongs to an operator-ignored path.
    #[must_use]
    pub fn is_ignored(&self) -> bool {
        self.ignored_at_ms.is_some()
    }

    /// Whether this state was written by the current source policy revision.
    #[must_use]
    pub fn is_current_revision(&self) -> bool {
        self.source_revision == INBOUND_SOURCE_REVISION
    }
}

/// The watcher (schedule) identity a scan job runs under.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Watcher {
    /// Internal schedule key, used for scan-state rows.
    pub schedule_id: i64,
    /// Public schedule identity, used for audit.
    pub public_id: PublicId<kind::Job>,
    /// Whether the watcher has been retired.
    pub retired: bool,
}

/// Install one auto-ingest watcher per active storage volume, exactly once.
///
/// A volume is seeded only when no `auto_ingest` schedule references it — including
/// retired ones — so retiring a watcher is a durable opt-out that survives restarts.
/// The seeded payload pins the volume so a watcher can never follow a re-registration
/// onto a different volume.
///
/// Returns the number of watchers installed.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn ensure_volume_watchers(pool: &PgPool, now: Timestamp) -> Result<u64, StoreError> {
    let mut transaction = pool.begin().await?;
    sqlx::query("SELECT pg_advisory_xact_lock($1)")
        .bind(AUTO_INGEST_SEED_LOCK_KEY)
        .execute(&mut *transaction)
        .await?;
    // `payload_json` is a TEXT column (job_schedule payload convention), so the
    // existence match is a quoted-substring search rather than a JSON operator;
    // the seeded watcher is the only writer of these payloads and a UUID cannot
    // collide with any other field value.
    let candidates: Vec<Uuid> = sqlx::query_scalar(
        "SELECT v.public_id FROM storage_volume v \
         WHERE v.status = 'active' \
           AND NOT EXISTS (SELECT 1 FROM job_schedule s \
                           WHERE s.kind = 'auto_ingest' \
                             AND position(concat('\"', v.public_id::text, '\"') \
                                            in coalesce(s.payload_json, '')) > 0) \
         ORDER BY v.created_at, v.public_id",
    )
    .fetch_all(&mut *transaction)
    .await?;
    if candidates.is_empty() {
        transaction.rollback().await?;
        return Ok(0);
    }
    let mut installed = 0_u64;
    for volume in candidates {
        let public_id = PublicId::<kind::Job>::generate();
        let payload = serde_json::json!({
            "action": "autoIngest",
            "volume": volume.to_string(),
            "dropDirectory": DEFAULT_DROP_DIRECTORY,
        })
        .to_string();
        // The first scan runs one full interval after installation: at first
        // start storage initialisation may still be creating the inbound tree,
        // and a scan that races it can only report a misleading source error.
        sqlx::query(
            "INSERT INTO job_schedule \
             (public_id, kind, interval_ms, next_run_at, overlap_policy, payload_json, updated_by) \
             VALUES ($1, 'auto_ingest', $2, \
                     to_timestamp($3::bigint / 1000.0) + ($2 * interval '1 millisecond'), \
                     'coalesce', $4, 'system')",
        )
        .bind(public_id.as_uuid())
        .bind(AUTO_INGEST_INTERVAL_MS)
        .bind(i64::try_from(now.as_millis()).unwrap_or(i64::MAX))
        .bind(&payload)
        .execute(&mut *transaction)
        .await?;
        installed += 1;
        audit(
            &mut transaction,
            "job_schedule.auto_ingest_seed",
            &public_id.to_hyphenated(),
            &format!(
                "volume={} dropDirectory={DEFAULT_DROP_DIRECTORY} interval_ms={AUTO_INGEST_INTERVAL_MS}",
                volume.hyphenated()
            ),
        )
        .await?;
    }
    transaction.commit().await?;
    Ok(installed)
}

/// Resolve the watcher a scan job runs under via its schedule occurrence.
///
/// Returns [`None`] when the job has no occurrence row, which means it was not
/// started by the scheduler and therefore has no durable scan-state namespace.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn watcher_for_job(pool: &PgPool, job: i64) -> Result<Option<Watcher>, StoreError> {
    let row: Option<(i64, Uuid, bool)> = sqlx::query_as(
        "SELECT o.schedule_id, s.public_id, s.retired_at IS NOT NULL \
         FROM job_schedule_occurrence o \
         JOIN job_schedule s ON s.id = o.schedule_id \
         WHERE o.job_id = $1 ORDER BY o.occurrence_at DESC LIMIT 1",
    )
    .bind(job)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(|(schedule_id, public_id, retired)| Watcher {
        schedule_id,
        public_id: PublicId::from_uuid(public_id),
        retired,
    }))
}

/// Every scan-state row recorded for a watcher.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn load_album_states(
    pool: &PgPool,
    schedule_id: i64,
) -> Result<Vec<AlbumState>, StoreError> {
    let rows: Vec<AlbumStateRow> = sqlx::query_as(
        "SELECT a.source_path, a.signature, j.state, j.public_id, a.seen_signature, \
                a.source_revision, \
                CASE WHEN a.ignored_at IS NULL THEN NULL \
                     ELSE (EXTRACT(EPOCH FROM a.ignored_at) * 1000)::bigint END, \
                a.ignored_by, a.ignore_reason \
             FROM auto_ingest_album_state a \
             LEFT JOIN job j ON j.id = a.last_job_id \
             WHERE a.schedule_id = $1",
    )
    .bind(schedule_id)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(
            |(
                source_path,
                signature,
                last_job_state,
                last_job_public_id,
                seen_signature,
                source_revision,
                ignored_at_ms,
                ignored_by,
                ignore_reason,
            )| {
                AlbumState {
                    source_path,
                    signature,
                    seen_signature,
                    last_job_state,
                    last_job_public_id: last_job_public_id.map(PublicId::from_uuid),
                    source_revision,
                    ignored_at_ms,
                    ignored_by,
                    ignore_reason,
                }
            },
        )
        .collect())
}

/// Number of Tracks the ingest job committed for its operation, if it committed
/// any effect at all.
///
/// A watched directory is only consumed when this number accounts for every
/// audio file the ingest pipeline could discover beneath it. Review-only,
/// rejected and partially published runs therefore keep their source.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn committed_track_count(
    pool: &PgPool,
    job: PublicId<kind::Job>,
) -> Result<Option<u64>, StoreError> {
    let row: Option<(i32, i32)> = sqlx::query_as(
        "SELECT e.tracks_created, e.tracks_reused \
         FROM ingestion_effect e \
         JOIN ingestion_operation o ON o.id = e.operation_id \
         WHERE o.public_id = $1 \
         ORDER BY e.committed_at DESC LIMIT 1",
    )
    .bind(job.as_uuid())
    .fetch_optional(pool)
    .await?;
    Ok(row.map(|(created, reused)| {
        u64::try_from(created.max(0))
            .unwrap_or(0)
            .saturating_add(u64::try_from(reused.max(0)).unwrap_or(0))
    }))
}

/// Forget the scan state of a directory the watcher has moved out of the drop.
///
/// Removing the row means a later re-drop of the same path is always discovered
/// again instead of being mistaken for an unchanged, already-scanned directory.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn delete_album_state(
    pool: &PgPool,
    schedule_id: i64,
    source_path: &str,
) -> Result<(), StoreError> {
    sqlx::query("DELETE FROM auto_ingest_album_state WHERE schedule_id = $1 AND source_path = $2")
        .bind(schedule_id)
        .bind(source_path)
        .execute(pool)
        .await?;
    Ok(())
}

/// The subset of the given job identities that have at least one committed
/// ingestion effect.
///
/// The watcher uses this to keep emitting terminal-failed directories whose
/// job nevertheless committed effects: those still need the consumption pass
/// and must never be skipped at scan-emission time.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn jobs_with_committed_effects(
    pool: &PgPool,
    jobs: &[Uuid],
) -> Result<std::collections::HashSet<Uuid>, StoreError> {
    if jobs.is_empty() {
        return Ok(std::collections::HashSet::new());
    }
    let rows: Vec<(Uuid,)> = sqlx::query_as(
        "SELECT DISTINCT o.public_id \
         FROM ingestion_effect e \
         JOIN ingestion_operation o ON o.id = e.operation_id \
         WHERE o.public_id = ANY($1)",
    )
    .bind(jobs)
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(|(public_id,)| public_id).collect())
}

/// Record that a scan accepted `source_path` with `signature` by enqueueing `job`.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn record_album_state(
    pool: &PgPool,
    schedule_id: i64,
    source_path: &str,
    signature: &str,
    job: i64,
) -> Result<(), StoreError> {
    sqlx::query(
        "INSERT INTO auto_ingest_album_state \
         (schedule_id, source_path, signature, last_job_id, seen_signature, source_revision) \
         VALUES ($1, $2, $3, $4, $3, $5) \
         ON CONFLICT (schedule_id, source_path) \
         DO UPDATE SET signature = excluded.signature, last_job_id = excluded.last_job_id, \
                       seen_signature = excluded.seen_signature, \
                       source_revision = excluded.source_revision, \
                       ignored_at = NULL, ignored_by = NULL, ignore_reason = NULL, \
                       updated_at = now()",
    )
    .bind(schedule_id)
    .bind(source_path)
    .bind(signature)
    .bind(job)
    .bind(INBOUND_SOURCE_REVISION)
    .execute(pool)
    .await?;
    Ok(())
}

/// Reset a scan-state row written by an older source policy revision so the
/// next scan re-evaluates the directory against current extraction (ADR-0094).
///
/// The row keeps the current observed signature but clears the accepted job, so
/// the next scan is not fooled into treating the stale terminal job as a
/// completed run.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn reset_stale_album_state(
    pool: &PgPool,
    schedule_id: i64,
    source_path: &str,
    signature: &str,
) -> Result<(), StoreError> {
    sqlx::query(
        "INSERT INTO auto_ingest_album_state \
         (schedule_id, source_path, signature, last_job_id, seen_signature, source_revision) \
         VALUES ($1, $2, $3, NULL, $3, $4) \
         ON CONFLICT (schedule_id, source_path) \
         DO UPDATE SET signature = excluded.signature, seen_signature = excluded.seen_signature, \
                       last_job_id = NULL, source_revision = excluded.source_revision, \
                       updated_at = now()",
    )
    .bind(schedule_id)
    .bind(source_path)
    .bind(signature)
    .bind(INBOUND_SOURCE_REVISION)
    .execute(pool)
    .await?;
    Ok(())
}

/// Record the signature observed at a scan without accepting the directory.
///
/// ADR-0051: the watcher defers a directory until its signature is observed
/// unchanged across two consecutive scans. This writes the observed signature
/// for the first sighting and for every scan in which the directory changed;
/// it never touches the accepted `signature`/`last_job_id` of an existing row.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn record_seen_signature(
    pool: &PgPool,
    schedule_id: i64,
    source_path: &str,
    signature: &str,
) -> Result<(), StoreError> {
    sqlx::query(
        "INSERT INTO auto_ingest_album_state \
         (schedule_id, source_path, signature, last_job_id, seen_signature, source_revision) \
         VALUES ($1, $2, $3, NULL, $3, $4) \
         ON CONFLICT (schedule_id, source_path) \
         DO UPDATE SET seen_signature = excluded.seen_signature, \
                       source_revision = excluded.source_revision, updated_at = now()",
    )
    .bind(schedule_id)
    .bind(source_path)
    .bind(signature)
    .bind(INBOUND_SOURCE_REVISION)
    .execute(pool)
    .await?;
    Ok(())
}

async fn audit(
    executor: &mut sqlx::PgConnection,
    action: &str,
    target: &str,
    detail: &str,
) -> Result<(), StoreError> {
    sqlx::query(
        "INSERT INTO operations_audit (actor, action, target, detail) \
         VALUES ('system', $1, $2, $3)",
    )
    .bind(action)
    .bind(target)
    .bind(detail)
    .execute(executor)
    .await?;
    Ok(())
}

/// The inbound-relative drop directory a watcher payload scans.
///
/// A watcher that omits `dropDirectory` uses [`DEFAULT_DROP_DIRECTORY`]. The
/// value is used verbatim; the janitor handler re-validates it before touching
/// the filesystem.
#[must_use]
pub fn watcher_drop_from_payload(payload: &str) -> String {
    serde_json::from_str::<serde_json::Value>(payload)
        .ok()
        .and_then(|value| {
            value
                .get("dropDirectory")
                .and_then(serde_json::Value::as_str)
                .map(str::to_owned)
        })
        .filter(|value| {
            !value.trim().is_empty()
                && !value.starts_with('/')
                && !value.contains("..")
                && !value.contains('\0')
        })
        .unwrap_or_else(|| DEFAULT_DROP_DIRECTORY.to_owned())
}

/// The inbound drop directory the auto-ingest watcher for one volume scans.
///
/// The watcher is the authoritative configuration for a volume's drop, so the
/// janitor resolves the same directory instead of assuming the default. Returns
/// `Ok(None)` when the volume has no live watcher.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn watcher_drop_directory(
    pool: &PgPool,
    volume: PublicId<kind::StorageVolume>,
) -> Result<Option<String>, StoreError> {
    let payload: Option<(String,)> = sqlx::query_as(
        "SELECT payload_json FROM job_schedule \
         WHERE kind = 'auto_ingest' AND retired_at IS NULL \
           AND position(concat('\"', $1::text, '\"') in coalesce(payload_json, '')) > 0 \
         ORDER BY created_at, public_id LIMIT 1",
    )
    .bind(volume.as_uuid())
    .fetch_optional(pool)
    .await?;
    Ok(payload.map(|(payload,)| watcher_drop_from_payload(&payload)))
}

/// The watcher schedule and configured drop directory for one storage volume.
///
/// Returns `None` when the volume has no `auto_ingest` schedule. Used by
/// operator actions and diagnostics that need the durable scan-state namespace.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn watcher_schedule_for_volume(
    pool: &PgPool,
    volume: PublicId<kind::StorageVolume>,
) -> Result<Option<(i64, String)>, StoreError> {
    let row: Option<(i64, String)> = sqlx::query_as(
        "SELECT id, payload_json FROM job_schedule \
         WHERE kind = 'auto_ingest' \
           AND position(concat('\"', $1::text, '\"') in coalesce(payload_json, '')) > 0 \
         ORDER BY id LIMIT 1",
    )
    .bind(volume.as_uuid())
    .fetch_optional(pool)
    .await?;
    Ok(row.map(|(id, payload)| (id, watcher_drop_from_payload(&payload))))
}

/// Record that an operator ignored/quarantined one inbound source path.
///
/// No media is deleted; the watcher skips the path at emission and diagnostics
/// surface the actor and reason. `retry`/`unignore` clears the state.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn mark_ignored(
    pool: &PgPool,
    schedule_id: i64,
    source_path: &str,
    signature: &str,
    actor: &str,
    reason: &str,
) -> Result<(), StoreError> {
    sqlx::query(
        "INSERT INTO auto_ingest_album_state \
         (schedule_id, source_path, signature, seen_signature, source_revision, \
          ignored_at, ignored_by, ignore_reason) \
         VALUES ($1, $2, $3, $3, $4, now(), $5, $6) \
         ON CONFLICT (schedule_id, source_path) \
         DO UPDATE SET ignored_at = now(), ignored_by = excluded.ignored_by, \
                       ignore_reason = excluded.ignore_reason, updated_at = now()",
    )
    .bind(schedule_id)
    .bind(source_path)
    .bind(signature)
    .bind(INBOUND_SOURCE_REVISION)
    .bind(actor)
    .bind(reason)
    .execute(pool)
    .await?;
    Ok(())
}

/// Delete one watcher scan-state row so the next scan re-discovers the path.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn forget_album_state(
    pool: &PgPool,
    schedule_id: i64,
    source_path: &str,
) -> Result<(), StoreError> {
    delete_album_state(pool, schedule_id, source_path).await
}

/// Refresh watcher scan state after any successful ingest for `source_path`
/// (watcher, manual retry or ADR-0089 reconciliation).
///
/// Only existing scan-state rows for the path are updated; a manually ingested
/// path that was never watched is not enrolled. Updating `last_job_id` and the
/// accepted signature lets the next watcher scan observe the new committed
/// effect and consume a fully ingested directory (ADR-0094 C01).
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn refresh_album_state_after_ingest(
    pool: &PgPool,
    source_path: &str,
    signature: Option<&str>,
    job_id: i64,
) -> Result<u64, StoreError> {
    let updated = if let Some(signature) = signature {
        sqlx::query(
            "UPDATE auto_ingest_album_state \
             SET signature = $2, seen_signature = $2, last_job_id = $3, \
                 source_revision = $4, ignored_at = NULL, ignored_by = NULL, \
                 ignore_reason = NULL, updated_at = now() \
             WHERE source_path = $1",
        )
        .bind(source_path)
        .bind(signature)
        .bind(job_id)
        .bind(INBOUND_SOURCE_REVISION)
        .execute(pool)
        .await?
    } else {
        sqlx::query(
            "UPDATE auto_ingest_album_state \
             SET last_job_id = $2, source_revision = $3, ignored_at = NULL, \
                 ignored_by = NULL, ignore_reason = NULL, updated_at = now() \
             WHERE source_path = $1",
        )
        .bind(source_path)
        .bind(job_id)
        .bind(INBOUND_SOURCE_REVISION)
        .execute(pool)
        .await?
    };
    Ok(updated.rows_affected())
}

/// Delete watcher scan state rows matching any of the given source paths and
/// reset review-reconciliation backoff for them.
///
/// Used when an operator resolves/rejects a review or explicitly asks to retry;
/// the next watcher scan re-observes and the review reconciler becomes due again.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn rearm_source_paths(pool: &PgPool, source_paths: &[String]) -> Result<u64, StoreError> {
    if source_paths.is_empty() {
        return Ok(0);
    }
    let deleted = sqlx::query("DELETE FROM auto_ingest_album_state WHERE source_path = ANY($1)")
        .bind(source_paths)
        .execute(pool)
        .await?
        .rows_affected();
    sqlx::query("DELETE FROM review_reconciliation_state WHERE source_path = ANY($1)")
        .bind(source_paths)
        .execute(pool)
        .await?;
    Ok(deleted)
}

/// Repoint one existing drop-janitor schedule at a different drop directory.
///
/// Used only by the audited reconciliation path: the caller has already proven
/// that the schedule's configured drop is missing and that the watcher's drop
/// exists. Returns `true` when a live schedule row was updated.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn repoint_janitor_drop(
    pool: &PgPool,
    schedule_id: i64,
    drop_directory: &str,
    actor: &str,
) -> Result<bool, StoreError> {
    let updated: Option<(i64,)> = sqlx::query_as(
        "UPDATE job_schedule \
         SET payload_json = jsonb_set(payload_json::jsonb, '{dropDirectory}', \
                                      to_jsonb($2::text), true)::text, \
             revision = revision + 1, updated_by = $3, updated_at = now() \
         WHERE id = $1 AND kind = 'drop_janitor' AND retired_at IS NULL \
           AND payload_json IS NOT NULL \
           AND payload_json::jsonb ->> 'dropDirectory' IS DISTINCT FROM $2 \
         RETURNING id",
    )
    .bind(schedule_id)
    .bind(drop_directory)
    .bind(actor)
    .fetch_optional(pool)
    .await?;
    Ok(updated.is_some())
}

/// Install one drop-janitor schedule per active storage volume, exactly once.
///
/// The janitor is a job kind on the existing scheduler (ADR-0067 §4.2): one
/// durable `drop_janitor` schedule per active volume, seeded like the watcher and
/// controlled through the existing schedule endpoints. A retired janitor is a
/// durable opt-out and is never recreated.
///
/// The seeded payload pins the drop directory the volume's watcher actually
/// scans. Seeding the hardcoded default instead made every janitor cycle audit
/// `drop-missing` on installations whose watcher uses another drop such as
/// `complete` (ADR-0067 §4.2 requires the janitor to scan the resolved drop).
///
/// Returns the number of janitor schedules installed.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn ensure_volume_janitors(pool: &PgPool, now: Timestamp) -> Result<u64, StoreError> {
    let mut transaction = pool.begin().await?;
    sqlx::query("SELECT pg_advisory_xact_lock($1)")
        .bind(DROP_JANITOR_SEED_LOCK_KEY)
        .execute(&mut *transaction)
        .await?;
    let candidates: Vec<Uuid> = sqlx::query_scalar(
        "SELECT v.public_id FROM storage_volume v \
         WHERE v.status = 'active' \
           AND NOT EXISTS (SELECT 1 FROM job_schedule s \
                           WHERE s.kind = 'drop_janitor' \
                             AND position(concat('\"', v.public_id::text, '\"') \
                                            in coalesce(s.payload_json, '')) > 0) \
         ORDER BY v.created_at, v.public_id",
    )
    .fetch_all(&mut *transaction)
    .await?;
    if candidates.is_empty() {
        transaction.rollback().await?;
        return Ok(0);
    }
    // Resolve each active watcher's drop in the same transaction so the janitor
    // is seeded with the directory the watcher for that volume actually scans.
    let watcher_payloads: Vec<(String,)> = sqlx::query_as(
        "SELECT payload_json FROM job_schedule \
         WHERE kind = 'auto_ingest' AND retired_at IS NULL \
         ORDER BY created_at, public_id",
    )
    .fetch_all(&mut *transaction)
    .await?;
    let mut watcher_drops: std::collections::BTreeMap<Uuid, String> =
        std::collections::BTreeMap::new();
    for (payload,) in watcher_payloads {
        let Ok(value) = serde_json::from_str::<serde_json::Value>(&payload) else {
            continue;
        };
        let Some(volume) = value
            .get("volume")
            .and_then(serde_json::Value::as_str)
            .and_then(|text| Uuid::parse_str(text).ok())
        else {
            continue;
        };
        watcher_drops
            .entry(volume)
            .or_insert_with(|| watcher_drop_from_payload(&payload));
    }
    let mut installed = 0_u64;
    for volume in candidates {
        let public_id = PublicId::<kind::Job>::generate();
        let drop_directory = watcher_drops
            .get(&volume)
            .cloned()
            .unwrap_or_else(|| DEFAULT_DROP_DIRECTORY.to_owned());
        let payload = serde_json::json!({
            "action": "dropJanitor",
            "volume": volume.to_string(),
            "dropDirectory": drop_directory.clone(),
        })
        .to_string();
        sqlx::query(
            "INSERT INTO job_schedule \
             (public_id, kind, interval_ms, next_run_at, overlap_policy, payload_json, updated_by) \
             VALUES ($1, 'drop_janitor', $2, \
                     to_timestamp($3::bigint / 1000.0) + ($2 * interval '1 millisecond'), \
                     'coalesce', $4, 'system')",
        )
        .bind(public_id.as_uuid())
        .bind(DROP_JANITOR_INTERVAL_MS)
        .bind(i64::try_from(now.as_millis()).unwrap_or(i64::MAX))
        .bind(&payload)
        .execute(&mut *transaction)
        .await?;
        installed += 1;
        audit(
            &mut transaction,
            "job_schedule.drop_janitor_seed",
            &public_id.to_hyphenated(),
            &format!(
                "volume={} dropDirectory={drop_directory} interval_ms={DROP_JANITOR_INTERVAL_MS} enforce=false",
                volume.hyphenated()
            ),
        )
        .await?;
    }
    transaction.commit().await?;
    Ok(installed)
}

/// Per-directory watcher state joined with its latest ingest job and used by
/// the Inbound Storage diagnostics view.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WatcherIngestState {
    /// Inbound-relative release directory.
    pub source_path: String,
    /// Accepted content signature.
    pub signature: String,
    /// Last observed content signature (ADR-0051 quiescence).
    pub seen_signature: Option<String>,
    /// Latest job public id.
    pub last_job_id: Option<PublicId<kind::Job>>,
    /// Latest job state.
    pub last_job_state: Option<String>,
    /// Latest job failure class.
    pub failure_class: Option<String>,
    /// Latest job reason code.
    pub reason_code: Option<String>,
    /// Last watcher-state update in epoch milliseconds.
    pub last_scanned_at_ms: i64,
    /// Latest job update in epoch milliseconds.
    pub last_job_updated_at_ms: Option<i64>,
    /// Source metadata policy revision that wrote this state.
    pub source_revision: i32,
    /// Operator ignore timestamp, when the path is ignored (epoch milliseconds).
    pub ignored_at_ms: Option<i64>,
    /// Operator who ignored the path, when recorded.
    pub ignored_by: Option<String>,
    /// Operator reason for ignoring the path, when recorded.
    pub ignore_reason: Option<String>,
}

type WatcherIngestStateRow = (
    String,
    String,
    Option<String>,
    Option<Uuid>,
    Option<String>,
    Option<String>,
    Option<String>,
    i64,
    Option<i64>,
    i32,
    Option<i64>,
    Option<String>,
    Option<String>,
);

type LatestWatcherJobRow = (
    Uuid,
    String,
    Option<String>,
    Option<String>,
    i64,
    Option<i64>,
);

/// Latest watcher ingestion state for every directory recorded for a volume.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn volume_ingest_states(
    pool: &PgPool,
    volume: PublicId<kind::StorageVolume>,
) -> Result<Vec<WatcherIngestState>, StoreError> {
    let rows: Vec<WatcherIngestStateRow> = sqlx::query_as(
        "SELECT a.source_path, a.signature, a.seen_signature, j.public_id, j.state, \
                j.failure_class, j.reason_code, \
                (EXTRACT(EPOCH FROM a.updated_at) * 1000)::bigint, \
                CASE WHEN j.id IS NULL THEN NULL \
                     ELSE (EXTRACT(EPOCH FROM j.updated_at) * 1000)::bigint END, \
                a.source_revision, \
                CASE WHEN a.ignored_at IS NULL THEN NULL \
                     ELSE (EXTRACT(EPOCH FROM a.ignored_at) * 1000)::bigint END, \
                a.ignored_by, a.ignore_reason \
         FROM auto_ingest_album_state a \
         JOIN job_schedule s ON s.id = a.schedule_id \
         LEFT JOIN job j ON j.id = a.last_job_id \
         WHERE s.kind = 'auto_ingest' AND s.payload_json::jsonb ->> 'volume' = $1 \
         ORDER BY a.source_path",
    )
    .bind(volume.to_hyphenated())
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(
            |(
                source_path,
                signature,
                seen_signature,
                last_job_id,
                last_job_state,
                failure_class,
                reason_code,
                last_scanned_at_ms,
                last_job_updated_at_ms,
                source_revision,
                ignored_at_ms,
                ignored_by,
                ignore_reason,
            )| WatcherIngestState {
                source_path,
                signature,
                seen_signature,
                last_job_id: last_job_id.map(PublicId::from_uuid),
                last_job_state,
                failure_class,
                reason_code,
                last_scanned_at_ms,
                last_job_updated_at_ms,
                source_revision,
                ignored_at_ms,
                ignored_by,
                ignore_reason,
            },
        )
        .collect())
}

/// Latest watcher scan job and scan-audit counts for a volume.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LatestWatcherScan {
    /// Drop directory configured on the watcher.
    pub drop_directory: String,
    /// Latest scan job public id.
    pub job_id: Option<PublicId<kind::Job>>,
    /// Latest scan job state.
    pub state: Option<String>,
    /// Latest scan job failure class.
    pub failure_class: Option<String>,
    /// Latest scan job reason code.
    pub reason_code: Option<String>,
    /// Latest scan job creation time in epoch milliseconds.
    pub created_at_ms: Option<i64>,
    /// Latest scan job completion time in epoch milliseconds.
    pub completed_at_ms: Option<i64>,
    /// Latest scan-audit time in epoch milliseconds.
    pub scanned_at_ms: Option<i64>,
    /// Last scan candidate count.
    pub candidates: Option<i64>,
    /// Last scan enqueued count.
    pub enqueued: Option<i64>,
    /// Last scan deferred count.
    pub deferred: Option<i64>,
    /// Last scan skipped count.
    pub skipped: Option<i64>,
    /// Last scan removed count.
    pub removed: Option<i64>,
    /// Last scan consume-failure count.
    pub consume_failed: Option<i64>,
    /// Last scan empty-directory removal count.
    pub empty_dirs_removed: Option<i64>,
    /// Loose drop-root audio files ignored in the last scan, when recorded.
    pub root_audio_files_ignored: Option<i64>,
    /// Stable-handled directories skipped at emission in the last scan.
    pub stable_handled_skipped: Option<i64>,
    /// Operator-ignored directories skipped in the last scan.
    pub ignored_skipped: Option<i64>,
    /// Ignored root files (any type) reported in the last scan.
    pub ignored_root_files: Option<i64>,
    /// Artwork-only/residual non-candidate directories reported in the last scan.
    pub residue_dirs: Option<i64>,
    /// Excluded audiobook/spoken-word directories skipped in the last scan.
    pub excluded_skipped: Option<i64>,
}

fn scan_count(map: &std::collections::HashMap<String, String>, key: &str) -> Option<i64> {
    map.get(key).and_then(|value| value.parse::<i64>().ok())
}

fn parse_scan_detail(detail: &str) -> std::collections::HashMap<String, String> {
    detail
        .split_whitespace()
        .filter_map(|part| part.split_once('='))
        .map(|(key, value)| (key.to_owned(), value.to_owned()))
        .collect()
}

/// Latest scan job and scan-audit counts for a volume watcher.
///
/// Returns `None` when the volume has no `auto_ingest` watcher schedule.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn latest_watcher_scan(
    pool: &PgPool,
    volume: PublicId<kind::StorageVolume>,
) -> Result<Option<LatestWatcherScan>, StoreError> {
    let schedule: Option<(i64, Uuid, String)> = sqlx::query_as(
        "SELECT id, public_id, payload_json \
         FROM job_schedule \
         WHERE kind = 'auto_ingest' AND payload_json::jsonb ->> 'volume' = $1 \
         ORDER BY id LIMIT 1",
    )
    .bind(volume.to_hyphenated())
    .fetch_optional(pool)
    .await?;
    let Some((schedule_id, schedule_public_id, payload)) = schedule else {
        return Ok(None);
    };
    let drop_directory = serde_json::from_str::<serde_json::Value>(&payload)
        .ok()
        .and_then(|value| {
            value
                .get("dropDirectory")
                .and_then(serde_json::Value::as_str)
                .map(str::to_owned)
        })
        .unwrap_or_else(|| DEFAULT_DROP_DIRECTORY.to_owned());
    let job: Option<LatestWatcherJobRow> = sqlx::query_as(
        "SELECT j.public_id, j.state, j.failure_class, j.reason_code, \
                    (EXTRACT(EPOCH FROM j.created_at) * 1000)::bigint, \
                    CASE WHEN j.state IN ('succeeded', 'failed', 'cancelled') \
                         THEN (EXTRACT(EPOCH FROM j.updated_at) * 1000)::bigint \
                         ELSE NULL END \
             FROM job j \
             JOIN job_schedule_occurrence o ON o.job_id = j.id \
             WHERE o.schedule_id = $1 \
             ORDER BY j.id DESC LIMIT 1",
    )
    .bind(schedule_id)
    .fetch_optional(pool)
    .await?;
    let audit: Option<(String, i64)> = sqlx::query_as(
        "SELECT detail, (EXTRACT(EPOCH FROM created_at) * 1000)::bigint \
         FROM operations_audit \
         WHERE action = 'ingest.auto.scan' AND target = $1 \
         ORDER BY id DESC LIMIT 1",
    )
    .bind(schedule_public_id.hyphenated().to_string())
    .fetch_optional(pool)
    .await?;
    let counts = match audit.as_ref() {
        Some((detail, _)) => parse_scan_detail(detail),
        None => std::collections::HashMap::new(),
    };
    Ok(Some(LatestWatcherScan {
        drop_directory,
        job_id: job.as_ref().map(|row| PublicId::from_uuid(row.0)),
        state: job.as_ref().map(|row| row.1.clone()),
        failure_class: job.as_ref().and_then(|row| row.2.clone()),
        reason_code: job.as_ref().and_then(|row| row.3.clone()),
        created_at_ms: job.as_ref().map(|row| row.4),
        completed_at_ms: job.as_ref().and_then(|row| row.5),
        scanned_at_ms: audit.as_ref().map(|row| row.1),
        candidates: scan_count(&counts, "candidates"),
        enqueued: scan_count(&counts, "enqueued"),
        deferred: scan_count(&counts, "deferred"),
        skipped: scan_count(&counts, "skipped"),
        removed: scan_count(&counts, "removed"),
        consume_failed: scan_count(&counts, "consumeFailed"),
        empty_dirs_removed: scan_count(&counts, "emptyDirsRemoved"),
        root_audio_files_ignored: scan_count(&counts, "rootAudioFilesIgnored"),
        stable_handled_skipped: scan_count(&counts, "stableHandledSkipped"),
        ignored_skipped: scan_count(&counts, "ignoredSkipped"),
        ignored_root_files: scan_count(&counts, "ignoredRootFiles"),
        residue_dirs: scan_count(&counts, "residueDirs"),
        excluded_skipped: scan_count(&counts, "excludedSkipped"),
    }))
}
