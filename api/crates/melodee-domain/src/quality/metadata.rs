//! Metadata Quality Score (MQS-M) reference rubric (MQS-09, MQS-13).
//!
//! The rubric is deterministic integer arithmetic with explicit rounding so that
//! identical evidence always produces identical points. Weights are a reference
//! profile for fixtures; V23 must calibrate them before any automatic decision
//! depends on them.
//!
//! A score never proves correctness, popularity, identity, or permission to
//! delete. Additional provider calls that repeat the same claim add no points.

use crate::quality::policy::{AssessmentStatus, PolicyRevision, QualityPolicy};
use crate::quality::registry::{EvidenceSource, ReasonCode};

/// How much authority the selected evidence for a field carries.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum TrustLevel {
    /// No usable value.
    Missing,
    /// One weak observation (for example a filename guess).
    WeakObservation,
    /// Applicable source metadata that is internally consistent.
    ConsistentSource,
    /// Independent corroboration or a validated Catalog decision.
    Corroborated,
    /// An explicit authorized lock or editorial correction.
    Locked,
}

impl TrustLevel {
    /// Authority in basis points (0–10,000). A lock and corroboration both earn
    /// full authority; the lock still wins any tie by selection order, not by a
    /// larger number.
    #[must_use]
    pub fn authority_basis_points(self) -> u32 {
        match self {
            Self::Missing => 0,
            Self::WeakObservation => 5_000,
            Self::ConsistentSource => 7_500,
            Self::Corroborated | Self::Locked => 10_000,
        }
    }

    /// Stable name.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Missing => "missing",
            Self::WeakObservation => "weak_observation",
            Self::ConsistentSource => "consistent_source",
            Self::Corroborated => "corroborated",
            Self::Locked => "locked",
        }
    }
}

/// The scored field groups and their maximum points.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ScoreGroup {
    /// Track title.
    TrackTitle,
    /// Accepted Track Artist credits.
    TrackCredits,
    /// Release title (context).
    ReleaseTitle,
    /// Main Release Artist (context).
    MainArtist,
    /// Release year (context).
    ReleaseYear,
    /// Track number/order (membership context).
    TrackNumber,
    /// Useful typed external identity evidence.
    ExternalIdentity,
    /// Valid selected artwork.
    Artwork,
    /// Canonical genre assignments (optional).
    Genres,
    /// Other useful descriptive metadata (capped).
    OtherMetadata,
}

impl ScoreGroup {
    /// Every group, in rubric order.
    pub const ALL: [Self; 10] = [
        Self::TrackTitle,
        Self::TrackCredits,
        Self::ReleaseTitle,
        Self::MainArtist,
        Self::ReleaseYear,
        Self::TrackNumber,
        Self::ExternalIdentity,
        Self::Artwork,
        Self::Genres,
        Self::OtherMetadata,
    ];

    /// Maximum points this group can contribute.
    #[must_use]
    pub fn maximum_points(self) -> u16 {
        match self {
            Self::TrackTitle | Self::TrackCredits => 20,
            Self::ReleaseTitle | Self::MainArtist | Self::ReleaseYear | Self::TrackNumber => 10,
            Self::ExternalIdentity => 8,
            Self::Artwork => 5,
            Self::Genres => 3,
            Self::OtherMetadata => 4,
        }
    }

    /// Whether the group is required context rather than optional enrichment.
    #[must_use]
    pub fn is_required_context(self) -> bool {
        matches!(
            self,
            Self::TrackTitle
                | Self::TrackCredits
                | Self::ReleaseTitle
                | Self::MainArtist
                | Self::ReleaseYear
                | Self::TrackNumber
        )
    }

    /// Stable name.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::TrackTitle => "track_title",
            Self::TrackCredits => "track_credits",
            Self::ReleaseTitle => "release_title",
            Self::MainArtist => "main_artist",
            Self::ReleaseYear => "release_year",
            Self::TrackNumber => "track_number",
            Self::ExternalIdentity => "external_identity",
            Self::Artwork => "artwork",
            Self::Genres => "genres",
            Self::OtherMetadata => "other_metadata",
        }
    }
}

/// Evidence selected for one field group.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FieldScoreInput {
    /// Which group.
    pub group: ScoreGroup,
    /// Authority of the selected evidence.
    pub trust: TrustLevel,
    /// Where the evidence came from, when it came from a source.
    pub source: Option<EvidenceSource>,
    /// Whether evidence for this field contradicts itself or an accepted value.
    pub conflict: bool,
}

/// The awarded points for one group.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GroupScore {
    /// Which group.
    pub group: ScoreGroup,
    /// Points awarded (0..=maximum).
    pub awarded: u16,
    /// Maximum points.
    pub maximum: u16,
    /// Authority used.
    pub trust: TrustLevel,
    /// Evidence source, when applicable.
    pub source: Option<EvidenceSource>,
    /// Whether the group was flagged as contradictory.
    pub conflict: bool,
}

/// A deterministic metadata assessment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MetadataAssessment {
    /// Policy revision that produced the score.
    pub policy: PolicyRevision,
    /// Metadata quality score 0–100, or `None` when nothing was assessed.
    pub score: Option<u16>,
    /// Per-group breakdown.
    pub groups: Vec<GroupScore>,
    /// Concerns a reviewer should see.
    pub concerns: Vec<ReasonCode>,
    /// Freshness relative to the policy supplied at assessment time.
    pub status: AssessmentStatus,
}

impl MetadataAssessment {
    /// Points awarded across all groups.
    #[must_use]
    pub fn awarded_points(&self) -> u16 {
        self.groups.iter().map(|group| group.awarded).sum()
    }

    /// Whether a specific group was scored at all.
    #[must_use]
    pub fn group(&self, group: ScoreGroup) -> Option<&GroupScore> {
        self.groups.iter().find(|entry| entry.group == group)
    }
}

/// Assess metadata under `policy`.
///
/// Duplicate entries for one group are resolved deterministically by taking the
/// highest authority; if any entry for that group is flagged as conflicting, the
/// group earns nothing and the assessment carries
/// [`ReasonCode::ContradictoryField`]. Missing groups simply contribute nothing.
#[must_use]
pub fn assess_metadata(inputs: &[FieldScoreInput], policy: &QualityPolicy) -> MetadataAssessment {
    let mut groups = Vec::with_capacity(ScoreGroup::ALL.len());
    let mut concerns = Vec::new();

    for group in ScoreGroup::ALL {
        let candidates: Vec<&FieldScoreInput> =
            inputs.iter().filter(|input| input.group == group).collect();
        if candidates.is_empty() {
            groups.push(GroupScore {
                group,
                awarded: 0,
                maximum: group.maximum_points(),
                trust: TrustLevel::Missing,
                source: None,
                conflict: false,
            });
            continue;
        }
        let conflict = candidates.iter().any(|input| input.conflict);
        if conflict {
            if !concerns.contains(&ReasonCode::ContradictoryField) {
                concerns.push(ReasonCode::ContradictoryField);
            }
            let best = candidates
                .iter()
                .max_by_key(|input| input.trust.authority_basis_points())
                .copied()
                .expect("candidates is not empty");
            groups.push(GroupScore {
                group,
                awarded: 0,
                maximum: group.maximum_points(),
                trust: best.trust,
                source: best.source,
                conflict: true,
            });
            continue;
        }
        let best = candidates
            .iter()
            .max_by_key(|input| input.trust.authority_basis_points())
            .copied()
            .expect("candidates is not empty");
        groups.push(GroupScore {
            group,
            awarded: award(group, best.trust),
            maximum: group.maximum_points(),
            trust: best.trust,
            source: best.source,
            conflict: false,
        });
    }

    let total: u16 = groups.iter().map(|group| group.awarded).sum();
    // The rubric's maxima sum to 100, so the raw total is already 0..=100.
    let score = Some(total.min(100));

    MetadataAssessment {
        policy: policy.revision,
        score,
        groups,
        concerns,
        status: AssessmentStatus::Current,
    }
}

/// Round-half-up integer award: `round(points * basis_points / 10_000)`.
fn award(group: ScoreGroup, trust: TrustLevel) -> u16 {
    let points = u32::from(group.maximum_points());
    let scaled = points * trust.authority_basis_points();
    u16::try_from((scaled + 5_000) / 10_000).unwrap_or(group.maximum_points())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input(group: ScoreGroup, trust: TrustLevel) -> FieldScoreInput {
        FieldScoreInput {
            group,
            trust,
            source: Some(EvidenceSource::Tags),
            conflict: false,
        }
    }

    #[test]
    fn rubric_maxima_sum_to_one_hundred() {
        let total: u16 = ScoreGroup::ALL
            .iter()
            .map(|group| group.maximum_points())
            .sum();
        assert_eq!(total, 100);
        let required: u16 = ScoreGroup::ALL
            .iter()
            .filter(|group| group.is_required_context())
            .map(|group| group.maximum_points())
            .sum();
        assert_eq!(
            required, 80,
            "required context is 80 of 100 reference points"
        );
    }

    #[test]
    fn full_corroborated_metadata_scores_one_hundred() {
        let inputs: Vec<_> = ScoreGroup::ALL
            .iter()
            .map(|group| input(*group, TrustLevel::Corroborated))
            .collect();
        let assessment = assess_metadata(&inputs, &QualityPolicy::reference());
        assert_eq!(assessment.score, Some(100));
        assert_eq!(assessment.awarded_points(), 100);
        assert_eq!(assessment.concerns, Vec::new());
        assert_eq!(assessment.status, AssessmentStatus::Current);
    }

    #[test]
    fn missing_metadata_scores_zero_without_pretending_to_be_measured() {
        let assessment = assess_metadata(&[], &QualityPolicy::reference());
        assert_eq!(assessment.score, Some(0));
        assert!(assessment.groups.iter().all(|group| group.awarded == 0));
    }

    #[test]
    fn weak_evidence_earns_half_authority_with_round_half_up() {
        let assessment = assess_metadata(
            &[input(ScoreGroup::TrackTitle, TrustLevel::WeakObservation)],
            &QualityPolicy::reference(),
        );
        // 20 points * 5,000 bp = 10 points.
        assert_eq!(
            assessment
                .group(ScoreGroup::TrackTitle)
                .map(|group| group.awarded),
            Some(10)
        );
    }

    #[test]
    fn repeated_provider_claims_do_not_stack() {
        let single = assess_metadata(
            &[input(ScoreGroup::TrackTitle, TrustLevel::ConsistentSource)],
            &QualityPolicy::reference(),
        );
        let repeated = assess_metadata(
            &[
                input(ScoreGroup::TrackTitle, TrustLevel::ConsistentSource),
                input(ScoreGroup::TrackTitle, TrustLevel::ConsistentSource),
                input(ScoreGroup::TrackTitle, TrustLevel::ConsistentSource),
            ],
            &QualityPolicy::reference(),
        );
        assert_eq!(single.score, repeated.score);
        assert_eq!(
            repeated
                .group(ScoreGroup::TrackTitle)
                .map(|group| group.awarded),
            Some(15)
        );
    }

    #[test]
    fn locks_and_corroboration_tie_and_conflicts_earn_nothing() {
        let locked = assess_metadata(
            &[input(ScoreGroup::TrackTitle, TrustLevel::Locked)],
            &QualityPolicy::reference(),
        );
        let corroborated = assess_metadata(
            &[input(ScoreGroup::TrackTitle, TrustLevel::Corroborated)],
            &QualityPolicy::reference(),
        );
        assert_eq!(locked.score, corroborated.score);

        let conflicting = assess_metadata(
            &[FieldScoreInput {
                group: ScoreGroup::ReleaseYear,
                trust: TrustLevel::Corroborated,
                source: Some(EvidenceSource::Provider(
                    crate::quality::registry::ProviderFamily::MusicBrainz,
                )),
                conflict: true,
            }],
            &QualityPolicy::reference(),
        );
        assert_eq!(
            conflicting
                .group(ScoreGroup::ReleaseYear)
                .map(|group| group.awarded),
            Some(0)
        );
        assert!(
            conflicting
                .concerns
                .contains(&ReasonCode::ContradictoryField)
        );
    }

    #[test]
    fn identical_evidence_scores_identically() {
        let inputs = [
            input(ScoreGroup::TrackTitle, TrustLevel::ConsistentSource),
            input(ScoreGroup::TrackCredits, TrustLevel::Corroborated),
            input(ScoreGroup::ReleaseYear, TrustLevel::WeakObservation),
        ];
        let first = assess_metadata(&inputs, &QualityPolicy::reference());
        let second = assess_metadata(&inputs, &QualityPolicy::reference());
        assert_eq!(first, second);
    }
}
