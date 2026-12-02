//! The metric dictionary.
//!
//! Each definition states its grain, unit, identity, dimensions, privacy class and
//! retention. Initial ids are **proposed** identifiers for the first contracts,
//! not final public API field names; renaming is a versioned contract change.
//!
//! The dictionary is data, not prose: tests assert that every metric declares the
//! fields the architecture requires, that ids are unique, and that nothing
//! personal is classified as public.

/// Version of this dictionary. Reports carry it so a consumer knows which
/// definitions produced the numbers.
pub const DICTIONARY_VERSION: u16 = 1;

pub use crate::reporting::privacy::PrivacyClass;

/// The grain at which a metric is counted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MetricGrain {
    /// One canonical entity (Artist/Release/Track/Asset), once.
    CanonicalEntity,
    /// One Release membership occurrence.
    MembershipOccurrence,
    /// One inbound operation generation (input item), not one attempt.
    InputGeneration,
    /// One committed effect.
    CommittedEffect,
    /// One accepted playback event.
    PlaybackEvent,
    /// One calendar bucket in a declared timezone.
    TimeBucket,
    /// One process/sample instant (live operational metric).
    SampleInstant,
}

impl MetricGrain {
    /// Stable name.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::CanonicalEntity => "canonical_entity",
            Self::MembershipOccurrence => "membership_occurrence",
            Self::InputGeneration => "input_generation",
            Self::CommittedEffect => "committed_effect",
            Self::PlaybackEvent => "playback_event",
            Self::TimeBucket => "time_bucket",
            Self::SampleInstant => "sample_instant",
        }
    }
}

/// Unit of a metric.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MetricUnit {
    /// A count of entities/events.
    Count,
    /// Milliseconds.
    Milliseconds,
    /// Bytes.
    Bytes,
    /// A ratio in basis points (10,000 = 1.0), always with a published
    /// numerator and denominator.
    BasisPoints,
}

impl MetricUnit {
    /// Stable name.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Count => "count",
            Self::Milliseconds => "milliseconds",
            Self::Bytes => "bytes",
            Self::BasisPoints => "basis_points",
        }
    }
}

/// One metric definition.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MetricDefinition {
    /// Proposed stable id (`catalog.activeArtists`, `ingestion.exactByteReuse`).
    pub id: &'static str,
    /// Counting grain.
    pub grain: MetricGrain,
    /// Unit.
    pub unit: MetricUnit,
    /// Authoritative source.
    pub source: &'static str,
    /// What makes one occurrence distinct (identity/idempotency key).
    pub identity: &'static str,
    /// Supported dimensions.
    pub dimensions: &'static [&'static str],
    /// Privacy class.
    pub privacy: PrivacyClass,
    /// Retention policy for the captured facts/aggregates.
    pub retention: &'static str,
}

/// The proposed initial dictionary.
pub const METRICS: &[MetricDefinition] = &[
    MetricDefinition {
        id: "catalog.activeArtists",
        grain: MetricGrain::CanonicalEntity,
        unit: MetricUnit::Count,
        source: "artist rows",
        identity: "distinct canonical Artist id where retired_at is null",
        dimensions: &["kind", "various_artists_included"],
        privacy: PrivacyClass::CatalogPublic,
        retention: "long_term_summary",
    },
    MetricDefinition {
        id: "catalog.releases",
        grain: MetricGrain::CanonicalEntity,
        unit: MetricUnit::Count,
        source: "release rows",
        identity: "distinct canonical Release id where retired_at is null",
        dimensions: &["release_kind", "classification"],
        privacy: PrivacyClass::CatalogPublic,
        retention: "long_term_summary",
    },
    MetricDefinition {
        id: "catalog.canonicalTracks",
        grain: MetricGrain::CanonicalEntity,
        unit: MetricUnit::Count,
        source: "track rows",
        identity: "distinct canonical Track id where retired_at is null",
        dimensions: &["content_kind"],
        privacy: PrivacyClass::CatalogPublic,
        retention: "long_term_summary",
    },
    MetricDefinition {
        id: "catalog.playableTracks",
        grain: MetricGrain::CanonicalEntity,
        unit: MetricUnit::Count,
        source: "track preferred_asset_id plus availability assessment",
        identity: "distinct Track id whose preferred asset is available",
        dimensions: &["availability", "health_scope"],
        privacy: PrivacyClass::CatalogPublic,
        retention: "long_term_summary",
    },
    MetricDefinition {
        id: "catalog.memberships",
        grain: MetricGrain::MembershipOccurrence,
        unit: MetricUnit::Count,
        source: "release_membership rows",
        identity: "membership occurrence id (intentional repeats count)",
        dimensions: &["release_kind"],
        privacy: PrivacyClass::CatalogPublic,
        retention: "long_term_summary",
    },
    MetricDefinition {
        id: "catalog.totalPlayableDuration",
        grain: MetricGrain::CanonicalEntity,
        unit: MetricUnit::Milliseconds,
        source: "verified preferred asset duration",
        identity: "sum once per canonical Track; unknown reported separately",
        dimensions: &["duration_known"],
        privacy: PrivacyClass::CatalogPublic,
        retention: "long_term_summary",
    },
    MetricDefinition {
        id: "catalog.changeEffects",
        grain: MetricGrain::CommittedEffect,
        unit: MetricUnit::Count,
        source: "committed reconciliation effects",
        identity: "effect id; net deltas reported separately from operations",
        dimensions: &["entity", "change_kind"],
        privacy: PrivacyClass::CatalogPublic,
        retention: "long_term_compact",
    },
    MetricDefinition {
        id: "ingestion.inputsDiscovered",
        grain: MetricGrain::InputGeneration,
        unit: MetricUnit::Count,
        source: "ingestion operation discovery milestone",
        identity: "operation id plus source generation",
        dimensions: &["volume", "readiness"],
        privacy: PrivacyClass::OperationalAggregate,
        retention: "detailed_90_days_then_summary",
    },
    MetricDefinition {
        id: "ingestion.completedInputs",
        grain: MetricGrain::InputGeneration,
        unit: MetricUnit::Count,
        source: "terminal item outcome",
        identity: "operation id plus generation, disjoint terminal outcome",
        dimensions: &["terminal_outcome", "new_vs_duplicate"],
        privacy: PrivacyClass::OperationalAggregate,
        retention: "detailed_90_days_then_summary",
    },
    MetricDefinition {
        id: "ingestion.exactByteReuse",
        grain: MetricGrain::InputGeneration,
        unit: MetricUnit::Count,
        source: "confirmed digest match",
        identity: "operation id plus generation; not a filename match",
        dimensions: &[],
        privacy: PrivacyClass::OperationalAggregate,
        retention: "detailed_90_days_then_summary",
    },
    MetricDefinition {
        id: "ingestion.newCanonicalTracks",
        grain: MetricGrain::CommittedEffect,
        unit: MetricUnit::Count,
        source: "committed Track creation effect",
        identity: "effect id per created Track",
        dimensions: &[],
        privacy: PrivacyClass::CatalogPublic,
        retention: "long_term_summary",
    },
    MetricDefinition {
        id: "ingestion.preferredUpgrades",
        grain: MetricGrain::CommittedEffect,
        unit: MetricUnit::Count,
        source: "committed preferred-asset switch",
        identity: "effect id; proposals and failures excluded",
        dimensions: &["policy_revision"],
        privacy: PrivacyClass::OperationalAggregate,
        retention: "long_term_compact",
    },
    MetricDefinition {
        id: "ingestion.conversionsAvoided",
        grain: MetricGrain::InputGeneration,
        unit: MetricUnit::Count,
        source: "plan decision",
        identity: "operation id plus generation where conversion was not required",
        dimensions: &["reason"],
        privacy: PrivacyClass::OperationalAggregate,
        retention: "detailed_90_days_then_summary",
    },
    MetricDefinition {
        id: "ingestion.duplicateRate",
        grain: MetricGrain::InputGeneration,
        unit: MetricUnit::BasisPoints,
        source: "completed eligible inputs",
        identity: "numerator/denominator published with the value",
        dimensions: &["includes_upgrade"],
        privacy: PrivacyClass::OperationalAggregate,
        retention: "long_term_summary",
    },
    MetricDefinition {
        id: "ingestion.timeToPlayable",
        grain: MetricGrain::InputGeneration,
        unit: MetricUnit::Milliseconds,
        source: "durable milestones",
        identity: "discovered to playable; mergeable histogram buckets",
        dimensions: &["new_vs_reuse", "validity"],
        privacy: PrivacyClass::OperationalAggregate,
        retention: "histogram_long_term",
    },
    MetricDefinition {
        id: "ingestion.timeToSearchable",
        grain: MetricGrain::InputGeneration,
        unit: MetricUnit::Milliseconds,
        source: "durable milestones",
        identity: "discovered to searchable; mergeable histogram buckets",
        dimensions: &["validity"],
        privacy: PrivacyClass::OperationalAggregate,
        retention: "histogram_long_term",
    },
    MetricDefinition {
        id: "quality.assessmentCoverage",
        grain: MetricGrain::TimeBucket,
        unit: MetricUnit::BasisPoints,
        source: "current assessments",
        identity: "current/stale/unknown counts per policy revision",
        dimensions: &["policy_revision", "status"],
        privacy: PrivacyClass::CatalogPublic,
        retention: "long_term_summary",
    },
    MetricDefinition {
        id: "listening.qualifiedPlays",
        grain: MetricGrain::PlaybackEvent,
        unit: MetricUnit::Count,
        source: "qualified playback events",
        identity: "event key namespace plus value; canonical Track",
        dimensions: &["track", "artist_credit_policy", "source"],
        privacy: PrivacyClass::PersonalPrivate,
        retention: "long_term_subject_to_user_policy",
    },
    MetricDefinition {
        id: "listening.reportedListeningTime",
        grain: MetricGrain::PlaybackEvent,
        unit: MetricUnit::Milliseconds,
        source: "validated reported playback duration",
        identity: "qualified event; never Track length times count",
        dimensions: &["coverage"],
        privacy: PrivacyClass::PersonalPrivate,
        retention: "long_term_subject_to_user_policy",
    },
    MetricDefinition {
        id: "storage.referencedAudioBytes",
        grain: MetricGrain::CanonicalEntity,
        unit: MetricUnit::Bytes,
        source: "distinct media_asset sizes",
        identity: "asset id once, not per membership",
        dimensions: &["volume", "availability"],
        privacy: PrivacyClass::OperationalAggregate,
        retention: "long_term_summary",
    },
    MetricDefinition {
        id: "storage.reclaimedBytes",
        grain: MetricGrain::CommittedEffect,
        unit: MetricUnit::Bytes,
        source: "verified unlink/reclaim result",
        identity: "reclaim effect id; counted once after verification",
        dimensions: &["volume"],
        privacy: PrivacyClass::OperationalAggregate,
        retention: "long_term_compact",
    },
    MetricDefinition {
        id: "jobs.queueDepth",
        grain: MetricGrain::SampleInstant,
        unit: MetricUnit::Count,
        source: "in-process/durable job state",
        identity: "sampled; reset-aware, not a lifetime total",
        dimensions: &["job_type", "state"],
        privacy: PrivacyClass::OperationalAggregate,
        retention: "external_monitoring",
    },
    MetricDefinition {
        id: "jobs.failedAttempts",
        grain: MetricGrain::InputGeneration,
        unit: MetricUnit::Count,
        source: "attempt records",
        identity: "attempt id; attempts are never effects",
        dimensions: &["job_type", "reason"],
        privacy: PrivacyClass::OperationalAggregate,
        retention: "detailed_90_days_then_summary",
    },
];

/// Look up a metric by id.
#[must_use]
pub fn metric_definition(id: &str) -> Option<&'static MetricDefinition> {
    METRICS.iter().find(|metric| metric.id == id)
}

/// Every definition, for dictionaries/tests.
#[must_use]
pub fn all_metrics() -> &'static [MetricDefinition] {
    METRICS
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn every_metric_declares_the_required_contract_fields() {
        assert_eq!(DICTIONARY_VERSION, 1);
        for metric in METRICS {
            assert!(!metric.id.is_empty(), "metric id");
            assert!(
                metric.id.contains('.'),
                "metric ids are namespaced: {}",
                metric.id
            );
            assert!(!metric.source.is_empty(), "{}: source", metric.id);
            assert!(!metric.identity.is_empty(), "{}: identity", metric.id);
            assert!(!metric.retention.is_empty(), "{}: retention", metric.id);
            assert_ne!(metric.grain.as_str(), "");
            assert_ne!(metric.unit.as_str(), "");
        }
    }

    #[test]
    fn metric_ids_are_unique() {
        let ids: HashSet<&str> = METRICS.iter().map(|metric| metric.id).collect();
        assert_eq!(ids.len(), METRICS.len());
        assert!(metric_definition("catalog.canonicalTracks").is_some());
        assert!(metric_definition("nope").is_none());
    }

    #[test]
    fn personal_metrics_are_private_and_not_community_aggregated() {
        let plays = metric_definition("listening.qualifiedPlays").expect("defined");
        assert_eq!(plays.privacy, PrivacyClass::PersonalPrivate);
        assert!(plays.privacy.requires_owner_authorization());
        assert!(!plays.privacy.allows_community_aggregation());
        assert_eq!(all_metrics().len(), METRICS.len());
    }

    #[test]
    fn rates_declare_basis_points_and_counts_declare_count() {
        let rate = metric_definition("ingestion.duplicateRate").expect("defined");
        assert_eq!(rate.unit, MetricUnit::BasisPoints);
        for id in ["catalog.activeArtists", "listening.qualifiedPlays"] {
            assert_eq!(
                metric_definition(id).expect("defined").unit,
                MetricUnit::Count
            );
        }
    }
}
