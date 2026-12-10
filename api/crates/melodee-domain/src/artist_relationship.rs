//! Factual Artist-to-Artist relationship domain types (ADR-0063).
//!
//! Artist Relationships represent factual associations between independently
//! retained canonical Artists and are strictly separate from `artist_alias`,
//! `artist_redirect`, `release_credit`, and `track_artist_credit`.

use core::fmt;

/// Supported factual Artist-to-Artist relationship types (ADR-0063 §4.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RelationshipType {
    /// Musician is or was a member of a musical entity.
    MemberOf,
    /// Artist founded a musical entity.
    FounderOf,
    /// Artist leads or led a musical entity.
    LeaderOf,
    /// Artist contributes to another musical entity.
    ContributorTo,
    /// Established ongoing collaborative relationship (symmetric).
    CollaboratesWith,
    /// Distinct musical entity is a side project of another Artist.
    SideProjectOf,
    /// Distinct musical entity serves as another Artist's backing band.
    BackingBandOf,
    /// Distinct musical entity succeeds another musical entity.
    SuccessorOf,
}

impl RelationshipType {
    /// Wire / database token.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::MemberOf => "member_of",
            Self::FounderOf => "founder_of",
            Self::LeaderOf => "leader_of",
            Self::ContributorTo => "contributor_to",
            Self::CollaboratesWith => "collaborates_with",
            Self::SideProjectOf => "side_project_of",
            Self::BackingBandOf => "backing_band_of",
            Self::SuccessorOf => "successor_of",
        }
    }

    /// Parse a wire / database token.
    ///
    /// # Errors
    /// Returns an error string when `value` is not a supported relationship type.
    pub fn parse(value: &str) -> Result<Self, String> {
        match value.trim() {
            "member_of" => Ok(Self::MemberOf),
            "founder_of" => Ok(Self::FounderOf),
            "leader_of" => Ok(Self::LeaderOf),
            "contributor_to" => Ok(Self::ContributorTo),
            "collaborates_with" => Ok(Self::CollaboratesWith),
            "side_project_of" => Ok(Self::SideProjectOf),
            "backing_band_of" => Ok(Self::BackingBandOf),
            "successor_of" => Ok(Self::SuccessorOf),
            other => Err(format!("unknown artist relationship type: {other}")),
        }
    }

    /// Whether the relationship is symmetric and canonicalizes `source_artist_id < target_artist_id`.
    #[must_use]
    pub const fn is_symmetric(self) -> bool {
        matches!(self, Self::CollaboratesWith)
    }

    /// Human-readable label when viewing from `source` toward `target`.
    #[must_use]
    pub const fn forward_label(self, ended: bool) -> &'static str {
        match (self, ended) {
            (Self::MemberOf, true) => "Former member of",
            (Self::MemberOf, false) => "Member of",
            (Self::FounderOf, _) => "Founded",
            (Self::LeaderOf, true) => "Led",
            (Self::LeaderOf, false) => "Leads",
            (Self::ContributorTo, _) => "Contributor to",
            (Self::CollaboratesWith, _) => "Collaborates with",
            (Self::SideProjectOf, _) => "Side project of",
            (Self::BackingBandOf, _) => "Backing band for",
            (Self::SuccessorOf, _) => "Successor of",
        }
    }

    /// Human-readable label when viewing from `target` toward `source`.
    #[must_use]
    pub const fn inverse_label(self, ended: bool) -> &'static str {
        match (self, ended) {
            (Self::MemberOf, true) => "Former member",
            (Self::MemberOf, false) => "Has member",
            (Self::FounderOf, _) => "Founded by",
            (Self::LeaderOf, _) => "Led by",
            (Self::ContributorTo, _) => "Has contributor",
            (Self::CollaboratesWith, _) => "Collaborates with",
            (Self::SideProjectOf, _) => "Has side project",
            (Self::BackingBandOf, _) => "Backed by",
            (Self::SuccessorOf, _) => "Predecessor of",
        }
    }
}

impl fmt::Display for RelationshipType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Editorial verification status of an Artist Relationship (ADR-0063 §4.4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum VerificationStatus {
    /// Proposed or imported candidate; excluded from listener search and merge guard.
    Unverified,
    /// Administratively verified fact; participates in 1-hop search and merge protection.
    Verified,
    /// Administratively rejected; never silently overridden by automated enrichment.
    Rejected,
}

impl VerificationStatus {
    /// Wire / database token.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Unverified => "unverified",
            Self::Verified => "verified",
            Self::Rejected => "rejected",
        }
    }

    /// Parse a wire / database token.
    ///
    /// # Errors
    /// Returns an error string when `value` is not recognized.
    pub fn parse(value: &str) -> Result<Self, String> {
        match value.trim() {
            "unverified" => Ok(Self::Unverified),
            "verified" => Ok(Self::Verified),
            "rejected" => Ok(Self::Rejected),
            other => Err(format!("unknown verification status: {other}")),
        }
    }

    /// Explicit conflict resolution when deduplicating two equivalent relationships
    /// during a genuine duplicate Artist merge (ADR-0063 §4.4).
    ///
    /// Returns `Err` on `Verified` vs `Rejected`, which requires explicit admin resolution.
    ///
    /// # Errors
    /// Returns an error when a `Verified` and a `Rejected` relationship collide.
    pub fn reconcile_merge(self, other: Self) -> Result<Self, &'static str> {
        match (self, other) {
            (Self::Verified, Self::Verified | Self::Unverified)
            | (Self::Unverified, Self::Verified) => Ok(Self::Verified),
            (Self::Rejected, Self::Rejected | Self::Unverified)
            | (Self::Unverified, Self::Rejected) => Ok(Self::Rejected),
            (Self::Unverified, Self::Unverified) => Ok(Self::Unverified),
            (Self::Verified, Self::Rejected) | (Self::Rejected, Self::Verified) => Err(
                "conflicting verified and rejected relationship statuses require manual resolution",
            ),
        }
    }
}

/// Evidence source kind for `artist_relationship_evidence`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EvidenceSourceKind {
    /// Manually entered or edited by a catalog administrator.
    Admin,
    /// Imported via reviewed Phase 1 candidate workflow.
    Phase1CandidateImport,
    /// Local `MusicBrainz` metadata source.
    MusicBrainz,
    /// Discogs metadata source.
    Discogs,
    /// Any other documented provenance source.
    Other,
}

impl EvidenceSourceKind {
    /// Wire / database token.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Admin => "admin",
            Self::Phase1CandidateImport => "phase1_candidate_import",
            Self::MusicBrainz => "musicbrainz",
            Self::Discogs => "discogs",
            Self::Other => "other",
        }
    }

    /// Parse a wire / database token.
    ///
    /// # Errors
    /// Returns an error string when `value` is not recognized.
    pub fn parse(value: &str) -> Result<Self, String> {
        match value.trim() {
            "admin" => Ok(Self::Admin),
            "phase1_candidate_import" => Ok(Self::Phase1CandidateImport),
            "musicbrainz" => Ok(Self::MusicBrainz),
            "discogs" => Ok(Self::Discogs),
            "other" => Ok(Self::Other),
            other => Err(format!(
                "unknown relationship evidence source_kind: {other}"
            )),
        }
    }
}

/// Optional partial calendar date (year, optional month, optional day).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PartialDate {
    /// Calendar year (1800..=2200).
    pub year: Option<i16>,
    /// Calendar month (1..=12); requires `year`.
    pub month: Option<i16>,
    /// Calendar day (`1..=days_in_month`); requires `month`.
    pub day: Option<i16>,
}

const fn is_leap_year(year: i16) -> bool {
    (year % 4 == 0 && year % 100 != 0) || (year % 400 == 0)
}

const fn days_in_month(year: i16, month: i16) -> i16 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if is_leap_year(year) {
                29
            } else {
                28
            }
        }
        _ => 0,
    }
}

impl PartialDate {
    /// Validate partial-date precision and calendar validity (including leap years).
    ///
    /// # Errors
    /// Returns an error string when precision or calendar bounds are invalid.
    pub fn validate(self, label: &str) -> Result<(), String> {
        match (self.year, self.month, self.day) {
            (None, None, None) => Ok(()),
            (None, Some(_), _) | (None, _, Some(_)) => {
                Err(format!("{label}: month/day require a year"))
            }
            (Some(y), None, Some(_)) => Err(format!("{label}: day requires a month (year={y})")),
            (Some(y), m, d) => {
                if !(1800..=2200).contains(&y) {
                    return Err(format!("{label}: year {y} out of range 1800..=2200"));
                }
                if let Some(month) = m {
                    if !(1..=12).contains(&month) {
                        return Err(format!("{label}: month {month} out of range 1..=12"));
                    }
                    if let Some(day) = d {
                        let max_day = days_in_month(y, month);
                        if !(1..=max_day).contains(&day) {
                            return Err(format!(
                                "{label}: invalid calendar date {y:04}-{month:02}-{day:02}"
                            ));
                        }
                    }
                }
                Ok(())
            }
        }
    }

    /// Validate that `start <= end` when both have known years.
    ///
    /// # Errors
    /// Returns an error string when `end` precedes `start`.
    pub fn validate_range(start: Self, end: Self) -> Result<(), String> {
        start.validate("start_date")?;
        end.validate("end_date")?;
        if let (Some(sy), Some(ey)) = (start.year, end.year) {
            let start_tuple = (sy, start.month.unwrap_or(1), start.day.unwrap_or(1));
            let end_tuple = (ey, end.month.unwrap_or(12), end.day.unwrap_or(31));
            if end_tuple < start_tuple {
                return Err("end_date must not precede start_date".to_owned());
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn leap_year_and_invalid_calendar_dates_are_validated() {
        assert!(
            PartialDate {
                year: Some(2000),
                month: Some(2),
                day: Some(29)
            }
            .validate("start")
            .is_ok()
        );
        assert!(
            PartialDate {
                year: Some(1900),
                month: Some(2),
                day: Some(29)
            }
            .validate("start")
            .is_err()
        );
        assert!(
            PartialDate {
                year: Some(2024),
                month: Some(4),
                day: Some(31)
            }
            .validate("start")
            .is_err()
        );
    }

    #[test]
    fn verification_merge_conflict_matrix_matches_adr_0063() {
        use VerificationStatus::{Rejected, Unverified, Verified};
        assert_eq!(Verified.reconcile_merge(Unverified), Ok(Verified));
        assert_eq!(Rejected.reconcile_merge(Unverified), Ok(Rejected));
        assert_eq!(Verified.reconcile_merge(Verified), Ok(Verified));
        assert_eq!(Rejected.reconcile_merge(Rejected), Ok(Rejected));
        assert!(Verified.reconcile_merge(Rejected).is_err());
        assert!(Rejected.reconcile_merge(Verified).is_err());
    }
}
