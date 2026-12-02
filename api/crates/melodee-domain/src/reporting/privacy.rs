//! Report privacy classes and small-cohort suppression.
//!
//! A report is not public merely because it is aggregated. Personal listening
//! data stays private to its owner unless an explicit aggregate policy allows
//! community charts, and even then a small cohort must not reveal an individual.

/// Privacy classification of a metric or report.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PrivacyClass {
    /// Operational aggregate with no personal content (queue depth, job counts).
    OperationalAggregate,
    /// Catalog facts that any authorized listener may read.
    CatalogPublic,
    /// One listener's own history/state; owner or explicit authorization only.
    PersonalPrivate,
    /// Security-sensitive or otherwise restricted data.
    Sensitive,
}

impl PrivacyClass {
    /// Stable name.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::OperationalAggregate => "operational_aggregate",
            Self::CatalogPublic => "catalog_public",
            Self::PersonalPrivate => "personal_private",
            Self::Sensitive => "sensitive",
        }
    }

    /// Whether the class may appear in a community/aggregate report at all.
    #[must_use]
    pub fn allows_community_aggregation(self) -> bool {
        matches!(self, Self::CatalogPublic | Self::OperationalAggregate)
    }

    /// Whether the value needs the owning listener's authorization or an explicit
    /// administrative grant.
    #[must_use]
    pub fn requires_owner_authorization(self) -> bool {
        matches!(self, Self::PersonalPrivate | Self::Sensitive)
    }
}

/// Result of applying the small-cohort rule.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AggregationVisibility {
    /// The aggregate may be published at the requested grain.
    Published,
    /// The cohort is too small; the aggregate is suppressed rather than rounded
    /// into a misleading value.
    Suppressed {
        /// The configured minimum.
        minimum_distinct_listeners: u32,
    },
}

/// Configuration for community aggregation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CommunityAggregation {
    /// Minimum distinct listeners before a community figure is shown.
    pub minimum_distinct_listeners: u32,
}

impl CommunityAggregation {
    /// A conservative default proposal. V27/S4 validate the actual policy.
    #[must_use]
    pub const fn proposed_default() -> Self {
        Self {
            minimum_distinct_listeners: 5,
        }
    }

    /// Apply the cohort rule to a class and observed listener count.
    #[must_use]
    pub fn visibility(
        self,
        privacy: PrivacyClass,
        distinct_listeners: u32,
    ) -> AggregationVisibility {
        if !privacy.allows_community_aggregation() {
            return AggregationVisibility::Suppressed {
                minimum_distinct_listeners: self.minimum_distinct_listeners,
            };
        }
        if distinct_listeners < self.minimum_distinct_listeners {
            return AggregationVisibility::Suppressed {
                minimum_distinct_listeners: self.minimum_distinct_listeners,
            };
        }
        AggregationVisibility::Published
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn personal_data_never_becomes_community_data() {
        let policy = CommunityAggregation::proposed_default();
        assert_eq!(
            policy.visibility(PrivacyClass::PersonalPrivate, 10_000),
            AggregationVisibility::Suppressed {
                minimum_distinct_listeners: 5
            }
        );
        assert!(PrivacyClass::PersonalPrivate.requires_owner_authorization());
        assert!(!PrivacyClass::CatalogPublic.requires_owner_authorization());
    }

    #[test]
    fn small_cohorts_are_suppressed() {
        let policy = CommunityAggregation::proposed_default();
        assert_eq!(
            policy.visibility(PrivacyClass::CatalogPublic, 4),
            AggregationVisibility::Suppressed {
                minimum_distinct_listeners: 5
            }
        );
        assert_eq!(
            policy.visibility(PrivacyClass::CatalogPublic, 5),
            AggregationVisibility::Published
        );
    }
}
