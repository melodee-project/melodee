//! Reporting capture access paths (S0-04).
//!
//! These functions mirror `melodee_domain::reporting` in PostgreSQL: one logical
//! operation per source generation, attempts counted separately, one committed
//! effect per generation, first-write-wins milestones, and idempotent listening
//! events. Callers pass domain values; nothing here accepts a binary payload.

use melodee_domain::ids::{ReleaseId, TrackId};
use melodee_domain::quality::ReasonCode;
use melodee_domain::reporting::{
    AttemptId, EffectId, IngestionOutcome, Milestone, OperationId, SourceGeneration, Timestamp,
};
use sqlx::PgPool;
use sqlx::types::Uuid;

use super::StoreError;

/// Whether a write created a row or found an existing one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecordOutcome<T> {
    /// The row was created now.
    Recorded(T),
    /// The row already existed (an idempotent replay).
    AlreadyRecorded(T),
}

impl<T> RecordOutcome<T> {
    /// Whether this call created the row rather than replaying an existing one.
    #[must_use]
    pub fn is_recorded(&self) -> bool {
        matches!(self, Self::Recorded(_))
    }

    /// The recorded value, whether newly created or replayed.
    #[must_use]
    pub fn value(&self) -> &T {
        match self {
            Self::Recorded(value) | Self::AlreadyRecorded(value) => value,
        }
    }
}

fn millis(at: Timestamp) -> Result<i64, StoreError> {
    i64::try_from(at.as_millis())
        .map_err(|_| StoreError::InvalidInput("timestamp exceeds the storage range".to_owned()))
}

fn generation(generation: SourceGeneration) -> Result<i32, StoreError> {
    i32::try_from(generation.0).map_err(|_| {
        StoreError::InvalidInput("source generation exceeds the storage range".to_owned())
    })
}

fn counter(value: u32) -> Result<i32, StoreError> {
    i32::try_from(value).map_err(|_| {
        StoreError::InvalidInput("effect counter exceeds the storage range".to_owned())
    })
}

/// Input for [`create_operation`].
#[derive(Debug, Clone)]
pub struct NewOperation<'a> {
    /// Stable operation identifier chosen by the caller.
    pub operation: OperationId,
    /// Operation kind (`ingest`, `reconcile`, `reassess`, `import_state`).
    pub kind: &'a str,
    /// Source namespace, e.g. the inbound volume name.
    pub source_namespace: &'a str,
    /// Source generation.
    pub generation: SourceGeneration,
    /// First discovery instant.
    pub discovered_at: Timestamp,
}

/// Create a logical operation idempotently by its public identifier.
///
/// # Errors
/// Returns [`StoreError`] for database failure or rejected values.
pub async fn create_operation(
    pool: &PgPool,
    input: &NewOperation<'_>,
) -> Result<RecordOutcome<i64>, StoreError> {
    let inserted: Option<(i64,)> = sqlx::query_as(
        "INSERT INTO ingestion_operation \
         (public_id, operation_kind, source_namespace, source_generation, discovered_at) \
         VALUES ($1, $2, $3, $4, to_timestamp($5::bigint / 1000.0)) \
         ON CONFLICT (public_id) DO NOTHING RETURNING id",
    )
    .bind(input.operation.public_id().as_uuid())
    .bind(input.kind)
    .bind(input.source_namespace)
    .bind(generation(input.generation)?)
    .bind(millis(input.discovered_at)?)
    .fetch_optional(pool)
    .await?;
    if let Some((id,)) = inserted {
        return Ok(RecordOutcome::Recorded(id));
    }
    let (id,): (i64,) = sqlx::query_as("SELECT id FROM ingestion_operation WHERE public_id = $1")
        .bind(input.operation.public_id().as_uuid())
        .fetch_one(pool)
        .await?;
    Ok(RecordOutcome::AlreadyRecorded(id))
}

/// Start a new execution attempt for an operation.
///
/// # Errors
/// Returns [`StoreError::NotFound`] when the operation public id is unknown.
pub async fn start_attempt(
    pool: &PgPool,
    operation: OperationId,
    attempt: AttemptId,
    started_at: Timestamp,
) -> Result<i64, StoreError> {
    let operation_id: Option<(i64,)> =
        sqlx::query_as("SELECT id FROM ingestion_operation WHERE public_id = $1")
            .bind(operation.public_id().as_uuid())
            .fetch_optional(pool)
            .await?;
    let operation_id = operation_id.ok_or(StoreError::NotFound)?.0;
    let (id,): (i64,) = sqlx::query_as(
        "INSERT INTO ingestion_attempt (public_id, operation_id, started_at) \
         VALUES ($1, $2, to_timestamp($3::bigint / 1000.0)) RETURNING id",
    )
    .bind(attempt.public_id().as_uuid())
    .bind(operation_id)
    .bind(millis(started_at)?)
    .fetch_one(pool)
    .await?;
    Ok(id)
}

/// Finish an attempt that committed no effect (review-only, rejected or failed).
///
/// Attempts are reported separately from committed effects; an outcome with no
/// counters must be recorded here rather than as a zero effect.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn finish_attempt(
    pool: &PgPool,
    attempt: AttemptId,
    terminal_outcome: &str,
    reason: Option<&str>,
) -> Result<bool, StoreError> {
    let updated = sqlx::query(
        "UPDATE ingestion_attempt SET finished_at = now(), terminal_outcome = $2, \
                reason_code = $3 \
         WHERE public_id = $1 AND finished_at IS NULL",
    )
    .bind(attempt.public_id().as_uuid())
    .bind(terminal_outcome)
    .bind(reason)
    .execute(pool)
    .await?;
    Ok(updated.rows_affected() == 1)
}

/// Input for [`commit_effect`].
#[derive(Debug, Clone)]
pub struct NewEffect<'a> {
    /// Logical operation.
    pub operation: OperationId,
    /// Attempt that first committed the effect.
    pub attempt: AttemptId,
    /// Caller-chosen effect identifier (stable across retries).
    pub effect: EffectId,
    /// Source generation the effect covers.
    pub generation: SourceGeneration,
    /// Independent dispositions and counters.
    pub outcome: &'a IngestionOutcome,
    /// Quality policy revision.
    pub policy_revision: u16,
    /// Evidence registry revision.
    pub registry_version: u16,
    /// Commit instant.
    pub committed_at: Timestamp,
}

/// Commit one effect idempotently.
///
/// # Errors
/// Returns [`StoreError::EffectConflict`] when a different effect already owns the
/// operation generation, [`StoreError::NotFound`] for an unknown operation or
/// attempt, and [`StoreError::InvalidInput`] for an outcome without counters.
pub async fn commit_effect(
    pool: &PgPool,
    input: &NewEffect<'_>,
    attempt: Option<super::jobs::AttemptFence>,
) -> Result<RecordOutcome<EffectId>, StoreError> {
    let outcome = input.outcome;
    if !outcome.has_effects() {
        return Err(StoreError::InvalidInput(
            "an outcome with no committed counters must be recorded as an attempt".to_owned(),
        ));
    }
    let mut transaction = pool.begin().await?;
    let operation_id: Option<(i64,)> =
        sqlx::query_as("SELECT id FROM ingestion_operation WHERE public_id = $1")
            .bind(input.operation.public_id().as_uuid())
            .fetch_optional(&mut *transaction)
            .await?;
    let operation_id = operation_id.ok_or(StoreError::NotFound)?.0;
    let attempt_id: Option<(i64,)> = sqlx::query_as(
        "SELECT id FROM ingestion_attempt WHERE public_id = $1 AND operation_id = $2",
    )
    .bind(input.attempt.public_id().as_uuid())
    .bind(operation_id)
    .fetch_optional(&mut *transaction)
    .await?;
    let attempt_id = attempt_id.ok_or(StoreError::NotFound)?.0;

    let inserted: Option<(i64,)> = sqlx::query_as(
        "INSERT INTO ingestion_effect \
         (public_id, operation_id, attempt_id, source_generation, terminal_outcome, \
          audio_disposition, membership_action, metadata_effect, reason_code, \
          tracks_created, tracks_reused, artists_created, releases_created, \
          memberships_added, assets_created, assets_reused, metadata_fields_updated, \
          policy_revision, registry_version, committed_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, \
                 $17, $18, $19, to_timestamp($20::bigint / 1000.0)) \
         ON CONFLICT (operation_id, source_generation) DO NOTHING RETURNING id",
    )
    .bind(input.effect.public_id().as_uuid())
    .bind(operation_id)
    .bind(attempt_id)
    .bind(generation(input.generation)?)
    .bind(outcome.terminal.as_str())
    .bind(outcome.audio.as_str())
    .bind(outcome.membership.as_str())
    .bind(outcome.metadata.as_str())
    .bind(outcome.reason.map(ReasonCode::as_str))
    .bind(counter(outcome.effects.tracks_created)?)
    .bind(counter(outcome.effects.tracks_reused)?)
    .bind(counter(outcome.effects.artists_created)?)
    .bind(counter(outcome.effects.releases_created)?)
    .bind(counter(outcome.effects.memberships_added)?)
    .bind(counter(outcome.effects.assets_created)?)
    .bind(counter(outcome.effects.assets_reused)?)
    .bind(counter(outcome.effects.metadata_fields_updated)?)
    .bind(i32::from(input.policy_revision))
    .bind(i32::from(input.registry_version))
    .bind(millis(input.committed_at)?)
    .fetch_optional(&mut *transaction)
    .await?;

    let result = if inserted.is_some() {
        RecordOutcome::Recorded(input.effect)
    } else {
        let (existing_public,): (Uuid,) = sqlx::query_as(
            "SELECT public_id FROM ingestion_effect \
             WHERE operation_id = $1 AND source_generation = $2",
        )
        .bind(operation_id)
        .bind(generation(input.generation)?)
        .fetch_one(&mut *transaction)
        .await?;
        if existing_public != input.effect.public_id().as_uuid() {
            return Err(StoreError::EffectConflict {
                existing_effect: existing_public.to_string(),
            });
        }
        RecordOutcome::AlreadyRecorded(input.effect)
    };
    // A committed effect is authoritative success. Verify the claim in the same
    // transaction so a stale attempt cannot record an effect after a retry owns
    // the job. The epoch (not the state) identifies the claim: replaying the same
    // attempt after it completed its job remains idempotent and allowed.
    if let Some(fence) = attempt {
        fence.verify_claim(&mut transaction).await?;
    }
    transaction.commit().await?;
    Ok(result)
}

/// Record a durable milestone, first write wins.
///
/// # Errors
/// Returns [`StoreError::NotFound`] for an unknown operation.
pub async fn record_milestone(
    pool: &PgPool,
    operation: OperationId,
    source_generation: SourceGeneration,
    milestone: Milestone,
    occurred_at: Timestamp,
) -> Result<RecordOutcome<()>, StoreError> {
    let inserted: Option<(i64,)> = sqlx::query_as(
        "INSERT INTO ingestion_milestone \
         (operation_id, source_generation, milestone, occurred_at) \
         SELECT id, $2, $3, to_timestamp($4::bigint / 1000.0) \
         FROM ingestion_operation WHERE public_id = $1 \
         ON CONFLICT (operation_id, source_generation, milestone) DO NOTHING \
         RETURNING id",
    )
    .bind(operation.public_id().as_uuid())
    .bind(generation(source_generation)?)
    .bind(milestone.as_str())
    .bind(millis(occurred_at)?)
    .fetch_optional(pool)
    .await?;
    if inserted.is_some() {
        return Ok(RecordOutcome::Recorded(()));
    }
    let exists: Option<(i64,)> =
        sqlx::query_as("SELECT id FROM ingestion_operation WHERE public_id = $1")
            .bind(operation.public_id().as_uuid())
            .fetch_optional(pool)
            .await?;
    exists.ok_or(StoreError::NotFound)?;
    Ok(RecordOutcome::AlreadyRecorded(()))
}

/// Record a milestone only while the presenting attempt still owns the job.
///
/// Milestones are externally visible ingestion progress. The insert and the
/// epoch verification share a transaction so a replaced attempt cannot report a
/// milestone for work its replacement now owns.
///
/// # Errors
/// Returns [`StoreError::StaleAttempt`] when the epoch no longer matches.
pub async fn record_milestone_fenced(
    pool: &PgPool,
    operation: OperationId,
    source_generation: SourceGeneration,
    milestone: Milestone,
    occurred_at: Timestamp,
    attempt: super::jobs::AttemptFence,
) -> Result<RecordOutcome<()>, StoreError> {
    let mut transaction = pool.begin().await?;
    let inserted: Option<(i64,)> = sqlx::query_as(
        "INSERT INTO ingestion_milestone \
         (operation_id, source_generation, milestone, occurred_at) \
         SELECT id, $2, $3, to_timestamp($4::bigint / 1000.0) \
         FROM ingestion_operation WHERE public_id = $1 \
         ON CONFLICT (operation_id, source_generation, milestone) DO NOTHING \
         RETURNING id",
    )
    .bind(operation.public_id().as_uuid())
    .bind(generation(source_generation)?)
    .bind(milestone.as_str())
    .bind(millis(occurred_at)?)
    .fetch_optional(&mut *transaction)
    .await?;
    let result = if inserted.is_some() {
        RecordOutcome::Recorded(())
    } else {
        let exists: Option<(i64,)> =
            sqlx::query_as("SELECT id FROM ingestion_operation WHERE public_id = $1")
                .bind(operation.public_id().as_uuid())
                .fetch_optional(&mut *transaction)
                .await?;
        exists.ok_or(StoreError::NotFound)?;
        RecordOutcome::AlreadyRecorded(())
    };
    attempt.verify_running(&mut transaction).await?;
    transaction.commit().await?;
    Ok(result)
}

/// Input for [`record_listening_event`].
#[derive(Debug, Clone)]
pub struct NewListeningEvent<'a> {
    /// Listener namespace.
    pub listener_namespace: &'a str,
    /// Listener id within the namespace.
    pub listener_id: &'a str,
    /// Client event namespace.
    pub event_namespace: &'a str,
    /// Client event value.
    pub event_value: &'a str,
    /// Canonical Track.
    pub track: TrackId,
    /// Reported playback duration.
    pub played_ms: u64,
    /// Source/protocol name.
    pub source: &'a str,
    /// Completion status name.
    pub completion: &'a str,
    /// Qualification name.
    pub qualification: &'a str,
    /// Policy revision.
    pub policy_revision: u16,
    /// Client occurrence instant.
    pub occurred_at: Timestamp,
}

/// Record a listening event idempotently by client event identity.
///
/// # Errors
/// Returns [`StoreError`] for database failure or rejected values.
pub async fn record_listening_event(
    pool: &PgPool,
    input: &NewListeningEvent<'_>,
) -> Result<RecordOutcome<i64>, StoreError> {
    let public_id =
        melodee_domain::public_id::PublicId::<melodee_domain::kind::Operation>::generate();
    let inserted: Option<(i64,)> = sqlx::query_as(
        "INSERT INTO listening_event \
         (public_id, listener_namespace, listener_id, event_namespace, event_value, \
          track_id, occurred_at, played_ms, playback_source, completion_status, \
          qualification, policy_revision) \
         VALUES ($1, $2, $3, $4, $5, $6, to_timestamp($7::bigint / 1000.0), $8, $9, $10, $11, $12) \
         ON CONFLICT (listener_namespace, listener_id, event_namespace, event_value) DO NOTHING \
         RETURNING id",
    )
    .bind(public_id.as_uuid())
    .bind(input.listener_namespace)
    .bind(input.listener_id)
    .bind(input.event_namespace)
    .bind(input.event_value)
    .bind(input.track.raw())
    .bind(millis(input.occurred_at)?)
    .bind(
        i64::try_from(input.played_ms)
            .map_err(|_| StoreError::InvalidInput("played duration too large".to_owned()))?,
    )
    .bind(input.source)
    .bind(input.completion)
    .bind(input.qualification)
    .bind(i32::from(input.policy_revision))
    .fetch_optional(pool)
    .await?;
    if let Some((id,)) = inserted {
        return Ok(RecordOutcome::Recorded(id));
    }
    let (id,): (i64,) = sqlx::query_as(
        "SELECT id FROM listening_event \
         WHERE listener_namespace = $1 AND listener_id = $2 \
           AND event_namespace = $3 AND event_value = $4",
    )
    .bind(input.listener_namespace)
    .bind(input.listener_id)
    .bind(input.event_namespace)
    .bind(input.event_value)
    .fetch_one(pool)
    .await?;
    Ok(RecordOutcome::AlreadyRecorded(id))
}

/// The committed effect public identifier for an operation generation, if any.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn committed_effect(
    pool: &PgPool,
    operation: OperationId,
    source_generation: SourceGeneration,
) -> Result<Option<Uuid>, StoreError> {
    let row: Option<(Uuid,)> = sqlx::query_as(
        "SELECT e.public_id FROM ingestion_effect e \
         JOIN ingestion_operation o ON o.id = e.operation_id \
         WHERE o.public_id = $1 AND e.source_generation = $2",
    )
    .bind(operation.public_id().as_uuid())
    .bind(generation(source_generation)?)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(|(value,)| value))
}

/// ADR-0053: upsert the observed intended track count for one ingestion source.
///
/// The observation is a durable coverage fact captured at ingestion time, not
/// a reconstruction from logs (DECISIONS D35). Re-running a source refreshes
/// the count and the observation instant.
///
/// # Errors
/// Returns [`StoreError::InvalidInput`] for a negative count and [`StoreError`]
/// for database failure.
pub async fn record_source_observation(
    pool: &PgPool,
    source_path: &str,
    observed_track_count: i32,
) -> Result<(), StoreError> {
    if observed_track_count < 0 {
        return Err(StoreError::InvalidInput(
            "observed track count must not be negative".to_owned(),
        ));
    }
    sqlx::query(
        "INSERT INTO source_observation (public_id, source_path, observed_track_count) \
         VALUES (gen_random_uuid(), $1, $2) \
         ON CONFLICT (source_path) DO UPDATE SET \
           observed_track_count = EXCLUDED.observed_track_count, \
           observed_at = now()",
    )
    .bind(source_path)
    .bind(observed_track_count)
    .execute(pool)
    .await?;
    Ok(())
}

/// ADR-0053: link a source observation to the Release the run resolved.
///
/// Only fills a missing link; a later run never rewrites an established one.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn set_observation_release(
    pool: &PgPool,
    source_path: &str,
    release: ReleaseId,
) -> Result<(), StoreError> {
    sqlx::query(
        "UPDATE source_observation SET release_id = $2 \
         WHERE source_path = $1 AND release_id IS NULL",
    )
    .bind(source_path)
    .bind(release.raw())
    .execute(pool)
    .await?;
    Ok(())
}
