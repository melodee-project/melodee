//! Reporting contracts: grain, effect identity, time milestones, outcomes,
//! playback event identity and the metric dictionary.
//!
//! These are the contracts that S1 instrumentation must obey *before* the first
//! real corpus is processed. They are pure: no database, clock, network or
//! logging dependency.
//!
//! Non-negotiable rules encoded here:
//!
//! * an attempt is not an effect (retry counts as an attempt, never as a second
//!   committed outcome);
//! * terminal outcomes are disjoint, so a stacked chart does not double count;
//! * membership, metadata and audio effects are independent dimensions;
//! * a committed effect is identified by (operation, source generation) and can
//!   only be recorded once;
//! * fetched bytes and prefetch are never plays; a play needs a client-reported
//!   playback event;
//! * missing or stale data is reported as unknown, never zero;
//! * personal metrics are private by class, and small cohorts are suppressed.

mod capture;
mod histogram;
mod metric;
mod milestones;
mod outcome;
mod playback;
mod privacy;
mod time;

pub use capture::{CaptureError, CaptureOutcome, CaptureRecord, EffectLedger, EffectRecord};
pub use histogram::{DurationHistogram, HistogramError, PERCENTILE_SCALE};
pub use metric::{
    DICTIONARY_VERSION, MetricDefinition, MetricGrain, MetricUnit, PrivacyClass, all_metrics,
    metric_definition,
};
pub use milestones::{
    Availability, Milestone, MilestoneError, OperationTimeline, TimeToPlayable, TimingStatus,
};
pub use outcome::{
    AudioDisposition, CommittedEffects, IngestionOutcome, MembershipAction, MetadataEffect,
    TerminalOutcome,
};
pub use playback::{
    CompletionStatus, EventKeyError, ListeningEvent, PlaybackEventKey, PlaybackPolicy,
    PlaybackSource, Qualification, qualify_play,
};
pub use privacy::{AggregationVisibility, CommunityAggregation};
pub use time::Timestamp;

use crate::public_id::{PublicId, kind};

/// A durable, logical ingestion/reconciliation operation.
///
/// It is created once per discovered source item, not once per retry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct OperationId(PublicId<kind::Operation>);

/// One execution attempt of an operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct AttemptId(PublicId<kind::Attempt>);

/// One committed business effect.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct EffectId(PublicId<kind::Effect>);

impl OperationId {
    /// Generate a new operation identifier.
    #[must_use]
    pub fn generate() -> Self {
        Self(PublicId::generate())
    }

    /// Parse an operation identifier.
    ///
    /// # Errors
    /// Returns the public-identifier parse error.
    pub fn parse(input: &str) -> Result<Self, crate::public_id::PublicIdError> {
        PublicId::parse(input).map(Self)
    }

    /// Wrap an existing public identifier.
    ///
    /// Used when a durable job owns the logical operation, so retries reuse one
    /// operation identity instead of creating a new one per attempt.
    #[must_use]
    pub fn from_public(public_id: PublicId<kind::Operation>) -> Self {
        Self(public_id)
    }

    /// The underlying public identifier.
    #[must_use]
    pub fn public_id(self) -> PublicId<kind::Operation> {
        self.0
    }
}

impl AttemptId {
    /// Generate a new attempt identifier.
    #[must_use]
    pub fn generate() -> Self {
        Self(PublicId::generate())
    }

    /// Wrap an existing public identifier.
    #[must_use]
    pub fn from_public(public_id: PublicId<kind::Attempt>) -> Self {
        Self(public_id)
    }

    /// The underlying public identifier.
    #[must_use]
    pub fn public_id(self) -> PublicId<kind::Attempt> {
        self.0
    }
}

impl EffectId {
    /// Generate a new effect identifier.
    #[must_use]
    pub fn generate() -> Self {
        Self(PublicId::generate())
    }

    /// Wrap an existing public identifier.
    ///
    /// A job owns at most one committed effect per operation generation, so a
    /// deterministic identifier makes a retried commit idempotent instead of
    /// creating a second effect.
    #[must_use]
    pub fn from_public(public_id: PublicId<kind::Effect>) -> Self {
        Self(public_id)
    }

    /// The underlying public identifier.
    #[must_use]
    pub fn public_id(self) -> PublicId<kind::Effect> {
        self.0
    }
}

impl core::fmt::Display for EffectId {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(formatter, "{}", self.0)
    }
}

impl core::fmt::Display for OperationId {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(formatter, "{}", self.0)
    }
}

impl core::fmt::Display for AttemptId {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(formatter, "{}", self.0)
    }
}

/// The generation of a source item. A changed file is a new generation and
/// therefore a new operation subject, never a second effect of the old one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SourceGeneration(pub u32);

impl SourceGeneration {
    /// The first observed generation of an item.
    #[must_use]
    pub const fn first() -> Self {
        Self(1)
    }

    /// The next generation after the item changed.
    ///
    /// # Errors
    /// Returns `None` when the counter would overflow; the caller must treat that
    /// as a review condition rather than wrapping.
    #[must_use]
    pub fn next(self) -> Option<Self> {
        self.0.checked_add(1).map(Self)
    }
}

/// Idempotency key of a committed effect.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct EffectKey {
    /// The logical operation.
    pub operation: OperationId,
    /// The source generation that was processed.
    pub generation: SourceGeneration,
}

impl EffectKey {
    /// Build a key.
    #[must_use]
    pub const fn new(operation: OperationId, generation: SourceGeneration) -> Self {
        Self {
            operation,
            generation,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identifiers_are_distinct_values_and_parse_back() {
        let operation = OperationId::generate();
        let attempt = AttemptId::generate();
        assert_ne!(
            operation.public_id().as_uuid(),
            attempt.public_id().as_uuid()
        );
        let parsed = OperationId::parse(&operation.public_id().to_hyphenated());
        assert!(parsed.is_ok());
        assert!(OperationId::parse("not-a-uuid").is_err());
    }

    #[test]
    fn generations_advance_without_wrapping() {
        assert_eq!(SourceGeneration::first().0, 1);
        assert_eq!(SourceGeneration::first().next(), Some(SourceGeneration(2)));
        assert_eq!(SourceGeneration(u32::MAX).next(), None);
    }
}
