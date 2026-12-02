//! Release membership.
//!
//! A membership is one ordered occurrence of a canonical Track on a Release.
//! Position, disc, and "accepted addition beyond the original sequence" are
//! membership facts; none of them is Track identity. The same Track may appear
//! more than once on a Release at different positions, and it may appear on any
//! number of Releases without creating another Track or another audio asset.

use crate::ids::{MembershipId, ReleaseId, TrackId};
use crate::public_id::{PublicId, kind};
use crate::text::DisplayText;
use std::collections::HashSet;

/// Accepted maximum Track position inside a membership context.
pub const MAX_TRACK_NUMBER: u16 = 5_000;

/// Accepted maximum disc number. The design requires preserving disc context
/// without fixing a bound; 1,000 is a defensive ceiling far above real releases.
pub const MAX_DISC_NUMBER: u16 = 1_000;

/// A validated Track number (position) within a disc.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TrackNumber(u16);

/// Failure reasons for a Track number.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TrackNumberError {
    /// Zero is not a position.
    Zero,
    /// Negative or non-numeric source values are invalid.
    NotANumber {
        /// Bounded source text for diagnostics.
        input: String,
    },
    /// Above [`MAX_TRACK_NUMBER`].
    OutOfRange {
        /// The rejected value.
        raw: i64,
    },
    /// A `02/12`-style total was supplied but is itself invalid.
    InvalidTotal {
        /// The rejected total.
        raw: i64,
    },
}

impl core::fmt::Display for TrackNumberError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Zero => write!(formatter, "Track number 0 is not a valid position"),
            Self::NotANumber { input } => {
                write!(
                    formatter,
                    "Track number {input:?} is not a positive integer"
                )
            }
            Self::OutOfRange { raw } => write!(
                formatter,
                "Track number {raw} is outside the accepted range 1..={MAX_TRACK_NUMBER}"
            ),
            Self::InvalidTotal { raw } => {
                write!(formatter, "Track number total {raw} is not positive")
            }
        }
    }
}

impl core::error::Error for TrackNumberError {}

/// A parsed source Track number, keeping the optional total separate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ParsedTrackNumber {
    /// The position.
    pub number: TrackNumber,
    /// The declared total, when the source supplied `NN/TT`.
    pub total: Option<u16>,
}

impl TrackNumber {
    /// Validate a numeric position.
    ///
    /// # Errors
    /// Rejects zero and values above [`MAX_TRACK_NUMBER`].
    pub fn new(raw: u16) -> Result<Self, TrackNumberError> {
        if raw == 0 {
            return Err(TrackNumberError::Zero);
        }
        if raw > MAX_TRACK_NUMBER {
            return Err(TrackNumberError::OutOfRange {
                raw: i64::from(raw),
            });
        }
        Ok(Self(raw))
    }

    /// Validate a signed source integer without silent wrapping.
    ///
    /// # Errors
    /// Rejects zero, negatives and values above [`MAX_TRACK_NUMBER`].
    pub fn from_source(raw: i64) -> Result<Self, TrackNumberError> {
        if raw == 0 {
            return Err(TrackNumberError::Zero);
        }
        if raw < 0 || raw > i64::from(MAX_TRACK_NUMBER) {
            return Err(TrackNumberError::OutOfRange { raw });
        }
        Ok(Self(
            u16::try_from(raw).map_err(|_| TrackNumberError::OutOfRange { raw })?,
        ))
    }

    /// Parse a source string such as `7`, `02`, or `02/12`.
    ///
    /// The total is returned separately: it is source evidence, not the canonical
    /// position, and it must never replace or truncate the position.
    ///
    /// # Errors
    /// Rejects non-numeric, zero, negative, overflowing and out-of-range input.
    pub fn parse_source(input: &str) -> Result<ParsedTrackNumber, TrackNumberError> {
        let trimmed = input.trim();
        let (number_text, total_text) = match trimmed.split_once('/') {
            Some((number, total)) => (number.trim(), Some(total.trim())),
            None => (trimmed, None),
        };
        let bounded = |text: &str| -> String { text.chars().take(32).collect() };
        let number_raw = number_text
            .parse::<i64>()
            .map_err(|_| TrackNumberError::NotANumber {
                input: bounded(number_text),
            })?;
        let number = Self::from_source(number_raw)?;
        let total = match total_text {
            None => None,
            Some(total_text) => {
                let total_raw =
                    total_text
                        .parse::<i64>()
                        .map_err(|_| TrackNumberError::NotANumber {
                            input: bounded(total_text),
                        })?;
                if total_raw <= 0 || total_raw > i64::from(MAX_TRACK_NUMBER) {
                    return Err(TrackNumberError::InvalidTotal { raw: total_raw });
                }
                Some(
                    u16::try_from(total_raw)
                        .map_err(|_| TrackNumberError::InvalidTotal { raw: total_raw })?,
                )
            }
        };
        Ok(ParsedTrackNumber { number, total })
    }

    /// The raw position.
    #[must_use]
    pub fn get(self) -> u16 {
        self.0
    }
}

/// A validated disc number.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DiscNumber(u16);

impl DiscNumber {
    /// The implicit disc of a single-disc release.
    #[must_use]
    pub fn single() -> Self {
        Self(1)
    }

    /// Validate a disc number.
    ///
    /// # Errors
    /// Rejects zero and values above [`MAX_DISC_NUMBER`].
    pub fn new(raw: u16) -> Result<Self, String> {
        if raw == 0 || raw > MAX_DISC_NUMBER {
            return Err(format!(
                "disc number must be 1..={MAX_DISC_NUMBER}, got {raw}"
            ));
        }
        Ok(Self(raw))
    }

    /// The raw value.
    #[must_use]
    pub fn get(self) -> u16 {
        self.0
    }
}

/// One ordered occurrence of a Track on a Release.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleaseMembership {
    id: MembershipId,
    public_id: PublicId<kind::Membership>,
    release_id: ReleaseId,
    track_id: TrackId,
    disc: DiscNumber,
    position: TrackNumber,
    is_addition: bool,
    display_title: Option<DisplayText>,
}

/// The stored identity of one membership occurrence.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MembershipIdentity {
    /// Membership key.
    pub id: MembershipId,
    /// Opaque occurrence identifier. A client can refer to one appearance of a
    /// shared Track without confusing it with the Track or the Release.
    pub public_id: PublicId<kind::Membership>,
}

/// Where and how a Track appears on a Release.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MembershipPlacement {
    /// Containing Release.
    pub release_id: ReleaseId,
    /// Referenced canonical Track.
    pub track_id: TrackId,
    /// Disc context.
    pub disc: DiscNumber,
    /// Position within the disc.
    pub position: TrackNumber,
    /// Whether this item is an accepted addition beyond the original sequence.
    pub is_addition: bool,
    /// Justified contextual title override.
    pub display_title: Option<DisplayText>,
}

impl ReleaseMembership {
    /// Construct a membership from its identity and placement.
    #[must_use]
    pub fn new(identity: MembershipIdentity, placement: MembershipPlacement) -> Self {
        Self {
            id: identity.id,
            public_id: identity.public_id,
            release_id: placement.release_id,
            track_id: placement.track_id,
            disc: placement.disc,
            position: placement.position,
            is_addition: placement.is_addition,
            display_title: placement.display_title,
        }
    }

    /// Membership key.
    #[must_use]
    pub fn id(&self) -> MembershipId {
        self.id
    }

    /// Membership occurrence identifier.
    #[must_use]
    pub fn public_id(&self) -> PublicId<kind::Membership> {
        self.public_id
    }

    /// Containing Release.
    #[must_use]
    pub fn release_id(&self) -> ReleaseId {
        self.release_id
    }

    /// Referenced canonical Track.
    #[must_use]
    pub fn track_id(&self) -> TrackId {
        self.track_id
    }

    /// Disc context.
    #[must_use]
    pub fn disc(&self) -> DiscNumber {
        self.disc
    }

    /// Position within the disc.
    #[must_use]
    pub fn position(&self) -> TrackNumber {
        self.position
    }

    /// Whether this item was accepted beyond the original sequence.
    #[must_use]
    pub fn is_addition(&self) -> bool {
        self.is_addition
    }

    /// Justified contextual title override.
    #[must_use]
    pub fn display_title(&self) -> Option<&DisplayText> {
        self.display_title.as_ref()
    }
}

/// Failure reasons for an ordered membership set.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MembershipOrderError {
    /// Two memberships claim the same disc and position.
    DuplicatePosition {
        /// The contested disc.
        disc: u16,
        /// The contested position.
        position: u16,
    },
}

impl core::fmt::Display for MembershipOrderError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::DuplicatePosition { disc, position } => write!(
                formatter,
                "two memberships occupy disc {disc} position {position}"
            ),
        }
    }
}

impl core::error::Error for MembershipOrderError {}

/// Validate an ordered membership set for one Release.
///
/// Repeating the same Track at different positions is valid; occupying one
/// position twice is not, because the Release would have no defined order there.
///
/// # Errors
/// Returns [`MembershipOrderError::DuplicatePosition`] for a contested slot.
pub fn validate_membership_order(
    memberships: &[ReleaseMembership],
) -> Result<(), MembershipOrderError> {
    let mut slots = HashSet::with_capacity(memberships.len());
    for membership in memberships {
        if !slots.insert((membership.disc, membership.position)) {
            return Err(MembershipOrderError::DuplicatePosition {
                disc: membership.disc.get(),
                position: membership.position.get(),
            });
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn number(raw: u16) -> TrackNumber {
        TrackNumber::new(raw).expect("valid position")
    }

    fn membership(track: i64, position: u16) -> ReleaseMembership {
        ReleaseMembership::new(
            MembershipIdentity {
                id: MembershipId::new(1).expect("key"),
                public_id: PublicId::generate(),
            },
            MembershipPlacement {
                release_id: ReleaseId::new(3).expect("key"),
                track_id: TrackId::new(track).expect("key"),
                disc: DiscNumber::single(),
                position: number(position),
                is_addition: false,
                display_title: None,
            },
        )
    }

    #[test]
    fn track_number_bounds_follow_the_product_requirement() {
        assert!(TrackNumber::new(1).is_ok());
        assert!(TrackNumber::new(MAX_TRACK_NUMBER).is_ok());
        assert_eq!(TrackNumber::new(0), Err(TrackNumberError::Zero));
        assert_eq!(
            TrackNumber::new(MAX_TRACK_NUMBER + 1),
            Err(TrackNumberError::OutOfRange { raw: 5001 })
        );
        assert!(TrackNumber::from_source(-1).is_err());
        assert!(TrackNumber::from_source(i64::MAX).is_err());
    }

    #[test]
    fn source_number_parsing_keeps_position_and_total_separate() {
        let parsed = TrackNumber::parse_source("02/12").expect("valid");
        assert_eq!(parsed.number.get(), 2);
        assert_eq!(parsed.total, Some(12));

        assert_eq!(TrackNumber::parse_source("0"), Err(TrackNumberError::Zero));
        assert!(TrackNumber::parse_source("abc").is_err());
        assert!(TrackNumber::parse_source("2/0").is_err());
    }

    #[test]
    fn same_track_at_two_positions_is_valid() {
        let memberships = vec![membership(9, 1), membership(9, 2)];
        assert!(validate_membership_order(&memberships).is_ok());
    }

    #[test]
    fn duplicate_position_is_rejected() {
        let memberships = vec![membership(9, 4), membership(10, 4)];
        assert_eq!(
            validate_membership_order(&memberships),
            Err(MembershipOrderError::DuplicatePosition {
                disc: 1,
                position: 4
            })
        );
    }
}
