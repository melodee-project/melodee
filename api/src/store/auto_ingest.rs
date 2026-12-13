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
type AlbumStateRow = (String, String, Option<String>, Option<Uuid>, Option<String>);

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
        "SELECT a.source_path, a.signature, j.state, j.public_id, a.seen_signature \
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
            |(source_path, signature, last_job_state, last_job_public_id, seen_signature)| {
                AlbumState {
                    source_path,
                    signature,
                    seen_signature,
                    last_job_state,
                    last_job_public_id: last_job_public_id.map(PublicId::from_uuid),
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
         (schedule_id, source_path, signature, last_job_id, seen_signature) \
         VALUES ($1, $2, $3, $4, $3) \
         ON CONFLICT (schedule_id, source_path) \
         DO UPDATE SET signature = excluded.signature, last_job_id = excluded.last_job_id, \
                       seen_signature = excluded.seen_signature, updated_at = now()",
    )
    .bind(schedule_id)
    .bind(source_path)
    .bind(signature)
    .bind(job)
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
         (schedule_id, source_path, signature, last_job_id, seen_signature) \
         VALUES ($1, $2, $3, NULL, $3) \
         ON CONFLICT (schedule_id, source_path) \
         DO UPDATE SET seen_signature = excluded.seen_signature, updated_at = now()",
    )
    .bind(schedule_id)
    .bind(source_path)
    .bind(signature)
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
fn watcher_drop_from_payload(payload: &str) -> String {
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
