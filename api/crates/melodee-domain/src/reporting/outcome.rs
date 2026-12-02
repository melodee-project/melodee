//! Disjoint terminal outcomes and independent committed-effect counters.
//!
//! The terminal outcome answers "how did this input finish?" and may be stacked in
//! a chart. Audio disposition, membership effect and metadata effect are separate
//! dimensions because one input can publish new audio, add a missing membership
//! and update a locked field independently.

use crate::quality::ReasonCode;

/// Mutually exclusive terminal result for one completed input.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TerminalOutcome {
    /// New preferred audio was published under the accepted policy.
    NewPublication,
    /// The input was equivalent to existing content and no new audio was needed.
    EquivalentReused,
    /// A verified preferred asset replaced the previous one.
    PreferredUpgraded,
    /// Only metadata/membership effects were committed; audio was unchanged.
    CatalogOnlyImprovement,
    /// The input was rejected for a stable reason and is not retried blindly.
    Rejected,
    /// The input is held for review; it is outstanding, not completed.
    ReviewRequired,
    /// Processing failed; the input remains retryable/custodial.
    Failed,
}

impl TerminalOutcome {
    /// Stable name.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::NewPublication => "new_publication",
            Self::EquivalentReused => "equivalent_reused",
            Self::PreferredUpgraded => "preferred_upgraded",
            Self::CatalogOnlyImprovement => "catalog_only_improvement",
            Self::Rejected => "rejected",
            Self::ReviewRequired => "review_required",
            Self::Failed => "failed",
        }
    }

    /// Whether this outcome counts as a completed input for rates. Review and
    /// failure are reported separately from completed dispositions.
    #[must_use]
    pub fn is_completed(self) -> bool {
        !matches!(self, Self::ReviewRequired | Self::Failed)
    }
}

/// What happened to the audio bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AudioDisposition {
    /// A new media asset was committed.
    NewAsset,
    /// An existing verified asset was reused (exact bytes or equivalent content).
    ReusedAsset,
    /// The preferred asset reference switched to a verified better asset.
    UpgradedAsset,
    /// No audio effect was required.
    NotRequired,
    /// Not evaluated (for example, metadata-only repair).
    Unknown,
}

impl AudioDisposition {
    /// Stable name.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::NewAsset => "new_asset",
            Self::ReusedAsset => "reused_asset",
            Self::UpgradedAsset => "upgraded_asset",
            Self::NotRequired => "not_required",
            Self::Unknown => "unknown",
        }
    }
}

/// What happened to Release membership.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MembershipAction {
    /// Memberships were added.
    Added,
    /// All memberships already existed.
    AlreadyPresent,
    /// No membership change applied.
    NotApplicable,
}

impl MembershipAction {
    /// Stable name.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Added => "added",
            Self::AlreadyPresent => "already_present",
            Self::NotApplicable => "not_applicable",
        }
    }
}

/// What happened to canonical metadata.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MetadataEffect {
    /// Fields were filled or improved.
    Updated,
    /// A lock or stronger evidence retained the existing value.
    LockedRetained,
    /// No metadata change applied.
    Unchanged,
}

impl MetadataEffect {
    /// Stable name.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Updated => "updated",
            Self::LockedRetained => "locked_retained",
            Self::Unchanged => "unchanged",
        }
    }
}

/// Counters for one committed effect. These are effects, not attempts.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CommittedEffects {
    /// Canonical Tracks created.
    pub tracks_created: u32,
    /// Canonical Tracks reused.
    pub tracks_reused: u32,
    /// Artists created.
    pub artists_created: u32,
    /// Releases created.
    pub releases_created: u32,
    /// Release memberships added (occurrences, not distinct Tracks).
    pub memberships_added: u32,
    /// Media assets created.
    pub assets_created: u32,
    /// Media assets reused.
    pub assets_reused: u32,
    /// Metadata field updates committed.
    pub metadata_fields_updated: u32,
}

impl CommittedEffects {
    /// Whether this effect committed nothing (a no-op retry is not an effect).
    #[must_use]
    pub fn is_empty(self) -> bool {
        self == Self::default()
    }
}

/// The complete independent disposition of one input.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IngestionOutcome {
    /// How the input finished.
    pub terminal: TerminalOutcome,
    /// Audio dimension.
    pub audio: AudioDisposition,
    /// Membership dimension.
    pub membership: MembershipAction,
    /// Metadata dimension.
    pub metadata: MetadataEffect,
    /// Stable reason, when one applies.
    pub reason: Option<ReasonCode>,
    /// Committed effect counters.
    pub effects: CommittedEffects,
}

impl IngestionOutcome {
    /// A rejected input with a stable reason and no committed effects.
    #[must_use]
    pub fn rejected(reason: ReasonCode) -> Self {
        Self {
            terminal: TerminalOutcome::Rejected,
            audio: AudioDisposition::NotRequired,
            membership: MembershipAction::NotApplicable,
            metadata: MetadataEffect::Unchanged,
            reason: Some(reason),
            effects: CommittedEffects::default(),
        }
    }

    /// Whether the outcome claims any committed Catalog change.
    #[must_use]
    pub fn has_effects(self) -> bool {
        !self.effects.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn terminal_outcomes_are_disjoint_and_named() {
        let all = [
            TerminalOutcome::NewPublication,
            TerminalOutcome::EquivalentReused,
            TerminalOutcome::PreferredUpgraded,
            TerminalOutcome::CatalogOnlyImprovement,
            TerminalOutcome::Rejected,
            TerminalOutcome::ReviewRequired,
            TerminalOutcome::Failed,
        ];
        let mut names: Vec<&str> = all.iter().map(|outcome| outcome.as_str()).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), all.len(), "terminal outcomes must be distinct");
        assert!(TerminalOutcome::NewPublication.is_completed());
        assert!(!TerminalOutcome::ReviewRequired.is_completed());
        assert!(!TerminalOutcome::Failed.is_completed());
    }

    #[test]
    fn one_input_can_report_independent_dimensions() {
        let outcome = IngestionOutcome {
            terminal: TerminalOutcome::CatalogOnlyImprovement,
            audio: AudioDisposition::ReusedAsset,
            membership: MembershipAction::Added,
            metadata: MetadataEffect::Updated,
            reason: Some(ReasonCode::ExactBytesReused),
            effects: CommittedEffects {
                memberships_added: 18,
                metadata_fields_updated: 2,
                ..CommittedEffects::default()
            },
        };
        assert!(outcome.has_effects());
        assert_eq!(outcome.effects.memberships_added, 18);
        assert_eq!(outcome.audio, AudioDisposition::ReusedAsset);
    }

    #[test]
    fn rejection_commits_nothing() {
        let rejected = IngestionOutcome::rejected(ReasonCode::RequiredFieldMissing);
        assert!(!rejected.has_effects());
        assert_eq!(rejected.reason, Some(ReasonCode::RequiredFieldMissing));
        assert!(rejected.terminal.is_completed());
    }
}
