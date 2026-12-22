//! Ingestion execution wiring (S1-03): claim → milestone → capture → finish.
//!
//! This module connects the durable job contract (S0-07) to the replay-safe
//! capture contract (S0-04) around one media/inspection step. It proves the
//! lifecycle S1-04 will use for the full pipeline:
//!
//! 1. claim one job with the current limits and owner epoch;
//! 2. record the claim milestone once (first write wins);
//! 3. run the step (inspection/normalization/publication or a caller step);
//! 4. commit exactly one effect for the operation generation, then complete the
//!    job under the same epoch;
//! 5. on a transient failure, finish the attempt, requeue and bump the epoch so a
//!    late worker result is fenced; on a permanent failure, fail the job.
//!
//! A retry of step 4 with the same effect identity returns the existing effect and
//! adds no counters. The `EffectId` is generated at claim time so retries are stable.

pub mod artwork_recovery;
pub mod cover;
pub mod inbound;
pub mod janitor;
pub mod metadata;
pub mod pipeline;
pub mod receipt;
pub mod sidecar_inspection;
pub mod source;

use melodee_domain::jobs::{FailureClass, JobId, JobKind};
use melodee_domain::public_id::{PublicId, kind};
use melodee_domain::quality::{
    Admission, AdmissionPolicy, AudioObservation, CandidateMetadata, InspectionLevel, ReasonCode,
    SourceObservation, evaluate,
};
use melodee_domain::reporting::{
    AttemptId, EffectId, IngestionOutcome, Milestone, OperationId, SourceGeneration, Timestamp,
};
use sqlx::PgPool;

use crate::media::MediaFacts;
use crate::metrics::{Stage, StageOutcome, StageTimer};
use crate::store::jobs;
use crate::store::reporting::{self, NewOperation, RecordOutcome};
use crate::store::{StoreError, reporting::NewEffect};

/// Capture identity and policy for one job execution.
#[derive(Debug, Clone, Copy)]
pub struct CaptureContext {
    /// Logical operation this job serves.
    pub operation: OperationId,
    /// Source generation processed by this operation.
    pub generation: SourceGeneration,
    /// Quality policy revision used by the step.
    pub policy_revision: u16,
    /// Evidence registry revision used by the step.
    pub registry_version: u16,
}

/// A claimed job ready to run.
#[derive(Debug, Clone)]
pub struct StartedJob {
    /// Internal job id used for completion/failure.
    pub job_id: i64,
    /// Public job identifier.
    pub public_id: JobId,
    /// Epoch the worker presents on completion.
    pub owner_epoch: i64,
    /// Attempt identifier for the capture record.
    pub attempt: AttemptId,
    /// Effect identifier, stable across retries of this claim.
    pub effect: EffectId,
    /// Job kind.
    pub kind: JobKind,
    /// Capture context.
    pub capture: CaptureContext,
}

/// Claim the next due job of any kind and record its claim milestone.
///
/// Returns `Ok(None)` when no job can be admitted under the current limits.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn begin(
    pool: &PgPool,
    owner: &str,
    capture: CaptureContext,
    now: Timestamp,
    lease_ms: u64,
) -> Result<Option<StartedJob>, StoreError> {
    let timer = StageTimer::start(Stage::Ready);
    let Some(claimed) = jobs::claim_next(pool, owner, now, lease_ms).await? else {
        timer.finish(StageOutcome::Succeeded);
        return Ok(None);
    };
    let public_id = claimed.public_id;
    let attempt_public_id = PublicId::<kind::Attempt>::from_uuid(claimed.attempt_public_id);
    let attempt = AttemptId::from_public(attempt_public_id);
    // The reporting operation is created idempotently so the claim milestone has a
    // durable parent even when the caller has not recorded discovery yet.
    reporting::create_operation(
        pool,
        &NewOperation {
            operation: capture.operation,
            kind: "ingest",
            source_namespace: "job",
            generation: capture.generation,
            discovered_at: now,
        },
    )
    .await?;
    // The reporting attempt row shares the job attempt identity, so a capture
    // effect and a job attempt refer to the same execution.
    reporting::start_attempt(pool, capture.operation, attempt, now).await?;
    reporting::record_milestone(
        pool,
        capture.operation,
        capture.generation,
        Milestone::Claimed,
        now,
    )
    .await?;
    timer.finish(StageOutcome::Succeeded);
    tracing::debug!(
        job = %public_id,
        kind = claimed.kind.as_str(),
        attempt = %attempt_public_id,
        operation = %capture.operation,
        "claimed ingestion job"
    );
    Ok(Some(StartedJob {
        job_id: claimed.id,
        public_id,
        owner_epoch: claimed.owner_epoch,
        attempt,
        effect: EffectId::generate(),
        kind: claimed.kind,
        capture,
    }))
}

/// Commit the step effect and complete the job under the claim epoch.
///
/// Retrying with the same [`StartedJob`] returns `AlreadyRecorded` and adds no
/// counters; the job completion is idempotent because it is epoch-conditional.
///
/// # Errors
/// Returns [`StoreError`] when the effect conflicts with a different committed
/// effect for the same operation generation.
pub async fn complete_success(
    pool: &PgPool,
    started: &StartedJob,
    outcome: &IngestionOutcome,
    committed_at: Timestamp,
) -> Result<RecordOutcome<EffectId>, StoreError> {
    let timer = StageTimer::start(Stage::Commit);
    let result = reporting::commit_effect(
        pool,
        &NewEffect {
            operation: started.capture.operation,
            attempt: started.attempt,
            effect: started.effect,
            generation: started.capture.generation,
            outcome,
            policy_revision: started.capture.policy_revision,
            registry_version: started.capture.registry_version,
            committed_at,
        },
        Some(crate::store::jobs::AttemptFence::new(
            started.job_id,
            started.owner_epoch,
        )),
    )
    .await?;
    reporting::record_milestone(
        pool,
        started.capture.operation,
        started.capture.generation,
        Milestone::Committed,
        committed_at,
    )
    .await?;
    jobs::complete(
        pool,
        started.job_id,
        started.owner_epoch,
        "succeeded",
        None,
        outcome.reason.map(ReasonCode::as_str),
    )
    .await?;
    timer.finish(StageOutcome::Succeeded);
    tracing::info!(
        job = %started.public_id,
        operation = %started.capture.operation,
        effect = %started.effect,
        terminal = outcome.terminal.as_str(),
        committed = result.is_recorded(),
        "ingestion effect committed"
    );
    Ok(result)
}

/// Finish a failed attempt, retrying transient failures while attempts remain.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn complete_failure(
    pool: &PgPool,
    started: &StartedJob,
    class: FailureClass,
    reason: &str,
    now: Timestamp,
) -> Result<bool, StoreError> {
    let timer = StageTimer::start(Stage::Commit);
    let result = jobs::fail_attempt(
        pool,
        started.job_id,
        started.owner_epoch,
        class,
        reason,
        now,
    )
    .await;
    timer.finish(match (&result, class) {
        (Ok(jobs::FailureOutcome::PermanentlyFailed), FailureClass::Permanent) => {
            StageOutcome::Rejected
        }
        _ => StageOutcome::Failed,
    });
    tracing::warn!(
        job = %started.public_id,
        operation = %started.capture.operation,
        reason,
        retryable = matches!(class, FailureClass::Transient),
        "ingestion attempt failed"
    );
    result.map(|outcome| outcome != jobs::FailureOutcome::Fenced)
}

/// Map verified media facts into the S0-03 admission contract.
///
/// The mapping is intentionally explicit: a missing fact stays missing and a
/// failed decode is a contradiction, never a zero score. An `fpcalc` fingerprint
/// is *not* an admission fact; it is identity evidence for review (S1-04).
#[must_use]
pub fn admit_media(
    facts: &MediaFacts,
    metadata: &CandidateMetadata,
    policy: &AdmissionPolicy,
) -> Admission {
    let source = SourceObservation {
        readable: facts.byte_size > 0,
        byte_size: facts.byte_size,
        inspection: if facts.decode_verified {
            InspectionLevel::FullDecode
        } else {
            InspectionLevel::BoundedProbe
        },
    };
    let audio = AudioObservation {
        supported_stream: !facts.codec.is_empty() && !facts.container.is_empty(),
        duration_ms: (facts.duration_ms > 0).then_some(facts.duration_ms),
        decode_failed: !facts.decode_verified,
    };
    evaluate(source, audio, metadata, policy)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn verified_facts() -> MediaFacts {
        MediaFacts {
            container: "mp3".to_owned(),
            codec: "mp3".to_owned(),
            duration_ms: 180_000,
            bitrate_kbps: Some(320),
            sample_rate_hz: Some(48_000),
            channel_count: Some(2),
            byte_size: 4_096,
            decode_verified: true,
            genre: None,
        }
    }

    #[test]
    fn verified_media_facts_become_admission_facts() {
        let admission = admit_media(
            &verified_facts(),
            &CandidateMetadata::empty(),
            &AdmissionPolicy::reference(),
        );
        let missing = admission.missing_fields();
        assert!(
            !missing.contains(&melodee_domain::quality::FieldName::Audio),
            "a full decode establishes the audio fact"
        );
        assert!(
            !missing.contains(&melodee_domain::quality::FieldName::Duration),
            "a positive duration establishes the duration fact"
        );
        assert!(
            !admission.publishable,
            "missing metadata blocks publication even with good audio"
        );
        assert!(
            missing.contains(&melodee_domain::quality::FieldName::TrackTitle),
            "{missing:?}"
        );
    }

    #[test]
    fn failed_decode_is_never_publishable_audio() {
        let mut facts = verified_facts();
        facts.decode_verified = false;
        let admission = admit_media(
            &facts,
            &CandidateMetadata::empty(),
            &AdmissionPolicy::reference(),
        );
        assert!(!admission.publishable);
        assert!(
            admission
                .missing_fields()
                .contains(&melodee_domain::quality::FieldName::Audio),
            "{:?}",
            admission.missing_fields()
        );
    }
}
