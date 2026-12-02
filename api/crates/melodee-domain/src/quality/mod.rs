//! Melodee Quality Score (MQS) contracts.
//!
//! Four assessments are kept independent:
//!
//! | Assessment | Module |
//! |---|---|
//! | Mandatory admission facts | [`admission`] |
//! | Metadata Quality Score (MQS-M) | [`metadata`] |
//! | Audio Quality Score (AQS) | [`audio`] |
//! | Track identity confidence | CMA evidence, deliberately *not* here |
//!
//! Rules encoded here:
//!
//! * a score never authorizes deletion, merging, or identity equivalence;
//! * facts are represented by a versioned mask, not by a number ordering;
//! * metadata, audio and membership are reconciled independently;
//! * unknown and stale are explicit states, never zero;
//! * automatic preferred-asset upgrades are disabled until the policy is
//!   calibrated (a would-be upgrade becomes a review item).
//!
//! Nothing in this module touches the filesystem, a database, a network provider
//! or an AI service. Media probing and provider adapters feed typed facts in.

pub mod admission;
pub mod audio;
pub mod metadata;
pub mod policy;
pub mod registry;

pub use admission::{
    Admission, AdmissionPolicy, AudioObservation, Blocker, CandidateMetadata, FactObservation,
    FactStatus, FieldName, InspectionLevel, ObservationError, SourceObservation, evaluate,
};
pub use audio::{
    AudioAssessment, AudioComponent, AudioFacts, MediaFormat, PreferredDecision, SourceLineage,
    assess_audio, decide_preferred,
};
pub use metadata::{
    FieldScoreInput, GroupScore, MetadataAssessment, ScoreGroup, TrustLevel, assess_metadata,
};
pub use policy::{AssessmentStatus, ComparisonRefusal, PolicyRevision, QualityPolicy, comparable};
pub use registry::{
    EvidenceMask, EvidenceSource, Fact, MAX_FLAG_BITS, MaskError, ProviderFamily, REGISTRY_VERSION,
    ReasonCode, required_mask,
};

/// Combine metadata and audio scores into a display MQS.
///
/// Returns `None` unless both components are current under the same policy
/// revision. A missing or stale component is reported separately; it is never
/// replaced by zero or by an average of the other component.
#[must_use]
pub fn combined_display_score(
    metadata: &MetadataAssessment,
    audio: &AudioAssessment,
    policy: &QualityPolicy,
) -> Option<u16> {
    let metadata_status = policy.status_for(Some(metadata.policy));
    let audio_status = policy.status_for(Some(audio.policy));
    if metadata_status != policy::AssessmentStatus::Current
        || audio_status != policy::AssessmentStatus::Current
    {
        return None;
    }
    let metadata_score = metadata.score?;
    let audio_score = audio.score?;
    // round_half_up((M + A) / 2) with integer arithmetic.
    Some((metadata_score + audio_score).div_ceil(2))
}
