//! Durable job admission, claiming and fencing (S0-07).
//!
//! `claim_next` is the only path from queued to running. It reads the current
//! limit revision, selects one due job with `FOR UPDATE SKIP LOCKED`, verifies the
//! per-type and per-resource ceilings against actually running rows, and only then
//! increments the owner epoch and records an attempt — all in one transaction.
//! Completion updates are conditional on `owner_epoch`, so a worker whose lease was
//! reissued cannot overwrite a newer result.

use melodee_domain::jobs::{FailureClass, JobId, JobKind, ResourceClass};
use melodee_domain::public_id::PublicId;
use melodee_domain::reporting::Timestamp;
use sqlx::PgPool;
use sqlx::types::Uuid;
use std::collections::BTreeMap;

use super::StoreError;
use super::reporting::RecordOutcome;

/// Advisory-lock key that serializes admission across every process.
///
/// The counts behind the global, per-kind and per-resource ceilings are ordinary
/// `SELECT count(*)` reads. Under PostgreSQL `READ COMMITTED`, two transactions
/// that lock different candidate rows can each see the pre-claim count and both
/// admit, exceeding a ceiling even though `SKIP LOCKED` prevented a double claim.
/// Holding one transaction-scoped advisory lock for the read/check/update step
/// makes the count and the state transition one serialized admission decision.
/// The lock is released automatically on commit or rollback, including when a
/// worker crashes.
const ADMISSION_LOCK_KEY: i64 = 0x4D45_4C4F_4445_4A4F;

/// Limits in force, read from the latest revision.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JobLimits {
    /// Revision identifier.
    pub revision: i64,
    /// Global running ceiling.
    pub global: i32,
    /// Paused flag.
    pub paused: bool,
    /// Per-type ceilings.
    pub per_kind: BTreeMap<String, i32>,
    /// Per-resource ceilings.
    pub resources: BTreeMap<String, i32>,
}

/// A job claimed by one worker.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClaimedJob {
    /// Internal id used for completion.
    pub id: i64,
    /// Stable public id.
    pub public_id: JobId,
    /// Job kind.
    pub kind: JobKind,
    /// Epoch the worker must present on completion.
    pub owner_epoch: i64,
    /// Attempt number.
    pub attempt_number: i32,
    /// Public identifier of the attempt row.
    pub attempt_public_id: Uuid,
    /// Lease deadline (epoch ms).
    pub lease_expires_at_ms: i64,
}

fn millis(at: Timestamp) -> Result<i64, StoreError> {
    i64::try_from(at.as_millis())
        .map_err(|_| StoreError::InvalidInput("timestamp exceeds storage range".to_owned()))
}

/// Read the current limits revision.
///
/// # Errors
/// Returns [`StoreError::NotFound`] when no limit revision exists.
pub async fn current_limits(pool: &PgPool) -> Result<JobLimits, StoreError> {
    let row: Option<(i64, i32, bool)> = sqlx::query_as(
        "SELECT revision, global_limit, paused FROM job_limit_revision \
         ORDER BY revision DESC LIMIT 1",
    )
    .fetch_optional(pool)
    .await?;
    let (revision, global, paused) = row.ok_or(StoreError::NotFound)?;
    let per_kind: BTreeMap<String, i32> =
        sqlx::query_as("SELECT kind, max_running FROM job_type_limit WHERE revision = $1")
            .bind(revision)
            .fetch_all(pool)
            .await?
            .into_iter()
            .collect();
    let resources: BTreeMap<String, i32> =
        sqlx::query_as("SELECT resource, max_in_use FROM job_resource_limit WHERE revision = $1")
            .bind(revision)
            .fetch_all(pool)
            .await?
            .into_iter()
            .collect();
    Ok(JobLimits {
        revision,
        global,
        paused,
        per_kind,
        resources,
    })
}

/// Enqueue a job idempotently by public id.
///
/// # Errors
/// Returns [`StoreError`] for database failure or rejected values.
pub async fn enqueue(
    pool: &PgPool,
    public_id: JobId,
    kind: JobKind,
    priority: i16,
    resources: &[ResourceClass],
    run_after: Timestamp,
) -> Result<RecordOutcome<i64>, StoreError> {
    let mut transaction = pool.begin().await?;
    let inserted: Option<(i64,)> = sqlx::query_as(
        "INSERT INTO job (public_id, kind, priority, run_after) \
         VALUES ($1, $2, $3, to_timestamp($4::bigint / 1000.0)) \
         ON CONFLICT (public_id) DO NOTHING RETURNING id",
    )
    .bind(public_id.public_id().as_uuid())
    .bind(kind.as_str())
    .bind(priority)
    .bind(millis(run_after)?)
    .fetch_optional(&mut *transaction)
    .await?;
    let Some((id,)) = inserted else {
        let (id,): (i64,) = sqlx::query_as("SELECT id FROM job WHERE public_id = $1")
            .bind(public_id.public_id().as_uuid())
            .fetch_one(&mut *transaction)
            .await?;
        transaction.commit().await?;
        return Ok(RecordOutcome::AlreadyRecorded(id));
    };
    for resource in resources {
        sqlx::query(
            "INSERT INTO job_resource_requirement (job_id, resource) VALUES ($1, $2) \
             ON CONFLICT DO NOTHING",
        )
        .bind(id)
        .bind(resource.as_str())
        .execute(&mut *transaction)
        .await?;
    }
    transaction.commit().await?;
    Ok(RecordOutcome::Recorded(id))
}

/// Claim one due job within the current limits.
///
/// Returns `Ok(None)` when paused, over a ceiling, or with nothing due.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn claim_next(
    pool: &PgPool,
    owner: &str,
    now: Timestamp,
    lease_ms: u64,
) -> Result<Option<ClaimedJob>, StoreError> {
    claim_next_matching(pool, owner, now, lease_ms, None).await
}

/// Claim the next due job of one kind. Used by specialized workers so a handler
/// never claims a job it cannot execute.
///
/// # Errors
/// Same as [`claim_next`].
pub async fn claim_next_kind(
    pool: &PgPool,
    owner: &str,
    now: Timestamp,
    lease_ms: u64,
    kind: JobKind,
) -> Result<Option<ClaimedJob>, StoreError> {
    claim_next_matching(pool, owner, now, lease_ms, Some(kind.as_str())).await
}

async fn claim_next_matching(
    pool: &PgPool,
    owner: &str,
    now: Timestamp,
    lease_ms: u64,
    kind_filter: Option<&str>,
) -> Result<Option<ClaimedJob>, StoreError> {
    let mut transaction = pool.begin().await?;
    // Serialize the whole limit decision. The lock is intentionally acquired
    // before reading the limits so a concurrently committed revision cannot make
    // the ceiling check use a stale snapshot mid-decision.
    sqlx::query("SELECT pg_advisory_xact_lock($1)")
        .bind(ADMISSION_LOCK_KEY)
        .execute(&mut *transaction)
        .await?;
    let limits = current_limits_tx(&mut transaction).await?;
    if limits.paused {
        transaction.rollback().await?;
        return Ok(None);
    }
    let running: i64 = sqlx::query_scalar("SELECT count(*) FROM job WHERE state = 'running'")
        .fetch_one(&mut *transaction)
        .await?;
    if running >= i64::from(limits.global) {
        transaction.rollback().await?;
        return Ok(None);
    }

    let candidate: Option<(i64, Uuid, String)> = sqlx::query_as(
        "SELECT j.id, j.public_id, j.kind FROM job j \
         LEFT JOIN job_type_control c ON c.kind = j.kind \
         WHERE j.state = 'queued' AND j.run_after <= to_timestamp($1::bigint / 1000.0) \
           AND ($2::text IS NULL OR j.kind = $2) \
           AND COALESCE(c.enabled, TRUE) AND NOT COALESCE(c.paused, FALSE) \
           AND (SELECT count(*) FROM job r \
                WHERE r.state = 'running' AND r.kind = j.kind) \
               < COALESCE(c.max_running, 2147483647) \
         ORDER BY (j.priority + COALESCE(c.priority_delta, 0)) DESC, j.run_after, j.id \
         FOR UPDATE OF j SKIP LOCKED LIMIT 1",
    )
    .bind(millis(now)?)
    .bind(kind_filter)
    .fetch_optional(&mut *transaction)
    .await?;
    let Some((id, public_id, kind_text)) = candidate else {
        transaction.rollback().await?;
        return Ok(None);
    };
    let kind = JobKind::ALL
        .into_iter()
        .find(|candidate| candidate.as_str() == kind_text)
        .ok_or_else(|| StoreError::InvalidInput(format!("unknown job kind {kind_text}")))?;

    if let Some(limit) = limits.per_kind.get(kind.as_str()) {
        let same_kind: i64 =
            sqlx::query_scalar("SELECT count(*) FROM job WHERE state = 'running' AND kind = $1")
                .bind(kind.as_str())
                .fetch_one(&mut *transaction)
                .await?;
        if same_kind >= i64::from(*limit) {
            transaction.rollback().await?;
            return Ok(None);
        }
    }

    if !resources_available(&mut transaction, id, &limits).await? {
        transaction.rollback().await?;
        return Ok(None);
    }

    let (owner_epoch, attempts): (i64, i32) = sqlx::query_as(
        "UPDATE job SET state = 'running', owner_epoch = owner_epoch + 1, \
           attempts = attempts + 1, lease_owner = $1, \
           lease_expires_at = to_timestamp(($2::bigint + $3::bigint) / 1000.0), \
           updated_at = now() \
         WHERE id = $4 AND state = 'queued' RETURNING owner_epoch, attempts",
    )
    .bind(owner)
    .bind(millis(now)?)
    .bind(i64::try_from(lease_ms).unwrap_or(i64::MAX))
    .bind(id)
    .fetch_one(&mut *transaction)
    .await?;

    let attempt_public = PublicId::<melodee_domain::kind::Job>::generate();
    sqlx::query(
        "INSERT INTO job_attempt (public_id, job_id, attempt_number, started_at) \
         VALUES ($1, $2, $3, to_timestamp($4::bigint / 1000.0))",
    )
    .bind(attempt_public.as_uuid())
    .bind(id)
    .bind(attempts)
    .bind(millis(now)?)
    .execute(&mut *transaction)
    .await?;

    let lease_expires_at_ms =
        millis(now)?.saturating_add(i64::try_from(lease_ms).unwrap_or(i64::MAX));
    transaction.commit().await?;
    Ok(Some(ClaimedJob {
        id,
        public_id: JobId::from_public(PublicId::from_uuid(public_id)),
        kind,
        owner_epoch,
        attempt_number: attempts,
        attempt_public_id: attempt_public.as_uuid(),
        lease_expires_at_ms,
    }))
}

async fn current_limits_tx(
    transaction: &mut sqlx::Transaction<'_, sqlx::Postgres>,
) -> Result<JobLimits, StoreError> {
    let row: Option<(i64, i32, bool)> = sqlx::query_as(
        "SELECT revision, global_limit, paused FROM job_limit_revision \
         ORDER BY revision DESC LIMIT 1",
    )
    .fetch_optional(&mut **transaction)
    .await?;
    let (revision, global, paused) = row.ok_or(StoreError::NotFound)?;
    let per_kind: BTreeMap<String, i32> =
        sqlx::query_as("SELECT kind, max_running FROM job_type_limit WHERE revision = $1")
            .bind(revision)
            .fetch_all(&mut **transaction)
            .await?
            .into_iter()
            .collect();
    let resources: BTreeMap<String, i32> =
        sqlx::query_as("SELECT resource, max_in_use FROM job_resource_limit WHERE revision = $1")
            .bind(revision)
            .fetch_all(&mut **transaction)
            .await?
            .into_iter()
            .collect();
    Ok(JobLimits {
        revision,
        global,
        paused,
        per_kind,
        resources,
    })
}

/// Complete a running job, fenced by owner epoch.
///
/// Returns `false` when the epoch no longer matches or the job is not running.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn complete(
    pool: &PgPool,
    job: i64,
    owner_epoch: i64,
    outcome: &str,
    failure: Option<FailureClass>,
    reason: Option<&str>,
) -> Result<bool, StoreError> {
    let mut transaction = pool.begin().await?;
    let updated = sqlx::query(
        "UPDATE job SET state = $1, lease_owner = NULL, lease_expires_at = NULL, \
           failure_class = $2, reason_code = $3, updated_at = now() \
         WHERE id = $4 AND owner_epoch = $5 AND state = 'running'",
    )
    .bind(outcome)
    .bind(failure.map(|class| match class {
        FailureClass::Transient => "transient",
        FailureClass::Permanent => "permanent",
    }))
    .bind(reason)
    .bind(job)
    .bind(owner_epoch)
    .execute(&mut *transaction)
    .await?;
    if updated.rows_affected() == 1 {
        sqlx::query(
            "UPDATE job_attempt SET finished_at = now(), outcome = $1, reason_code = $2 \
             WHERE job_id = $3 AND finished_at IS NULL",
        )
        .bind(outcome)
        .bind(reason)
        .bind(job)
        .execute(&mut *transaction)
        .await?;
    }
    transaction.commit().await?;
    Ok(updated.rows_affected() == 1)
}

/// Expire overdue leases: retry while attempts remain, else fail.
///
/// The owner epoch is incremented so a late result from the expired worker is
/// refused.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn expire_leases(pool: &PgPool, now: Timestamp) -> Result<u64, StoreError> {
    // The stable reason code is what the operator sees for the failed or
    // retrying attempt; a NULL reason made lease expiry indistinguishable from a
    // handler that never reported anything.
    let updated = sqlx::query(
        "UPDATE job SET state = CASE WHEN attempts < max_attempts THEN 'queued' ELSE 'failed' END, \
           failure_class = 'transient', reason_code = 'job.lease_expired', \
           lease_owner = NULL, lease_expires_at = NULL, \
           owner_epoch = owner_epoch + 1, run_after = now(), updated_at = now() \
         WHERE state = 'running' AND lease_expires_at < to_timestamp($1::bigint / 1000.0)",
    )
    .bind(millis(now)?)
    .execute(pool)
    .await?;
    Ok(updated.rows_affected())
}

/// Whether a job attempt still owns its lease.
///
/// Callers use this immediately before a protected side effect to fence out a
/// stale execution whose lease expired and was retried.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn owns_attempt(pool: &PgPool, job: i64, owner_epoch: i64) -> Result<bool, StoreError> {
    let row: Option<(i32,)> = sqlx::query_as(
        "SELECT 1 FROM job WHERE id = $1 AND owner_epoch = $2 AND state = 'running'",
    )
    .bind(job)
    .bind(owner_epoch)
    .fetch_optional(pool)
    .await?;
    Ok(row.is_some())
}

/// Read a job's public identifier.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn job_public_id(pool: &PgPool, job: i64) -> Result<Option<JobId>, StoreError> {
    let row: Option<(Uuid,)> = sqlx::query_as("SELECT public_id FROM job WHERE id = $1")
        .bind(job)
        .fetch_optional(pool)
        .await?;
    Ok(row.map(|(public_id,)| JobId::from_public(PublicId::from_uuid(public_id))))
}

/// What recording a failed attempt did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FailureOutcome {
    /// A transient failure was requeued; attempts remain.
    RetryScheduled,
    /// The attempt budget is exhausted or the failure is permanent.
    PermanentlyFailed,
    /// The presented epoch/state no longer matched; nothing was recorded.
    Fenced,
}

/// Record a failed attempt, retrying while attempts remain.
///
/// The epoch is incremented so a late result from this attempt is fenced out;
/// the attempt row is finished with its outcome. The returned [`FailureOutcome`]
/// distinguishes a scheduled retry from a terminal failure so callers can emit
/// exactly one terminal notification and none for a retry.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn fail_attempt(
    pool: &PgPool,
    job: i64,
    owner_epoch: i64,
    failure: FailureClass,
    reason: &str,
    now: Timestamp,
) -> Result<FailureOutcome, StoreError> {
    let mut transaction = pool.begin().await?;
    let retry = matches!(failure, FailureClass::Transient);
    let updated: Option<(String,)> = sqlx::query_as(
        "UPDATE job SET state = CASE WHEN $1 AND attempts < max_attempts THEN 'queued' ELSE 'failed' END, \
           failure_class = $2, reason_code = $3, lease_owner = NULL, lease_expires_at = NULL, \
           owner_epoch = owner_epoch + 1, run_after = to_timestamp($4::bigint / 1000.0), updated_at = now() \
         WHERE id = $5 AND owner_epoch = $6 AND state = 'running' RETURNING state",
    )
    .bind(retry)
    .bind(match failure {
        FailureClass::Transient => "transient",
        FailureClass::Permanent => "permanent",
    })
    .bind(reason)
    .bind(millis(now)?)
    .bind(job)
    .bind(owner_epoch)
    .fetch_optional(&mut *transaction)
    .await?;
    let Some((state,)) = updated else {
        transaction.rollback().await?;
        return Ok(FailureOutcome::Fenced);
    };
    sqlx::query(
        "UPDATE job_attempt SET finished_at = now(), outcome = 'failed', reason_code = $1 \
         WHERE job_id = $2 AND finished_at IS NULL",
    )
    .bind(reason)
    .bind(job)
    .execute(&mut *transaction)
    .await?;
    transaction.commit().await?;
    Ok(if state == "queued" {
        FailureOutcome::RetryScheduled
    } else {
        FailureOutcome::PermanentlyFailed
    })
}

async fn resources_available(
    transaction: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    job: i64,
    limits: &JobLimits,
) -> Result<bool, StoreError> {
    let required: Vec<(String,)> =
        sqlx::query_as("SELECT resource FROM job_resource_requirement WHERE job_id = $1")
            .bind(job)
            .fetch_all(&mut **transaction)
            .await?;
    for (resource,) in &required {
        let Some(limit) = limits.resources.get(resource) else {
            continue;
        };
        let in_use: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM job j \
             JOIN job_resource_requirement r ON r.job_id = j.id \
             WHERE j.state = 'running' AND r.resource = $1",
        )
        .bind(resource)
        .fetch_one(&mut **transaction)
        .await?;
        if in_use >= i64::from(*limit) {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Durable attempt ownership used to fence externally visible worker effects.
///
/// The pair is carried from the claim into every mutation boundary. A transaction
/// that will commit a protected effect locks and verifies the same job row before
/// it commits; a retry or lease expiry increments `owner_epoch`, so the stale
/// transaction can never observe its own row and is rolled back. Locking the row
/// in the mutating transaction (rather than checking just before an unfenced
/// write) closes the check/write race: a concurrent replacement either wins first
/// and makes the fence fail, or waits for the bounded mutation to commit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AttemptFence {
    /// Internal job row identifier.
    pub job: i64,
    /// Claim epoch observed by the executing worker.
    pub owner_epoch: i64,
}

impl AttemptFence {
    /// Build a fence from a claim.
    #[must_use]
    pub fn new(job: i64, owner_epoch: i64) -> Self {
        Self { job, owner_epoch }
    }

    /// Whether this execution still owns the job lease.
    ///
    /// # Errors
    /// Returns [`StoreError`] for database failure.
    pub async fn is_current(&self, pool: &PgPool) -> Result<bool, StoreError> {
        owns_attempt(pool, self.job, self.owner_epoch).await
    }

    /// Lock and verify this attempt inside a caller transaction.
    ///
    /// The caller must acquire any potentially blocking domain resource locks
    /// first, then call this method immediately before the protected mutations and
    /// commit. That ordering keeps the job row from being held across a wait while
    /// still making the epoch check atomic with the commit.
    ///
    /// # Errors
    /// Returns [`StoreError::StaleAttempt`] when the row no longer matches.
    pub async fn verify_running(
        &self,
        transaction: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    ) -> Result<(), StoreError> {
        verify_attempt_in_tx(transaction, self.job, self.owner_epoch).await
    }

    /// Lock and verify the claim identity regardless of the recorded job state.
    ///
    /// Used only for post-completion evidence (audit/progress) that is written by
    /// the same attempt after it has recorded authoritative success. A replacement
    /// attempt always increments `owner_epoch`, so the epoch alone still fences a
    /// stale writer; the state is intentionally not part of this check.
    ///
    /// # Errors
    /// Returns [`StoreError::StaleAttempt`] when the epoch no longer matches.
    pub async fn verify_claim(
        &self,
        transaction: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    ) -> Result<(), StoreError> {
        let current: Option<(i32,)> =
            sqlx::query_as("SELECT 1 FROM job WHERE id = $1 AND owner_epoch = $2 FOR UPDATE")
                .bind(self.job)
                .bind(self.owner_epoch)
                .fetch_optional(&mut **transaction)
                .await?;
        if current.is_none() {
            return Err(StoreError::StaleAttempt);
        }
        Ok(())
    }
}

/// Lock and verify a running attempt inside a caller transaction.
///
/// # Errors
/// Returns [`StoreError::StaleAttempt`] when the job no longer has this epoch or
/// is no longer running.
pub async fn verify_attempt_in_tx(
    transaction: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    job: i64,
    owner_epoch: i64,
) -> Result<(), StoreError> {
    let current: Option<(i32,)> = sqlx::query_as(
        "SELECT 1 FROM job WHERE id = $1 AND owner_epoch = $2 AND state = 'running' FOR UPDATE",
    )
    .bind(job)
    .bind(owner_epoch)
    .fetch_optional(&mut **transaction)
    .await?;
    if current.is_none() {
        return Err(StoreError::StaleAttempt);
    }
    Ok(())
}

/// Whether this exact claim has already recorded an authoritative terminal state.
///
/// A handler may record its own terminal state before it returns (for example
/// `complete_success` completes the job under the same claim). This read
/// distinguishes that case from a retry that owns the job: a replacement always
/// increments `owner_epoch`, while the same attempt keeps its epoch. A queued row
/// with the same epoch is not accepted here, so a retry that reuses the epoch can
/// never be mistaken for this attempt's completion.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn claim_is_terminal(
    pool: &PgPool,
    job: i64,
    owner_epoch: i64,
) -> Result<bool, StoreError> {
    let row: Option<(i32,)> = sqlx::query_as(
        "SELECT 1 FROM job WHERE id = $1 AND owner_epoch = $2 \
         AND state IN ('succeeded', 'cancelled', 'failed')",
    )
    .bind(job)
    .bind(owner_epoch)
    .fetch_optional(pool)
    .await?;
    Ok(row.is_some())
}

/// Extend a running job's lease while its owner is still working.
///
/// Returns `false` when the owner epoch is stale or the job is no longer running.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn extend_lease(
    pool: &PgPool,
    job: i64,
    owner_epoch: i64,
    lease_ms: u64,
    now: Timestamp,
) -> Result<bool, StoreError> {
    let updated = sqlx::query(
        "UPDATE job SET lease_expires_at = to_timestamp(($3::bigint + $4::bigint) / 1000.0), \
                updated_at = now() \
         WHERE id = $1 AND owner_epoch = $2 AND state = 'running'",
    )
    .bind(job)
    .bind(owner_epoch)
    .bind(millis(now)?)
    .bind(i64::try_from(lease_ms).unwrap_or(i64::MAX))
    .execute(pool)
    .await?;
    Ok(updated.rows_affected() == 1)
}

/// Whether cancellation was requested for a running job.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn cancellation_requested(pool: &PgPool, job: i64) -> Result<bool, StoreError> {
    let row: Option<(bool,)> =
        sqlx::query_as("SELECT cancel_requested_at IS NOT NULL FROM job WHERE id = $1")
            .bind(job)
            .fetch_optional(pool)
            .await?;
    Ok(row.is_some_and(|(requested,)| requested))
}

/// Enqueue a job with a bounded scalar argument payload.
///
/// # Errors
/// Returns [`StoreError`] for oversized/invalid payload or database failure.
pub async fn enqueue_with_argument(
    pool: &PgPool,
    public_id: JobId,
    kind: JobKind,
    priority: i16,
    resources: &[ResourceClass],
    run_after: Timestamp,
    payload: &str,
) -> Result<RecordOutcome<i64>, StoreError> {
    if payload.is_empty() || payload.len() > 8_192 {
        return Err(StoreError::InvalidInput(
            "job argument must be 1..8192 bytes".to_owned(),
        ));
    }
    let mut transaction = pool.begin().await?;
    let inserted: Option<(i64,)> = sqlx::query_as(
        "INSERT INTO job (public_id, kind, priority, run_after) \
         VALUES ($1, $2, $3, to_timestamp($4::bigint / 1000.0)) \
         ON CONFLICT (public_id) DO NOTHING RETURNING id",
    )
    .bind(public_id.public_id().as_uuid())
    .bind(kind.as_str())
    .bind(priority)
    .bind(millis(run_after)?)
    .fetch_optional(&mut *transaction)
    .await?;
    let Some((id,)) = inserted else {
        let (id,): (i64,) = sqlx::query_as("SELECT id FROM job WHERE public_id = $1")
            .bind(public_id.public_id().as_uuid())
            .fetch_one(&mut *transaction)
            .await?;
        transaction.commit().await?;
        return Ok(RecordOutcome::AlreadyRecorded(id));
    };
    for resource in resources {
        sqlx::query("INSERT INTO job_resource_requirement (job_id, resource) VALUES ($1, $2)")
            .bind(id)
            .bind(resource.as_str())
            .execute(&mut *transaction)
            .await?;
    }
    sqlx::query("INSERT INTO job_argument (job_id, payload_json) VALUES ($1, $2)")
        .bind(id)
        .bind(payload)
        .execute(&mut *transaction)
        .await?;
    transaction.commit().await?;
    Ok(RecordOutcome::Recorded(id))
}

/// Read a bounded job argument by internal job key.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn argument(pool: &PgPool, job: i64) -> Result<Option<String>, StoreError> {
    let row: Option<(String,)> =
        sqlx::query_as("SELECT payload_json FROM job_argument WHERE job_id = $1")
            .bind(job)
            .fetch_optional(pool)
            .await?;
    Ok(row.map(|(payload,)| payload))
}
