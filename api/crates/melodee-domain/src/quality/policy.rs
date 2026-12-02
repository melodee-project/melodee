//! Quality policy revisions and assessment freshness (MQS-08, MQS-13).
//!
//! Scores are only comparable when the same policy revision and the same scope
//! produced them. A stale assessment is reported as stale, never as a current
//! number, and never as zero.

use crate::quality::registry::{REGISTRY_VERSION, ReasonCode};

/// A versioned quality policy revision.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PolicyRevision(pub u16);

impl PolicyRevision {
    /// The reference rubric in this repository. **Not calibrated**: it exists so
    /// that deterministic fixtures and comparisons are possible, not to authorize
    /// automatic upgrades.
    pub const REFERENCE: Self = Self(1);
}

impl core::fmt::Display for PolicyRevision {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(formatter, "mqs-reference-{}", self.0)
    }
}

/// Assessment freshness relative to the current policy.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AssessmentStatus {
    /// Produced by the current policy revision.
    Current,
    /// Produced by an older revision; scores are not comparable.
    Stale {
        /// The revision that produced the assessment.
        assessed: PolicyRevision,
        /// The revision currently in force.
        current: PolicyRevision,
    },
    /// No usable assessment exists.
    Unknown,
}

impl AssessmentStatus {
    /// Whether a stored score may be presented as current.
    #[must_use]
    pub fn is_current(self) -> bool {
        self == Self::Current
    }

    /// The reason to attach to a non-current status.
    #[must_use]
    pub fn reason(self) -> Option<ReasonCode> {
        match self {
            Self::Current => None,
            Self::Stale { .. } => Some(ReasonCode::AssessmentStale),
            Self::Unknown => Some(ReasonCode::ReviewRequired),
        }
    }
}

/// The quality policy in force.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct QualityPolicy {
    /// Rubric revision.
    pub revision: PolicyRevision,
    /// Flag registry revision stored with the assessment.
    pub registry_version: u16,
    /// Points a candidate must exceed the incumbent by before it may replace it.
    pub minimum_upgrade_margin: u16,
    /// Whether evidence may switch the preferred asset automatically. False until
    /// V23 calibration closes; before that, a would-be upgrade becomes a review
    /// item instead of a silent replacement.
    pub automatic_upgrade_enabled: bool,
}

impl QualityPolicy {
    /// The reference policy: uncalibrated, automatic upgrades disabled.
    #[must_use]
    pub const fn reference() -> Self {
        Self {
            revision: PolicyRevision::REFERENCE,
            registry_version: REGISTRY_VERSION,
            minimum_upgrade_margin: 5,
            automatic_upgrade_enabled: false,
        }
    }

    /// Compare a stored assessment revision with this policy.
    #[must_use]
    pub fn status_for(self, assessed: Option<PolicyRevision>) -> AssessmentStatus {
        match assessed {
            None => AssessmentStatus::Unknown,
            Some(revision) if revision == self.revision => AssessmentStatus::Current,
            Some(revision) => AssessmentStatus::Stale {
                assessed: revision,
                current: self.revision,
            },
        }
    }
}

/// Why a stored score cannot be compared with another.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ComparisonRefusal {
    /// The left assessment's revision.
    pub left: PolicyRevision,
    /// The right assessment's revision.
    pub right: PolicyRevision,
}

/// Compare two assessments only when their policy revisions agree.
///
/// # Errors
/// Returns [`ComparisonRefusal`] when the revisions differ. The caller reports
/// both scores separately with their status rather than computing a difference.
pub fn comparable(left: PolicyRevision, right: PolicyRevision) -> Result<(), ComparisonRefusal> {
    if left == right {
        Ok(())
    } else {
        Err(ComparisonRefusal { left, right })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reference_policy_is_explicitly_uncalibrated() {
        let policy = QualityPolicy::reference();
        assert!(!policy.automatic_upgrade_enabled);
        assert_eq!(policy.revision, PolicyRevision::REFERENCE);
        assert_eq!(policy.registry_version, REGISTRY_VERSION);
        assert_eq!(policy.revision.to_string(), "mqs-reference-1");
    }

    #[test]
    fn status_detects_stale_and_unknown_assessments() {
        let policy = QualityPolicy::reference();
        assert_eq!(
            policy.status_for(Some(policy.revision)),
            AssessmentStatus::Current
        );
        assert_eq!(policy.status_for(None), AssessmentStatus::Unknown);
        let stale = policy.status_for(Some(PolicyRevision(0)));
        assert_eq!(
            stale,
            AssessmentStatus::Stale {
                assessed: PolicyRevision(0),
                current: policy.revision
            }
        );
        assert_eq!(stale.reason(), Some(ReasonCode::AssessmentStale));
        assert!(!stale.is_current());
    }

    #[test]
    fn mixed_policy_scores_are_not_comparable() {
        assert!(comparable(PolicyRevision(1), PolicyRevision(1)).is_ok());
        assert_eq!(
            comparable(PolicyRevision(1), PolicyRevision(2)),
            Err(ComparisonRefusal {
                left: PolicyRevision(1),
                right: PolicyRevision(2)
            })
        );
    }
}
