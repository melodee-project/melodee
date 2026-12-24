//! Operational controls: capabilities, job-type controls, schedules, cancellation,
//! retry, progress and audit (S2-05).
//!
//! Durable policy lives in PostgreSQL; transient progress is a single snapshot row
//! per job, never an unbounded event history. Scheduled runs are coalesced to the
//! latest missed occurrence and deduplicated by a stable key, so a scheduler retry
//! or a second process cannot enqueue the same occurrence twice.

use melodee_domain::jobs::JobId;
use melodee_domain::public_id::{PublicId, kind};
use melodee_domain::reporting::Timestamp;
use sqlx::PgPool;
use sqlx::types::Uuid;

use super::StoreError;
use super::reporting::RecordOutcome;

/// Allowed administrative capabilities.
pub const CAPABILITIES: [&str; 6] = [
    "admin_jobs",
    "admin_catalog",
    "admin_storage",
    "admin_providers",
    "admin_reports",
    "admin_accounts",
];

type RawControl = (String, bool, bool, i32, i16, i64, i32, i64, i32, i64);
type RawSnapshot = (
    Uuid,
    String,
    String,
    bool,
    Option<String>,
    Option<i16>,
    Option<i64>,
);

/// One configurable job-type control.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JobTypeControl {
    /// Job kind.
    pub kind: String,
    /// Whether new claims are allowed.
    pub enabled: bool,
    /// Administrative pause (stronger than enabled false in display only).
    pub paused: bool,
    /// Effective per-type concurrency cap.
    pub max_running: i32,
    /// Scheduling priority adjustment.
    pub priority_delta: i16,
    /// Logical attempt timeout (policy value; worker enforcement is S2-05).
    pub timeout_ms: i64,
    /// Attempt bound for new jobs.
    pub max_attempts: i32,
    /// Retry delay policy.
    pub retry_delay_ms: i64,
    /// Per-job batch bound.
    pub batch_size: i32,
    /// Optimistic revision.
    pub revision: i64,
}

/// Update payload for a job-type control.
#[derive(Debug, Clone, Copy)]
pub struct JobControlUpdate {
    /// Whether new claims are allowed.
    pub enabled: bool,
    /// Administrative pause.
    pub paused: bool,
    /// Per-type concurrency cap.
    pub max_running: i32,
    /// Priority adjustment.
    pub priority_delta: i16,
    /// Attempt timeout policy.
    pub timeout_ms: i64,
    /// Attempt bound.
    pub max_attempts: i32,
    /// Retry delay policy.
    pub retry_delay_ms: i64,
    /// Batch bound.
    pub batch_size: i32,
    /// Revision the caller read.
    pub expected_revision: i64,
}

type DueSchedule = (i64, Uuid, String, i64, i64, String, Option<String>);

/// One durable schedule.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JobSchedule {
    /// Public id.
    pub public_id: PublicId<kind::Job>,
    /// Job kind.
    pub kind: String,
    /// Interval.
    pub interval_ms: i64,
    /// Next run epoch milliseconds.
    pub next_run_at_ms: i64,
    /// Enabled.
    pub enabled: bool,
    /// Overlap policy.
    pub overlap_policy: String,
    /// Optimistic revision.
    pub revision: i64,
    /// Whether a scalar job payload is attached.
    pub has_payload: bool,
}

/// Input for [`create_schedule`].
#[derive(Debug, Clone, Copy)]
pub struct NewJobSchedule<'a> {
    /// Job kind.
    pub kind: &'a str,
    /// Interval in milliseconds.
    pub interval_ms: u64,
    /// First run instant.
    pub next_run_at: Timestamp,
    /// `coalesce`, `skip` or `queue`.
    pub overlap_policy: &'a str,
    /// Optional bounded scalar payload.
    pub payload: Option<&'a str>,
    /// Actor.
    pub actor: &'a str,
}

/// Outcome of a cancellation request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CancelOutcome {
    /// A queued job was cancelled immediately.
    Cancelled,
    /// A running job was asked to stop at a safe boundary.
    Requested,
}

/// A job plus its latest progress snapshot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JobSnapshot {
    /// Public id.
    pub public_id: JobId,
    /// Kind.
    pub kind: String,
    /// State.
    pub state: String,
    /// Whether cancellation was requested.
    pub cancel_requested: bool,
    /// Progress stage.
    pub stage: Option<String>,
    /// Progress percent.
    pub percent: Option<i16>,
    /// Bytes processed.
    pub bytes_processed: Option<i64>,
}

// ------------------------------------------------------------------------- //
// Capabilities
// ------------------------------------------------------------------------- //

fn validate_capability(capability: &str) -> Result<(), StoreError> {
    if CAPABILITIES.contains(&capability) {
        Ok(())
    } else {
        Err(StoreError::InvalidInput(format!(
            "unknown capability {capability:?}"
        )))
    }
}

/// Grant a capability idempotently.
///
/// # Errors
/// Returns [`StoreError`] for invalid input or database failure.
pub async fn grant_capability(
    pool: &PgPool,
    account: PublicId<kind::Account>,
    capability: &str,
    actor: &str,
) -> Result<RecordOutcome<i64>, StoreError> {
    validate_capability(capability)?;
    if actor.trim().is_empty() {
        return Err(StoreError::InvalidInput(
            "actor must not be blank".to_owned(),
        ));
    }
    let inserted: Option<(i64,)> = sqlx::query_as(
        "INSERT INTO account_capability (account_id, capability, granted_by) \
         SELECT id, $2, $3 FROM account WHERE public_id = $1 \
         ON CONFLICT (account_id, capability) WHERE revoked_at IS NULL DO NOTHING \
         RETURNING id",
    )
    .bind(account.as_uuid())
    .bind(capability)
    .bind(actor)
    .fetch_optional(pool)
    .await?;
    if let Some((id,)) = inserted {
        audit(
            pool,
            actor,
            "capability.grant",
            capability,
            "capability granted",
        )
        .await?;
        return Ok(RecordOutcome::Recorded(id));
    }
    let existing: Option<(i64,)> = sqlx::query_as(
        "SELECT c.id FROM account_capability c JOIN account a ON a.id = c.account_id \
         WHERE a.public_id = $1 AND c.capability = $2 AND c.revoked_at IS NULL",
    )
    .bind(account.as_uuid())
    .bind(capability)
    .fetch_optional(pool)
    .await?;
    existing
        .map(|(id,)| RecordOutcome::AlreadyRecorded(id))
        .ok_or(StoreError::NotFound)
}

/// Revoke an active capability.
///
/// # Errors
/// Returns [`StoreError`] for invalid input or database failure.
pub async fn revoke_capability(
    pool: &PgPool,
    account: PublicId<kind::Account>,
    capability: &str,
    actor: &str,
) -> Result<bool, StoreError> {
    validate_capability(capability)?;
    // The last-administrator invariant must hold atomically across concurrent
    // capability revocations, so the check and the update share one transaction
    // under the account-administration advisory lock.
    let mut tx = pool.begin().await?;
    sqlx::query("SELECT pg_advisory_xact_lock($1)")
        .bind(super::accounts::ADMINISTRATION_LOCK)
        .execute(&mut *tx)
        .await?;
    if capability == "admin_accounts" {
        let remaining: (i64,) = sqlx::query_as(
            "SELECT count(DISTINCT c.account_id)::bigint FROM account_capability c \
             JOIN account a ON a.id = c.account_id \
             WHERE c.capability = $1 AND c.revoked_at IS NULL \
               AND a.status = 'active' AND a.public_id <> $2",
        )
        .bind(capability)
        .bind(account.as_uuid())
        .fetch_one(&mut *tx)
        .await?;
        if remaining.0 == 0 {
            return Err(StoreError::LastAdministrator);
        }
    }
    let updated = sqlx::query(
        "UPDATE account_capability c SET revoked_at = now() FROM account a \
         WHERE a.id = c.account_id AND a.public_id = $1 AND c.capability = $2 \
           AND c.revoked_at IS NULL",
    )
    .bind(account.as_uuid())
    .bind(capability)
    .execute(&mut *tx)
    .await?;
    if updated.rows_affected() > 0 {
        tx.commit().await?;
        audit(
            pool,
            actor,
            "capability.revoke",
            capability,
            "capability revoked",
        )
        .await?;
        Ok(true)
    } else {
        Ok(false)
    }
}

/// Whether an account currently holds a capability.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn has_capability(
    pool: &PgPool,
    account_key: i64,
    capability: &str,
) -> Result<bool, StoreError> {
    validate_capability(capability)?;
    let row: Option<(i32,)> = sqlx::query_as(
        "SELECT 1 FROM account_capability \
         WHERE account_id = $1 AND capability = $2 AND revoked_at IS NULL",
    )
    .bind(account_key)
    .bind(capability)
    .fetch_optional(pool)
    .await?;
    Ok(row.is_some())
}

// ------------------------------------------------------------------------- //
// Job-type controls
// ------------------------------------------------------------------------- //

/// Read every job-type control ordered by kind.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn job_controls(pool: &PgPool) -> Result<Vec<JobTypeControl>, StoreError> {
    let rows: Vec<RawControl> = sqlx::query_as(
        "SELECT kind, enabled, paused, max_running, priority_delta, timeout_ms, \
                max_attempts, retry_delay_ms, batch_size, revision \
         FROM job_type_control ORDER BY kind",
    )
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(
            |(
                kind,
                enabled,
                paused,
                max_running,
                priority_delta,
                timeout_ms,
                max_attempts,
                retry_delay_ms,
                batch_size,
                revision,
            )| JobTypeControl {
                kind,
                enabled,
                paused,
                max_running,
                priority_delta,
                timeout_ms,
                max_attempts,
                retry_delay_ms,
                batch_size,
                revision,
            },
        )
        .collect())
}

/// Update one job-type control with optimistic revision checking.
///
/// # Errors
/// Returns [`StoreError::RevisionConflict`] for a stale revision,
/// [`StoreError::NotFound`] for an unknown kind and validation errors.
pub async fn set_job_control(
    pool: &PgPool,
    kind: &str,
    update: &JobControlUpdate,
    actor: &str,
) -> Result<i64, StoreError> {
    if update.max_running < 0
        || update.timeout_ms <= 0
        || update.max_attempts < 1
        || update.retry_delay_ms < 0
        || update.batch_size < 1
    {
        return Err(StoreError::InvalidInput(
            "job control values are out of range".to_owned(),
        ));
    }
    if actor.trim().is_empty() {
        return Err(StoreError::InvalidInput(
            "actor must not be blank".to_owned(),
        ));
    }
    let row: Option<(i64,)> = sqlx::query_as(
        "UPDATE job_type_control SET enabled = $3, paused = $4, max_running = $5, \
                priority_delta = $6, timeout_ms = $7, max_attempts = $8, \
                retry_delay_ms = $9, batch_size = $10, revision = revision + 1, \
                updated_by = $11, updated_at = now() \
         WHERE kind = $1 AND revision = $2 RETURNING revision",
    )
    .bind(kind)
    .bind(update.expected_revision)
    .bind(update.enabled)
    .bind(update.paused)
    .bind(update.max_running)
    .bind(update.priority_delta)
    .bind(update.timeout_ms)
    .bind(update.max_attempts)
    .bind(update.retry_delay_ms)
    .bind(update.batch_size)
    .bind(actor)
    .fetch_optional(pool)
    .await?;
    if let Some((revision,)) = row {
        audit(
            pool,
            actor,
            "job_control.update",
            kind,
            &format!(
                "enabled={} paused={} max_running={} revision={revision}",
                update.enabled, update.paused, update.max_running
            ),
        )
        .await?;
        return Ok(revision);
    }
    let exists: Option<(i32,)> = sqlx::query_as("SELECT 1 FROM job_type_control WHERE kind = $1")
        .bind(kind)
        .fetch_optional(pool)
        .await?;
    if exists.is_some() {
        Err(StoreError::RevisionConflict {
            scope: format!("job_type_control.{kind}"),
        })
    } else {
        Err(StoreError::NotFound)
    }
}

// ------------------------------------------------------------------------- //
// Schedules
// ------------------------------------------------------------------------- //

fn validate_kind(kind: &str) -> Result<(), StoreError> {
    if melodee_domain::jobs::JobKind::ALL
        .iter()
        .any(|candidate| candidate.as_str() == kind)
    {
        Ok(())
    } else {
        Err(StoreError::InvalidInput(format!(
            "unknown job kind {kind:?}"
        )))
    }
}

fn validate_policy(policy: &str) -> Result<(), StoreError> {
    if matches!(policy, "coalesce" | "skip" | "queue") {
        Ok(())
    } else {
        Err(StoreError::InvalidInput(format!(
            "overlap policy must be coalesce, skip or queue, got {policy:?}"
        )))
    }
}

/// Create a durable schedule.
///
/// # Errors
/// Returns [`StoreError`] for invalid kind/interval/policy or database failure.
pub async fn create_schedule(
    pool: &PgPool,
    input: &NewJobSchedule<'_>,
) -> Result<RecordOutcome<JobSchedule>, StoreError> {
    validate_kind(input.kind)?;
    validate_policy(input.overlap_policy)?;
    if input.interval_ms == 0 || input.actor.trim().is_empty() {
        return Err(StoreError::InvalidInput(
            "schedule interval must be positive and actor non-blank".to_owned(),
        ));
    }
    if input
        .payload
        .is_some_and(|payload| payload.is_empty() || payload.len() > 8_192)
    {
        return Err(StoreError::InvalidInput(
            "schedule payload must be 1..8192 bytes".to_owned(),
        ));
    }
    let public_id = PublicId::<kind::Job>::generate();
    let (id,): (i64,) = sqlx::query_as(
        "INSERT INTO job_schedule \
         (public_id, kind, interval_ms, next_run_at, overlap_policy, payload_json, updated_by) \
         VALUES ($1, $2, $3, to_timestamp($4::bigint / 1000.0), $5, $6, $7) RETURNING id",
    )
    .bind(public_id.as_uuid())
    .bind(input.kind)
    .bind(i64::try_from(input.interval_ms).unwrap_or(i64::MAX))
    .bind(i64::try_from(input.next_run_at.as_millis()).unwrap_or(i64::MAX))
    .bind(input.overlap_policy)
    .bind(input.payload)
    .bind(input.actor)
    .fetch_one(pool)
    .await?;
    audit(
        pool,
        input.actor,
        "job_schedule.create",
        &public_id.to_hyphenated(),
        &format!("kind={} interval_ms={}", input.kind, input.interval_ms),
    )
    .await?;
    let _ = id;
    list_schedules(pool)
        .await?
        .into_iter()
        .find(|schedule| schedule.public_id == public_id)
        .map(RecordOutcome::Recorded)
        .ok_or(StoreError::NotFound)
}

/// List schedules ordered by next run.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn list_schedules(pool: &PgPool) -> Result<Vec<JobSchedule>, StoreError> {
    type ScheduleRow = (Uuid, String, i64, i64, bool, String, i64, bool);
    let rows: Vec<ScheduleRow> = sqlx::query_as(
        "SELECT public_id, kind, interval_ms, \
                (EXTRACT(EPOCH FROM next_run_at) * 1000)::bigint, enabled, \
                overlap_policy, revision, payload_json IS NOT NULL \
         FROM job_schedule WHERE retired_at IS NULL ORDER BY next_run_at, public_id",
    )
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(
            |(
                public_id,
                kind,
                interval_ms,
                next_run_at_ms,
                enabled,
                overlap_policy,
                revision,
                has_payload,
            )| {
                JobSchedule {
                    public_id: PublicId::from_uuid(public_id),
                    kind,
                    interval_ms,
                    next_run_at_ms,
                    enabled,
                    overlap_policy,
                    revision,
                    has_payload,
                }
            },
        )
        .collect())
}

/// Enable/pause a schedule with optimistic revision checking.
///
/// # Errors
/// Returns [`StoreError::RevisionConflict`] for a stale revision and
/// [`StoreError::NotFound`] for an unknown schedule.
pub async fn set_schedule_enabled(
    pool: &PgPool,
    schedule: PublicId<kind::Job>,
    enabled: bool,
    expected_revision: i64,
    actor: &str,
) -> Result<i64, StoreError> {
    let row: Option<(i64,)> = sqlx::query_as(
        "UPDATE job_schedule SET enabled = $3, revision = revision + 1, \
                updated_by = $4, updated_at = now() \
         WHERE public_id = $1 AND revision = $2 AND retired_at IS NULL RETURNING revision",
    )
    .bind(schedule.as_uuid())
    .bind(expected_revision)
    .bind(enabled)
    .bind(actor)
    .fetch_optional(pool)
    .await?;
    if let Some((revision,)) = row {
        audit(
            pool,
            actor,
            "job_schedule.update",
            &schedule.to_hyphenated(),
            &format!("enabled={enabled} revision={revision}"),
        )
        .await?;
        Ok(revision)
    } else {
        Err(StoreError::RevisionConflict {
            scope: "job_schedule".to_owned(),
        })
    }
}

/// Delete a schedule. Already queued jobs are not deleted.
///
/// # Errors
/// Returns [`StoreError::NotFound`] for an unknown schedule.
pub async fn delete_schedule(
    pool: &PgPool,
    schedule: PublicId<kind::Job>,
    actor: &str,
) -> Result<(), StoreError> {
    let retired = sqlx::query(
        "UPDATE job_schedule SET retired_at = now(), retired_by = $2, enabled = FALSE, \
                revision = revision + 1, updated_by = $2, updated_at = now() \
         WHERE public_id = $1 AND retired_at IS NULL",
    )
    .bind(schedule.as_uuid())
    .bind(actor)
    .execute(pool)
    .await?;
    if retired.rows_affected() == 0 {
        let exists: Option<(i32,)> =
            sqlx::query_as("SELECT 1 FROM job_schedule WHERE public_id = $1")
                .bind(schedule.as_uuid())
                .fetch_optional(pool)
                .await?;
        if exists.is_none() {
            return Err(StoreError::NotFound);
        }
        // Idempotent retire: the schedule and its history are already retained.
        return Ok(());
    }
    audit(
        pool,
        actor,
        "job_schedule.retire",
        &schedule.to_hyphenated(),
        "schedule retired; occurrence/job and audit history retained",
    )
    .await?;
    Ok(())
}

/// Advisory-lock key that serializes reference-schedule installation.
const REFERENCE_SCHEDULE_LOCK_KEY: i64 = 0x4D45_4C4F_4445_5343;

/// Reviewed maintenance schedule interval (24 hours).
pub const MAINTENANCE_INTERVAL_MS: i64 = 24 * 60 * 60 * 1_000;

/// Advisory lock serialising the review-reconciliation schedule seed (ADR-0089).
const REVIEW_RECONCILE_LOCK_KEY: i64 = 0x4D45_4C4F_5243_494C;

/// How often the global review-reconciliation job runs (ADR-0089).
///
/// Five minutes balances draining a large stale review backlog (bounded batch
/// per cycle) against the ingest queue's throughput, so reconciliation never
/// enqueues faster than ingestion can consume.
pub const REVIEW_RECONCILE_INTERVAL_MS: i64 = 5 * 60 * 1_000;

/// Install the reviewed maintenance schedules once for an installation.
///
/// A fresh installation must execute retention cleanup automatically; handlers
/// alone are not execution evidence. The cleanup schedule is created due
/// immediately and then every [`MAINTENANCE_INTERVAL_MS`]. Installation is
/// idempotent and never recreates a schedule the operator retired or replaced:
/// any existing cleanup schedule (including a retired one) suppresses the seed,
/// so a restart cannot duplicate maintenance work.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn ensure_reference_schedules(pool: &PgPool, now: Timestamp) -> Result<u64, StoreError> {
    let mut transaction = pool.begin().await?;
    sqlx::query("SELECT pg_advisory_xact_lock($1)")
        .bind(REFERENCE_SCHEDULE_LOCK_KEY)
        .execute(&mut *transaction)
        .await?;
    let existing: Option<(i32,)> =
        sqlx::query_as("SELECT 1 FROM job_schedule WHERE kind = 'cleanup' LIMIT 1")
            .fetch_optional(&mut *transaction)
            .await?;
    if existing.is_some() {
        transaction.rollback().await?;
        return Ok(0);
    }
    let public_id = PublicId::<kind::Job>::generate();
    sqlx::query(
        "INSERT INTO job_schedule \
         (public_id, kind, interval_ms, next_run_at, overlap_policy, updated_by) \
         VALUES ($1, 'cleanup', $2, to_timestamp($3::bigint / 1000.0), 'coalesce', 'system')",
    )
    .bind(public_id.as_uuid())
    .bind(MAINTENANCE_INTERVAL_MS)
    .bind(i64::try_from(now.as_millis()).unwrap_or(i64::MAX))
    .execute(&mut *transaction)
    .await?;
    transaction.commit().await?;
    audit(
        pool,
        "system",
        "job_schedule.seed",
        &public_id.to_hyphenated(),
        &format!("kind=cleanup interval_ms={MAINTENANCE_INTERVAL_MS}"),
    )
    .await?;
    Ok(1)
}

/// Seed the single global review-reconciliation schedule (ADR-0089).
///
/// Idempotent: a `review_reconcile` schedule is seeded only when none exists, so
/// restarts and upgrades never duplicate it. Unlike the per-volume auto-ingest
/// watchers, the reconciler is installation-wide — one schedule drains the whole
/// open-review queue in bounded batches.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn ensure_review_reconciler(pool: &PgPool, now: Timestamp) -> Result<u64, StoreError> {
    let mut transaction = pool.begin().await?;
    sqlx::query("SELECT pg_advisory_xact_lock($1)")
        .bind(REVIEW_RECONCILE_LOCK_KEY)
        .execute(&mut *transaction)
        .await?;
    let existing: Option<(i32,)> =
        sqlx::query_as("SELECT 1 FROM job_schedule WHERE kind = 'review_reconcile' LIMIT 1")
            .fetch_optional(&mut *transaction)
            .await?;
    if existing.is_some() {
        transaction.rollback().await?;
        return Ok(0);
    }
    let public_id = PublicId::<kind::Job>::generate();
    sqlx::query(
        "INSERT INTO job_schedule \
         (public_id, kind, interval_ms, next_run_at, overlap_policy, updated_by) \
         VALUES ($1, 'review_reconcile', $2, to_timestamp($3::bigint / 1000.0) \
                 + ($2 * interval '1 millisecond'), 'coalesce', 'system')",
    )
    .bind(public_id.as_uuid())
    .bind(REVIEW_RECONCILE_INTERVAL_MS)
    .bind(i64::try_from(now.as_millis()).unwrap_or(i64::MAX))
    .execute(&mut *transaction)
    .await?;
    transaction.commit().await?;
    audit(
        pool,
        "system",
        "job_schedule.seed",
        &public_id.to_hyphenated(),
        &format!("kind=review_reconcile interval_ms={REVIEW_RECONCILE_INTERVAL_MS}"),
    )
    .await?;
    Ok(1)
}

/// Advisory lock serialising the artwork nightly-slot schedule seed.
const ARTWORK_SCHEDULE_LOCK_KEY: i64 = 0x4D45_4C4F_4152_5457;

/// How often the artwork night-slot guard runs. The handler enforces the
/// configured local-time minute and a durable once-per-local-date guard, so a
/// frequent scheduler tick cannot produce more than one logical nightly sweep
/// and survives missed runs and DST changes.
pub const ARTWORK_SCHEDULE_INTERVAL_MS: i64 = 15 * 60 * 1_000;

/// Install the single idempotent **Find missing artwork** schedule.
///
/// Any existing `artwork_search` schedule (including a retired one) suppresses
/// the seed, so an operator pause/delete/replace is never undone by a restart.
/// The schedule enqueues a bounded slot-check job; the handler owns the
/// local-time comparison and the one-batch-per-date uniqueness constraint.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn ensure_artwork_schedule(pool: &PgPool, now: Timestamp) -> Result<u64, StoreError> {
    let mut transaction = pool.begin().await?;
    sqlx::query("SELECT pg_advisory_xact_lock($1)")
        .bind(ARTWORK_SCHEDULE_LOCK_KEY)
        .execute(&mut *transaction)
        .await?;
    let existing: Option<(i32,)> =
        sqlx::query_as("SELECT 1 FROM job_schedule WHERE kind = 'artwork_search' LIMIT 1")
            .fetch_optional(&mut *transaction)
            .await?;
    if existing.is_some() {
        transaction.rollback().await?;
        return Ok(0);
    }
    let public_id = PublicId::<kind::Job>::generate();
    sqlx::query(
        "INSERT INTO job_schedule \
         (public_id, kind, interval_ms, next_run_at, overlap_policy, payload_json, updated_by) \
         VALUES ($1, 'artwork_search', $2, \
                 to_timestamp($3::bigint / 1000.0) + ($2 * interval '1 millisecond'), \
                 'skip', $4, 'system')",
    )
    .bind(public_id.as_uuid())
    .bind(ARTWORK_SCHEDULE_INTERVAL_MS)
    .bind(i64::try_from(now.as_millis()).unwrap_or(i64::MAX))
    .bind(r#"{"mode":"nightly_slot"}"#)
    .execute(&mut *transaction)
    .await?;
    transaction.commit().await?;
    audit(
        pool,
        "system",
        "job_schedule.seed",
        &public_id.to_hyphenated(),
        &format!(
            "kind=artwork_search interval_ms={ARTWORK_SCHEDULE_INTERVAL_MS} local-time guard owned by handler"
        ),
    )
    .await?;
    Ok(1)
}

/// Coalesce missed intervals and enqueue one job per due schedule.
///
/// Returns the number of newly enqueued occurrences. Re-running for the same
/// instant is idempotent through the schedule occurrence key.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
#[allow(clippy::too_many_lines)] // occurrence/payload sequence is explicit
pub async fn enqueue_due_schedules(
    pool: &PgPool,
    now: Timestamp,
    max_schedules: u32,
) -> Result<u64, StoreError> {
    let now_ms = i64::try_from(now.as_millis()).unwrap_or(i64::MAX);
    let mut tx = pool.begin().await?;
    let due: Vec<DueSchedule> = sqlx::query_as(
        "SELECT id, public_id, kind, interval_ms, \
                (EXTRACT(EPOCH FROM next_run_at) * 1000)::bigint, overlap_policy, payload_json \
         FROM job_schedule WHERE enabled AND retired_at IS NULL AND next_run_at <= to_timestamp($1::bigint / 1000.0) \
         ORDER BY next_run_at LIMIT $2 FOR UPDATE SKIP LOCKED",
    )
    .bind(now_ms)
    .bind(i64::from(max_schedules.clamp(1, 100)))
    .fetch_all(&mut *tx)
    .await?;
    let control_attempts: std::collections::BTreeMap<String, (i32, i16)> =
        sqlx::query_as("SELECT kind, max_attempts, priority_delta FROM job_type_control")
            .fetch_all(&mut *tx)
            .await?
            .into_iter()
            .map(|(kind, attempts, priority): (String, i32, i16)| (kind, (attempts, priority)))
            .collect();
    let mut enqueued = 0_u64;
    for (schedule_id, schedule_public, kind, interval_ms, next_run_ms, policy, payload) in due {
        let interval = interval_ms.max(1);
        let elapsed = now_ms.saturating_sub(next_run_ms);
        let skipped = elapsed / interval;
        let occurrence_ms = next_run_ms.saturating_add(skipped.saturating_mul(interval));
        let next_after = occurrence_ms.saturating_add(interval);
        if policy == "skip" {
            let active: Option<(i32,)> = sqlx::query_as(
                "SELECT 1 FROM job_schedule_occurrence o JOIN job j ON j.id = o.job_id \
                 WHERE o.schedule_id = $1 AND j.state IN ('queued', 'running') LIMIT 1",
            )
            .bind(schedule_id)
            .fetch_optional(&mut *tx)
            .await?;
            if active.is_some() {
                sqlx::query(
                    "UPDATE job_schedule SET next_run_at = to_timestamp($2::bigint / 1000.0), \
                     last_run_at = to_timestamp($3::bigint / 1000.0), updated_at = now() \
                     WHERE id = $1",
                )
                .bind(schedule_id)
                .bind(next_after)
                .bind(occurrence_ms)
                .execute(&mut *tx)
                .await?;
                continue;
            }
        }
        let dedupe = format!("schedule:{schedule_public}:{occurrence_ms}");
        let (attempts, priority) = control_attempts.get(&kind).copied().unwrap_or((3, 0));
        let inserted: Option<(i64,)> = sqlx::query_as(
            "INSERT INTO job \
             (public_id, kind, state, priority, max_attempts, run_after, dedupe_key) \
             VALUES ($1, $2, 'queued', $3, $4, to_timestamp($5::bigint / 1000.0), $6) \
             ON CONFLICT (dedupe_key) WHERE dedupe_key IS NOT NULL DO NOTHING RETURNING id",
        )
        .bind(PublicId::<kind::Job>::generate().as_uuid())
        .bind(&kind)
        .bind(priority)
        .bind(attempts)
        .bind(occurrence_ms)
        .bind(&dedupe)
        .fetch_optional(&mut *tx)
        .await?;
        let job_id = if let Some((id,)) = inserted {
            insert_requirements(&mut tx, id, &kind).await?;
            enqueued = enqueued.saturating_add(1);
            id
        } else {
            let (id,): (i64,) = sqlx::query_as("SELECT id FROM job WHERE dedupe_key = $1")
                .bind(&dedupe)
                .fetch_one(&mut *tx)
                .await?;
            id
        };
        if let Some(payload) = &payload {
            sqlx::query(
                "INSERT INTO job_argument (job_id, payload_json) VALUES ($1, $2) \
                 ON CONFLICT (job_id) DO NOTHING",
            )
            .bind(job_id)
            .bind(payload)
            .execute(&mut *tx)
            .await?;
        }
        sqlx::query(
            "INSERT INTO job_schedule_occurrence (schedule_id, occurrence_at, job_id) \
             VALUES ($1, to_timestamp($2::bigint / 1000.0), $3) \
             ON CONFLICT DO NOTHING",
        )
        .bind(schedule_id)
        .bind(occurrence_ms)
        .bind(job_id)
        .execute(&mut *tx)
        .await?;
        sqlx::query(
            "UPDATE job_schedule SET next_run_at = to_timestamp($2::bigint / 1000.0), \
             last_run_at = to_timestamp($3::bigint / 1000.0), updated_at = now() WHERE id = $1",
        )
        .bind(schedule_id)
        .bind(next_after)
        .bind(occurrence_ms)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    Ok(enqueued)
}

async fn insert_requirements(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    job_id: i64,
    kind: &str,
) -> Result<(), StoreError> {
    let resources: &[&str] = match kind {
        "probe" | "normalize" | "publish" => &["subprocess", "cpu"],
        "ingest" => &["io", "cpu"],
        "reassess" => &["cpu"],
        _ => &["io"],
    };
    for resource in resources {
        sqlx::query(
            "INSERT INTO job_resource_requirement (job_id, resource) VALUES ($1, $2) \
             ON CONFLICT DO NOTHING",
        )
        .bind(job_id)
        .bind(*resource)
        .execute(&mut **tx)
        .await?;
    }
    Ok(())
}

// ------------------------------------------------------------------------- //
// Cancellation, retry and progress
// ------------------------------------------------------------------------- //

/// Cancel a queued job or request cancellation of a running one.
///
/// # Errors
/// Returns [`StoreError::NotFound`] for an unknown job and
/// [`StoreError::InvalidState`] for a terminal job.
pub async fn cancel_job(
    pool: &PgPool,
    job: JobId,
    actor: &str,
    reason: &str,
) -> Result<CancelOutcome, StoreError> {
    if actor.trim().is_empty() || reason.trim().is_empty() {
        return Err(StoreError::InvalidInput(
            "cancel actor and reason must not be blank".to_owned(),
        ));
    }
    let mut tx = pool.begin().await?;
    let row: Option<(i64, String)> =
        sqlx::query_as("SELECT id, state FROM job WHERE public_id = $1 FOR UPDATE")
            .bind(job.public_id().as_uuid())
            .fetch_optional(&mut *tx)
            .await?;
    let Some((id, state)) = row else {
        return Err(StoreError::NotFound);
    };
    let outcome = match state.as_str() {
        "queued" => {
            sqlx::query(
                "UPDATE job SET state = 'cancelled', cancel_requested_at = now(), \
                 reason_code = 'operator_cancelled', updated_at = now() WHERE id = $1",
            )
            .bind(id)
            .execute(&mut *tx)
            .await?;
            CancelOutcome::Cancelled
        }
        "running" => {
            sqlx::query(
                "UPDATE job SET cancel_requested_at = now(), updated_at = now() WHERE id = $1",
            )
            .bind(id)
            .execute(&mut *tx)
            .await?;
            CancelOutcome::Requested
        }
        other => {
            return Err(StoreError::InvalidState {
                entity: "job",
                state: other.to_owned(),
            });
        }
    };
    tx.commit().await?;
    audit(
        pool,
        actor,
        "job.cancel",
        &job.public_id().to_hyphenated(),
        reason,
    )
    .await?;
    Ok(outcome)
}

/// Requeue a failed or cancelled job as the same durable work.
///
/// # Errors
/// Returns [`StoreError::NotFound`] or [`StoreError::InvalidState`].
pub async fn retry_job(
    pool: &PgPool,
    job: JobId,
    actor: &str,
    reason: &str,
) -> Result<(), StoreError> {
    if actor.trim().is_empty() || reason.trim().is_empty() {
        return Err(StoreError::InvalidInput(
            "retry actor and reason must not be blank".to_owned(),
        ));
    }
    let updated = sqlx::query(
        "WITH last AS ( \
           SELECT COALESCE(MAX(a.attempt_number), 0) AS n \
           FROM job_attempt a JOIN job j ON j.id = a.job_id \
           WHERE j.public_id = $1 \
         ) \
         UPDATE job SET state = 'queued', \
                attempts = last.n, \
                max_attempts = GREATEST(max_attempts, last.n + 1), \
                run_after = now(), \
                failure_class = NULL, reason_code = NULL, lease_owner = NULL, \
                lease_expires_at = NULL, cancel_requested_at = NULL, updated_at = now() \
         FROM last \
         WHERE public_id = $1 AND ( \
           state IN ('failed', 'cancelled') \
           OR ( \
             state = 'succeeded' AND kind = 'ingest' AND EXISTS ( \
               SELECT 1 FROM ingestion_review r \
               JOIN ingestion_operation o ON o.id = r.operation_id \
               WHERE o.public_id = job.public_id \
                 AND r.reason_code = 'ingest.identity_conflict' \
                 AND r.state = 'resolved' \
             ) \
           ) \
         )",
    )
    .bind(job.public_id().as_uuid())
    .execute(pool)
    .await?;
    if updated.rows_affected() == 0 {
        let state: Option<(String,)> = sqlx::query_as("SELECT state FROM job WHERE public_id = $1")
            .bind(job.public_id().as_uuid())
            .fetch_optional(pool)
            .await?;
        return match state {
            None => Err(StoreError::NotFound),
            Some((state,)) => Err(StoreError::InvalidState {
                entity: "job",
                state,
            }),
        };
    }
    audit(
        pool,
        actor,
        "job.retry",
        &job.public_id().to_hyphenated(),
        reason,
    )
    .await?;
    Ok(())
}

/// Upsert the latest transient progress snapshot for a job.
///
/// # Errors
/// Returns [`StoreError::NotFound`] for an unknown job.
pub async fn update_progress(
    pool: &PgPool,
    job: JobId,
    stage: &str,
    percent: Option<u8>,
    bytes_processed: Option<u64>,
    actor: &str,
) -> Result<(), StoreError> {
    update_progress_inner(pool, job, stage, percent, bytes_processed, actor, None).await
}

/// Update a job's progress only while the presenting attempt still owns it.
///
/// The verification and the write share one transaction; a replacement attempt
/// increments the owner epoch, so a stale worker cannot advance visible progress.
///
/// # Errors
/// Returns [`StoreError::StaleAttempt`] when the epoch no longer matches.
pub async fn update_progress_fenced(
    pool: &PgPool,
    job: JobId,
    stage: &str,
    percent: Option<u8>,
    bytes_processed: Option<u64>,
    actor: &str,
    fence: super::jobs::AttemptFence,
) -> Result<(), StoreError> {
    update_progress_inner(
        pool,
        job,
        stage,
        percent,
        bytes_processed,
        actor,
        Some(fence),
    )
    .await
}

async fn update_progress_inner(
    pool: &PgPool,
    job: JobId,
    stage: &str,
    percent: Option<u8>,
    bytes_processed: Option<u64>,
    actor: &str,
    fence: Option<super::jobs::AttemptFence>,
) -> Result<(), StoreError> {
    if stage.trim().is_empty() || percent.is_some_and(|value| value > 100) {
        return Err(StoreError::InvalidInput(
            "progress stage/value is invalid".to_owned(),
        ));
    }
    let mut transaction = pool.begin().await?;
    if let Some(fence) = fence {
        let current: Option<(i64,)> = sqlx::query_as(
            "SELECT id FROM job WHERE id = $1 AND public_id = $2 AND owner_epoch = $3 \
             FOR UPDATE",
        )
        .bind(fence.job)
        .bind(job.public_id().as_uuid())
        .bind(fence.owner_epoch)
        .fetch_optional(&mut *transaction)
        .await?;
        if current.is_none() {
            return Err(StoreError::StaleAttempt);
        }
    }
    let updated = sqlx::query(
        "INSERT INTO job_progress (job_id, stage, percent, bytes_processed, updated_by) \
         SELECT id, $2, $3, $4, $5 FROM job WHERE public_id = $1 \
         ON CONFLICT (job_id) DO UPDATE SET stage = EXCLUDED.stage, \
           percent = EXCLUDED.percent, bytes_processed = EXCLUDED.bytes_processed, \
           updated_by = EXCLUDED.updated_by, updated_at = now()",
    )
    .bind(job.public_id().as_uuid())
    .bind(stage)
    .bind(percent.map(i16::from))
    .bind(bytes_processed.map(|value| i64::try_from(value).unwrap_or(i64::MAX)))
    .bind(actor)
    .execute(&mut *transaction)
    .await?;
    if updated.rows_affected() == 0 {
        return Err(StoreError::NotFound);
    }
    transaction.commit().await?;
    Ok(())
}

/// Read a job and its current progress snapshot.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn job_snapshot(pool: &PgPool, job: JobId) -> Result<Option<JobSnapshot>, StoreError> {
    let row: Option<RawSnapshot> = sqlx::query_as(
        "SELECT j.public_id, j.kind, j.state, j.cancel_requested_at IS NOT NULL, \
                    p.stage, p.percent, p.bytes_processed \
             FROM job j LEFT JOIN job_progress p ON p.job_id = j.id \
             WHERE j.public_id = $1",
    )
    .bind(job.public_id().as_uuid())
    .fetch_optional(pool)
    .await?;
    Ok(row.map(
        |(public_id, kind, state, cancel_requested, stage, percent, bytes_processed)| JobSnapshot {
            public_id: JobId::from_public(PublicId::from_uuid(public_id)),
            kind,
            state,
            cancel_requested,
            stage,
            percent,
            bytes_processed,
        },
    ))
}

/// Write one compact administrative audit row.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn record_audit(
    pool: &PgPool,
    actor: &str,
    action: &str,
    target: &str,
    detail: &str,
) -> Result<(), StoreError> {
    let mut transaction = pool.begin().await?;
    insert_audit_in_tx(&mut transaction, actor, action, target, detail).await?;
    transaction.commit().await?;
    Ok(())
}

/// Record an audit row only while the presenting attempt still owns the job.
///
/// The audit record is an externally visible worker effect. Verification and the
/// insert share a transaction, so a replaced attempt cannot append evidence after
/// a retry has become authoritative. The epoch (not the state) identifies the
/// claim, allowing the same attempt to record post-completion evidence after it
/// has itself marked the job succeeded; every replacement increments the epoch.
///
/// # Errors
/// Returns [`StoreError::StaleAttempt`] when the epoch no longer matches.
pub async fn record_audit_fenced(
    pool: &PgPool,
    actor: &str,
    action: &str,
    target: &str,
    detail: &str,
    fence: super::jobs::AttemptFence,
) -> Result<(), StoreError> {
    let mut transaction = pool.begin().await?;
    fence.verify_claim(&mut transaction).await?;
    insert_audit_in_tx(&mut transaction, actor, action, target, detail).await?;
    transaction.commit().await?;
    Ok(())
}

/// Insert an audit row inside an existing transaction.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn insert_audit_in_tx(
    transaction: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    actor: &str,
    action: &str,
    target: &str,
    detail: &str,
) -> Result<(), StoreError> {
    sqlx::query(
        "INSERT INTO operations_audit (actor, action, target, detail) VALUES ($1, $2, $3, $4)",
    )
    .bind(actor)
    .bind(action)
    .bind(target)
    .bind(detail)
    .execute(&mut **transaction)
    .await?;
    Ok(())
}

/// ADR-0056: durable audit row for one auto variant-resolution decision.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn record_variant_resolution(
    pool: &PgPool,
    target: &str,
    detail: &str,
) -> Result<(), StoreError> {
    audit(pool, "system", "ingest.variant_resolved", target, detail).await
}

/// ADR-0059: audit an automatic same-slot preferred-audio upgrade.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn record_audio_upgrade(
    pool: &PgPool,
    target: &str,
    detail: &str,
) -> Result<(), StoreError> {
    audit(pool, "system", "ingest.audio_upgraded", target, detail).await
}

pub(crate) async fn audit(
    pool: &PgPool,
    actor: &str,
    action: &str,
    target: &str,
    detail: &str,
) -> Result<(), StoreError> {
    sqlx::query(
        "INSERT INTO operations_audit (actor, action, target, detail) VALUES ($1, $2, $3, $4)",
    )
    .bind(actor)
    .bind(action)
    .bind(target)
    .bind(detail)
    .execute(pool)
    .await?;
    Ok(())
}

// ------------------------------------------------------------------------- //
// Administrative job inventory
// ------------------------------------------------------------------------- //

/// Filter and keyset cursor for the administrative job inventory.
#[derive(Debug, Clone, Copy)]
pub struct JobInventoryFilter<'a> {
    /// Maximum rows (1..=100).
    pub limit: i64,
    /// Last job public id from the previous page.
    pub cursor: Option<Uuid>,
    /// Exact job state.
    pub state: Option<&'a str>,
    /// Exact job kind.
    pub kind: Option<&'a str>,
    /// Inclusive creation lower bound.
    pub from_ms: Option<i64>,
    /// Exclusive creation upper bound.
    pub to_ms: Option<i64>,
    /// Schedule public id, including retired schedules.
    pub schedule: Option<Uuid>,
    /// Storage Volume public id.
    pub volume: Option<Uuid>,
    /// Restrict to queued/running jobs.
    pub active: Option<bool>,
}

/// One row in the administrative job inventory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JobInventoryItem {
    /// Public job id.
    pub public_id: JobId,
    /// Job kind.
    pub kind: String,
    /// Job state.
    pub state: String,
    /// Priority.
    pub priority: i16,
    /// Creation time.
    pub created_at_ms: i64,
    /// Scheduled execution time.
    pub run_after_ms: i64,
    /// Earliest attempt start.
    pub started_at_ms: Option<i64>,
    /// Latest attempt completion.
    pub completed_at_ms: Option<i64>,
    /// Last state/progress update.
    pub updated_at_ms: i64,
    /// Progress stage.
    pub stage: Option<String>,
    /// Progress percent.
    pub percent: Option<i16>,
    /// Bytes processed.
    pub bytes_processed: Option<i64>,
    /// Attempts consumed.
    pub attempts: i32,
    /// Attempt bound.
    pub max_attempts: i32,
    /// Associated schedule, including retired schedules.
    pub schedule: Option<PublicId<kind::Job>>,
    /// Associated Storage Volume.
    pub volume: Option<PublicId<kind::StorageVolume>>,
    /// Failure class.
    pub failure_class: Option<String>,
    /// Sanitized reason code.
    pub reason_code: Option<String>,
    /// Request correlation id.
    pub correlation_id: Option<String>,
}

/// A bounded page of job inventory rows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JobInventoryPage {
    /// Items in reverse creation order.
    pub items: Vec<JobInventoryItem>,
    /// Cursor for the next page.
    pub next_cursor: Option<JobId>,
}

/// List the administrative job inventory with deterministic reverse-creation
/// keyset pagination.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn list_jobs(
    pool: &PgPool,
    filter: JobInventoryFilter<'_>,
) -> Result<JobInventoryPage, StoreError> {
    let rows: Vec<(String,)> = sqlx::query_as(
        "SELECT json_build_object(                 'publicId', j.public_id::text, 'kind', j.kind, 'state', j.state,                 'priority', j.priority,                 'createdAtMs', (EXTRACT(EPOCH FROM j.created_at) * 1000)::bigint,                 'runAfterMs', (EXTRACT(EPOCH FROM j.run_after) * 1000)::bigint,                 'startedAtMs', (SELECT (EXTRACT(EPOCH FROM min(a.started_at)) * 1000)::bigint                    FROM job_attempt a WHERE a.job_id = j.id),                 'completedAtMs', (SELECT (EXTRACT(EPOCH FROM max(a.finished_at)) * 1000)::bigint                    FROM job_attempt a WHERE a.job_id = j.id),                 'updatedAtMs', (EXTRACT(EPOCH FROM j.updated_at) * 1000)::bigint,                 'stage', p.stage, 'percent', p.percent, 'bytesProcessed', p.bytes_processed,                 'attempts', j.attempts, 'maxAttempts', j.max_attempts,                 'scheduleId', (SELECT s.public_id::text FROM job_schedule_occurrence o                    JOIN job_schedule s ON s.id = o.schedule_id                   WHERE o.job_id = j.id ORDER BY s.id LIMIT 1),                 'volumeId', v.public_id::text, 'failureClass', j.failure_class,                 'reasonCode', j.reason_code, 'correlationId', j.correlation_id)::text            FROM job j            LEFT JOIN job_progress p ON p.job_id = j.id            LEFT JOIN storage_volume v ON v.id = j.storage_volume_id           WHERE ($1::uuid IS NULL OR j.id < (SELECT id FROM job WHERE public_id = $1))             AND ($2::text IS NULL OR j.state = $2)             AND ($3::text IS NULL OR j.kind = $3)             AND ($4::bigint IS NULL OR j.created_at >= to_timestamp($4::bigint / 1000.0))             AND ($5::bigint IS NULL OR j.created_at < to_timestamp($5::bigint / 1000.0))             AND ($6::uuid IS NULL OR EXISTS (                   SELECT 1 FROM job_schedule_occurrence o JOIN job_schedule s ON s.id = o.schedule_id                    WHERE o.job_id = j.id AND s.public_id = $6))             AND ($7::uuid IS NULL OR v.public_id = $7)             AND ($8::bool IS NOT TRUE OR j.state IN ('queued', 'running'))           ORDER BY j.id DESC LIMIT $9",
    )
    .bind(filter.cursor)
    .bind(filter.state)
    .bind(filter.kind)
    .bind(filter.from_ms)
    .bind(filter.to_ms)
    .bind(filter.schedule)
    .bind(filter.volume)
    .bind(filter.active)
    .bind(filter.limit)
    .fetch_all(pool)
    .await?;
    let mut items = Vec::with_capacity(rows.len());
    for (raw,) in rows {
        let row: serde_json::Value = serde_json::from_str(&raw).map_err(|error| {
            StoreError::InvalidInput(format!("invalid job inventory row: {error}"))
        })?;
        let text = |key: &str| row.get(key).and_then(serde_json::Value::as_str);
        let number = |key: &str| row.get(key).and_then(serde_json::Value::as_i64);
        let public_id = text("publicId")
            .and_then(|value| Uuid::parse_str(value).ok())
            .ok_or_else(|| StoreError::InvalidInput("job inventory missing id".to_owned()))?;
        let schedule = text("scheduleId")
            .and_then(|value| Uuid::parse_str(value).ok())
            .map(PublicId::<kind::Job>::from_uuid);
        let volume = text("volumeId")
            .and_then(|value| Uuid::parse_str(value).ok())
            .map(PublicId::<kind::StorageVolume>::from_uuid);
        items.push(JobInventoryItem {
            public_id: JobId::from_public(PublicId::from_uuid(public_id)),
            kind: text("kind").unwrap_or_default().to_owned(),
            state: text("state").unwrap_or_default().to_owned(),
            priority: i16::try_from(number("priority").unwrap_or(0)).unwrap_or(0),
            created_at_ms: number("createdAtMs").unwrap_or(0),
            run_after_ms: number("runAfterMs").unwrap_or(0),
            started_at_ms: number("startedAtMs"),
            completed_at_ms: number("completedAtMs"),
            updated_at_ms: number("updatedAtMs").unwrap_or(0),
            stage: text("stage").map(ToOwned::to_owned),
            percent: number("percent").and_then(|value| i16::try_from(value).ok()),
            bytes_processed: number("bytesProcessed"),
            attempts: i32::try_from(number("attempts").unwrap_or(0)).unwrap_or(0),
            max_attempts: i32::try_from(number("maxAttempts").unwrap_or(0)).unwrap_or(0),
            schedule,
            volume,
            failure_class: text("failureClass").map(ToOwned::to_owned),
            reason_code: text("reasonCode").map(ToOwned::to_owned),
            correlation_id: text("correlationId").map(ToOwned::to_owned),
        });
    }
    let next_cursor = (i64::try_from(items.len()).unwrap_or(i64::MAX) >= filter.limit)
        .then(|| items.last().map(|item| item.public_id))
        .flatten();
    Ok(JobInventoryPage { items, next_cursor })
}

/// Set the explicit Storage Volume association and request correlation id for a
/// job. Only used by the bounded administrative enqueue paths.
///
/// # Errors
/// Returns [`StoreError`] for an unknown job/volume or database failure.
pub async fn associate_job(
    pool: &PgPool,
    job: JobId,
    volume: PublicId<kind::StorageVolume>,
    correlation_id: &str,
) -> Result<(), StoreError> {
    let updated = sqlx::query(
        "UPDATE job SET storage_volume_id = v.id, correlation_id = $3, updated_at = now() \
           FROM storage_volume v \
          WHERE job.public_id = $1 AND v.public_id = $2",
    )
    .bind(job.public_id().as_uuid())
    .bind(volume.as_uuid())
    .bind(correlation_id)
    .execute(pool)
    .await?;
    if updated.rows_affected() == 0 {
        return Err(StoreError::NotFound);
    }
    Ok(())
}

// ------------------------------------------------------------------------- //
// Operational retention (DATA-13 / DATA-14)
// ------------------------------------------------------------------------- //
//
// Retention is deliberately split by semantic class:
//
// * **durable listener history** (`listening_event`, `historical_play_summary`,
//   `report_rollup`, `ingestion_attempt`, `ingestion_effect`) is never pruned by
//   this module; it is the evidence behind user statistics and reports;
// * **security history** (`auth_event`) is retained for two years so credential
//   and recovery investigations stay possible;
// * **administrative audit** (`operations_audit`) is retained for one year;
// * **transient operational bookkeeping** (terminal jobs/attempts/arguments and
//   their schedule occurrences, terminal notification deliveries, bounded
//   notification events, ingestion stage milestones) is pruned after its window.
//
// Every delete is bounded by [`RETENTION_BATCH_ROWS`] so one maintenance run
// cannot hold long locks or turn into an unbounded transaction. The defaults are
// explicit constants; an operator-tuned policy can be passed to
// [`prune_operational_history`].

/// Security-event retention: two years of credential/session history.
pub const AUTH_EVENT_RETENTION_DAYS: i32 = 730;
/// Administrative audit retention: one year.
pub const OPERATIONS_AUDIT_RETENTION_DAYS: i32 = 365;
/// Terminal job/attempt/argument retention: 30 days.
pub const TERMINAL_JOB_RETENTION_DAYS: i32 = 30;
/// Per-provider artwork attempt history retention: 90 days.
pub const ARTWORK_PROVIDER_ATTEMPT_RETENTION_DAYS: i32 = 90;
/// Terminal notification delivery retention: 30 days.
pub const NOTIFICATION_DELIVERY_RETENTION_DAYS: i32 = 30;
/// Bounded notification event evidence retention: 90 days.
pub const NOTIFICATION_EVENT_RETENTION_DAYS: i32 = 90;
/// Ingestion stage-milestone retention: one year (attempts/effects are durable).
pub const INGESTION_MILESTONE_RETENTION_DAYS: i32 = 365;
/// Expired authentication ceremony grace period, matching session/link cleanup.
pub const AUTH_CEREMONY_EXPIRY_GRACE_HOURS: i32 = 24;
/// Maximum rows removed per table in one cleanup run.
pub const RETENTION_BATCH_ROWS: i64 = 5_000;

/// Configurable operational retention windows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RetentionPolicy {
    /// Days a terminal job (and its attempts/arguments) is kept.
    pub terminal_job_days: i32,
    /// Days artwork provider-attempt history is kept.
    pub artwork_provider_attempt_days: i32,
    /// Days a terminal notification delivery is kept.
    pub notification_delivery_days: i32,
    /// Days notification event evidence is kept without a linked delivery.
    pub notification_event_days: i32,
    /// Days ingestion stage milestones are kept.
    pub ingestion_milestone_days: i32,
    /// Days authentication security events are kept.
    pub auth_event_days: i32,
    /// Days administrative audit events are kept.
    pub operations_audit_days: i32,
    /// Rows removed per table per run.
    pub batch_rows: i64,
}

impl Default for RetentionPolicy {
    fn default() -> Self {
        Self {
            terminal_job_days: TERMINAL_JOB_RETENTION_DAYS,
            artwork_provider_attempt_days: ARTWORK_PROVIDER_ATTEMPT_RETENTION_DAYS,
            notification_delivery_days: NOTIFICATION_DELIVERY_RETENTION_DAYS,
            notification_event_days: NOTIFICATION_EVENT_RETENTION_DAYS,
            ingestion_milestone_days: INGESTION_MILESTONE_RETENTION_DAYS,
            auth_event_days: AUTH_EVENT_RETENTION_DAYS,
            operations_audit_days: OPERATIONS_AUDIT_RETENTION_DAYS,
            batch_rows: RETENTION_BATCH_ROWS,
        }
    }
}

impl RetentionPolicy {
    fn validate(self) -> Result<Self, StoreError> {
        let windows = [
            self.terminal_job_days,
            self.artwork_provider_attempt_days,
            self.notification_delivery_days,
            self.notification_event_days,
            self.ingestion_milestone_days,
            self.auth_event_days,
            self.operations_audit_days,
        ];
        if windows.iter().any(|days| !(1..=3_650).contains(days)) {
            return Err(StoreError::InvalidInput(
                "retention windows must be between 1 and 3650 days".to_owned(),
            ));
        }
        if !(1..=100_000).contains(&self.batch_rows) {
            return Err(StoreError::InvalidInput(
                "retention batch size must be between 1 and 100000 rows".to_owned(),
            ));
        }
        Ok(self)
    }
}

/// Rows removed by one operational-retention run.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RetentionReport {
    /// Terminal jobs removed.
    pub jobs: u64,
    /// Attempts of removed jobs.
    pub job_attempts: u64,
    /// Schedule occurrences of removed jobs.
    pub schedule_occurrences: u64,
    /// Terminal notification deliveries removed.
    pub notification_deliveries: u64,
    /// Notification events removed.
    pub notification_events: u64,
    /// Per-provider artwork attempts removed.
    pub artwork_provider_attempts: u64,
    /// Ingestion stage milestones removed.
    pub ingestion_milestones: u64,
    /// Authentication security events removed.
    pub auth_events: u64,
    /// Administrative audit rows removed.
    pub operations_audit: u64,
}

impl RetentionReport {
    /// Total removed rows across every table.
    #[must_use]
    pub fn total(self) -> u64 {
        self.jobs
            .saturating_add(self.job_attempts)
            .saturating_add(self.schedule_occurrences)
            .saturating_add(self.artwork_provider_attempts)
            .saturating_add(self.notification_deliveries)
            .saturating_add(self.notification_events)
            .saturating_add(self.ingestion_milestones)
            .saturating_add(self.auth_events)
            .saturating_add(self.operations_audit)
    }
}

/// Rows removed by one authentication ceremony prune.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct AuthCeremonyReport {
    /// Expired account-bound passkey ceremonies.
    pub passkey_ceremonies: u64,
    /// Expired discoverable passkey sign-in ceremonies.
    pub passkey_sign_ins: u64,
}

impl AuthCeremonyReport {
    /// Total removed rows.
    #[must_use]
    pub fn total(self) -> u64 {
        self.passkey_ceremonies
            .saturating_add(self.passkey_sign_ins)
    }
}

/// Delete expired authentication ceremony state in bounded batches.
///
/// Passkey ceremonies are the only ceremony state not already covered by the
/// existing auth cleanup functions. The grace period matches the session/link
/// cleanup policy: a row is pruned only after `expires_at` is at least
/// [`AUTH_CEREMONY_EXPIRY_GRACE_HOURS`] in the past. A ceremony being completed
/// concurrently has `expires_at > now`, so it is never a deletion candidate and
/// cannot produce a usable replay.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn prune_expired_auth_ceremonies(
    pool: &PgPool,
    now: Timestamp,
) -> Result<AuthCeremonyReport, StoreError> {
    let at = i64::try_from(now.as_millis()).unwrap_or(i64::MAX);
    let passkey_ceremonies = sqlx::query(
        "WITH doomed AS ( \
             SELECT id FROM auth_passkey_ceremony \
             WHERE expires_at < to_timestamp($1::bigint / 1000.0) \
                                 - make_interval(hours => $2) \
             ORDER BY expires_at, id LIMIT $3 \
         ) \
         DELETE FROM auth_passkey_ceremony c USING doomed d WHERE c.id = d.id",
    )
    .bind(at)
    .bind(AUTH_CEREMONY_EXPIRY_GRACE_HOURS)
    .bind(RETENTION_BATCH_ROWS)
    .execute(pool)
    .await?
    .rows_affected();
    let passkey_sign_ins = sqlx::query(
        "WITH doomed AS ( \
             SELECT id FROM auth_passkey_sign_in \
             WHERE expires_at < to_timestamp($1::bigint / 1000.0) \
                                 - make_interval(hours => $2) \
             ORDER BY expires_at, id LIMIT $3 \
         ) \
         DELETE FROM auth_passkey_sign_in c USING doomed d WHERE c.id = d.id",
    )
    .bind(at)
    .bind(AUTH_CEREMONY_EXPIRY_GRACE_HOURS)
    .bind(RETENTION_BATCH_ROWS)
    .execute(pool)
    .await?
    .rows_affected();
    Ok(AuthCeremonyReport {
        passkey_ceremonies,
        passkey_sign_ins,
    })
}

/// Apply the default operational-retention policy.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn prune_operational_history(
    pool: &PgPool,
    now: Timestamp,
) -> Result<RetentionReport, StoreError> {
    prune_operational_history_with(pool, now, RetentionPolicy::default()).await
}

/// Apply one explicit operational-retention policy.
///
/// Running jobs, queued jobs and any terminal row inside its window are never
/// touched. Ingest attempts/effects and listener history are outside this
/// policy by design.
///
/// # Errors
/// Returns [`StoreError::InvalidInput`] for an out-of-range policy and
/// [`StoreError`] for database failure.
#[allow(clippy::too_many_lines)] // explicit per-table retention sequence
pub async fn prune_operational_history_with(
    pool: &PgPool,
    now: Timestamp,
    policy: RetentionPolicy,
) -> Result<RetentionReport, StoreError> {
    let policy = policy.validate()?;
    let at = i64::try_from(now.as_millis()).unwrap_or(i64::MAX);
    let mut report = RetentionReport::default();

    let mut tx = pool.begin().await?;
    // One bounded, consistent set of terminal jobs for this run; SKIP LOCKED
    // makes a second concurrent cleanup harmless.
    sqlx::query("DROP TABLE IF EXISTS melodee_retention_job")
        .execute(&mut *tx)
        .await?;
    sqlx::query(
        "CREATE TEMP TABLE melodee_retention_job ON COMMIT DROP AS \
         SELECT id FROM job \
         WHERE state IN ('succeeded', 'failed', 'cancelled') \
           AND updated_at < to_timestamp($1::bigint / 1000.0) - make_interval(days => $2) \
         ORDER BY updated_at, id LIMIT $3 FOR UPDATE SKIP LOCKED",
    )
    .bind(at)
    .bind(policy.terminal_job_days)
    .bind(policy.batch_rows)
    .execute(&mut *tx)
    .await?;
    report.job_attempts = sqlx::query(
        "DELETE FROM job_attempt a USING melodee_retention_job d WHERE a.job_id = d.id",
    )
    .execute(&mut *tx)
    .await?
    .rows_affected();
    report.schedule_occurrences = sqlx::query(
        "DELETE FROM job_schedule_occurrence o USING melodee_retention_job d \
         WHERE o.job_id = d.id",
    )
    .execute(&mut *tx)
    .await?
    .rows_affected();
    report.jobs = sqlx::query("DELETE FROM job j USING melodee_retention_job d WHERE j.id = d.id")
        .execute(&mut *tx)
        .await?
        .rows_affected();
    tx.commit().await?;

    report.artwork_provider_attempts = sqlx::query(
        "WITH doomed AS ( \
             SELECT id FROM artwork_provider_attempt \
             WHERE created_at < to_timestamp($1::bigint / 1000.0) \
                               - make_interval(days => $2) \
             ORDER BY created_at, id LIMIT $3 \
         ) \
         DELETE FROM artwork_provider_attempt a USING doomed x WHERE a.id = x.id",
    )
    .bind(at)
    .bind(policy.artwork_provider_attempt_days)
    .bind(policy.batch_rows)
    .execute(pool)
    .await?
    .rows_affected();

    report.notification_deliveries = sqlx::query(
        "WITH doomed AS ( \
             SELECT id FROM notification_delivery \
             WHERE state IN ('sent', 'failed', 'suppressed') \
               AND created_at < to_timestamp($1::bigint / 1000.0) \
                               - make_interval(days => $2) \
             ORDER BY created_at, id LIMIT $3 \
         ) \
         DELETE FROM notification_delivery d USING doomed x WHERE d.id = x.id",
    )
    .bind(at)
    .bind(policy.notification_delivery_days)
    .bind(policy.batch_rows)
    .execute(pool)
    .await?
    .rows_affected();
    report.notification_events = sqlx::query(
        "WITH doomed AS ( \
             SELECT e.id FROM notification_event e \
             WHERE e.created_at < to_timestamp($1::bigint / 1000.0) \
                                 - make_interval(days => $2) \
               AND NOT EXISTS (SELECT 1 FROM notification_delivery d WHERE d.event_id = e.id) \
             ORDER BY e.created_at, e.id LIMIT $3 \
         ) \
         DELETE FROM notification_event e USING doomed x WHERE e.id = x.id",
    )
    .bind(at)
    .bind(policy.notification_event_days)
    .bind(policy.batch_rows)
    .execute(pool)
    .await?
    .rows_affected();
    report.ingestion_milestones = sqlx::query(
        "WITH doomed AS ( \
             SELECT id FROM ingestion_milestone \
             WHERE occurred_at < to_timestamp($1::bigint / 1000.0) \
                                 - make_interval(days => $2) \
             ORDER BY occurred_at, id LIMIT $3 \
         ) \
         DELETE FROM ingestion_milestone m USING doomed x WHERE m.id = x.id",
    )
    .bind(at)
    .bind(policy.ingestion_milestone_days)
    .bind(policy.batch_rows)
    .execute(pool)
    .await?
    .rows_affected();
    report.auth_events = sqlx::query(
        "WITH doomed AS ( \
             SELECT id FROM auth_event \
             WHERE created_at < to_timestamp($1::bigint / 1000.0) \
                               - make_interval(days => $2) \
             ORDER BY created_at, id LIMIT $3 \
         ) \
         DELETE FROM auth_event e USING doomed x WHERE e.id = x.id",
    )
    .bind(at)
    .bind(policy.auth_event_days)
    .bind(policy.batch_rows)
    .execute(pool)
    .await?
    .rows_affected();
    report.operations_audit = sqlx::query(
        "WITH doomed AS ( \
             SELECT id FROM operations_audit \
             WHERE created_at < to_timestamp($1::bigint / 1000.0) \
                               - make_interval(days => $2) \
             ORDER BY created_at, id LIMIT $3 \
         ) \
         DELETE FROM operations_audit a USING doomed x WHERE a.id = x.id",
    )
    .bind(at)
    .bind(policy.operations_audit_days)
    .bind(policy.batch_rows)
    .execute(pool)
    .await?
    .rows_affected();
    Ok(report)
}

/// Read a durable runtime operational setting override from `runtime_setting`.
///
/// # Errors
/// Returns [`StoreError`] on database failure.
pub async fn get_runtime_setting(pool: &PgPool, key: &str) -> Result<Option<String>, StoreError> {
    let row: Option<(String,)> = sqlx::query_as("SELECT value FROM runtime_setting WHERE key = $1")
        .bind(key)
        .fetch_optional(pool)
        .await?;
    Ok(row.map(|(value,)| value))
}

/// Upsert a durable runtime operational setting override into `runtime_setting`.
///
/// # Errors
/// Returns [`StoreError`] on database failure.
pub async fn set_runtime_setting(
    pool: &PgPool,
    key: &str,
    value: &str,
    actor: Option<&str>,
) -> Result<(), StoreError> {
    sqlx::query(
        "INSERT INTO runtime_setting (key, value, updated_at, updated_by) \
         VALUES ($1, $2, now(), $3) \
         ON CONFLICT (key) DO UPDATE \
         SET value = EXCLUDED.value, updated_at = now(), updated_by = EXCLUDED.updated_by",
    )
    .bind(key)
    .bind(value)
    .bind(actor)
    .execute(pool)
    .await?;
    Ok(())
}
