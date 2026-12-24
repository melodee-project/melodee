//! Canonical Release identity.
//!
//! A Release is the listener-facing collection: it has exactly one main Artist,
//! a title, an original year where known, a kind (real or virtual) and a
//! classification. It does not model commercial editions, and it never exists
//! without a resolved main attribution — unresolved attribution stays in
//! ingestion staging until an editor or deterministic evidence resolves it.

use crate::ids::{ArtistId, ReleaseId};
use crate::public_id::{PublicId, kind};
use crate::text::{DisplayText, SearchKey, TextError, search_key};

/// Earliest plausible publication year accepted by the schema (sound recording).
pub const EARLIEST_RELEASE_YEAR: u16 = 1877;

/// Latest year the schema will store. Admission applies the stricter
/// "current year + 1" window; the schema bound only stops nonsense values such as
/// `3934` from being persisted by a defect elsewhere.
pub const LATEST_SCHEMA_YEAR: u16 = 2200;

/// Whether a Release is the underlying original collection or assembled material.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ReleaseKind {
    /// A real collection, including accepted reissue/delta amalgamation.
    Real,
    /// A collection assembled from Tracks that belong elsewhere, plus exclusives.
    Virtual,
}

impl ReleaseKind {
    /// Schema/log spelling.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Real => "real",
            Self::Virtual => "virtual",
        }
    }
}

/// Independent classification dimension; it is not the same question as kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ReleaseClassification {
    /// A studio collection.
    Studio,
    /// An extended play (EP).
    Ep,
    /// A single (including maxi-singles).
    Single,
    /// A live recording.
    Live,
    /// A compilation.
    Compilation,
    /// A remix collection.
    Remix,
    /// A soundtrack.
    Soundtrack,
    /// An original cast recording.
    OriginalCast,
    /// A classical release.
    Classical,
    /// Spoken word or other non-musical content, which is a valid Track/Release.
    SpokenWord,
    /// Another controlled classification requiring editorial choice.
    Other,
}

impl ReleaseClassification {
    /// Schema/log spelling.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Studio => "studio",
            Self::Ep => "ep",
            Self::Single => "single",
            Self::Live => "live",
            Self::Compilation => "compilation",
            Self::Remix => "remix",
            Self::Soundtrack => "soundtrack",
            Self::OriginalCast => "original_cast",
            Self::Classical => "classical",
            Self::SpokenWord => "spoken_word",
            Self::Other => "other",
        }
    }

    /// Every classification, for registry parity tests.
    #[must_use]
    pub fn all() -> &'static [Self] {
        &[
            Self::Studio,
            Self::Ep,
            Self::Single,
            Self::Live,
            Self::Compilation,
            Self::Remix,
            Self::Soundtrack,
            Self::OriginalCast,
            Self::Classical,
            Self::SpokenWord,
            Self::Other,
        ]
    }
}

/// How precisely the original date is known.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum YearPrecision {
    /// Only the year is known (the common case).
    Year,
    /// Year and month are known.
    Month,
    /// Year, month and day are known.
    Day,
}

impl YearPrecision {
    /// Schema/log spelling.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Year => "year",
            Self::Month => "month",
            Self::Day => "day",
        }
    }
}

/// A validated original publication year with its known precision.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ReleaseYear {
    year: u16,
    precision: YearPrecision,
    month: Option<u8>,
    day: Option<u8>,
}

/// Failure reasons for a Release year.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReleaseYearError {
    /// Outside the accepted plausibility window.
    Implausible {
        /// The rejected year.
        year: u16,
        /// The accepted maximum for this admission.
        max: u16,
    },
    /// Month/day supplied without the matching precision, or absent when needed.
    PrecisionMismatch {
        /// The declared precision.
        precision: YearPrecision,
    },
    /// Month outside 1..=12.
    MonthOutOfRange {
        /// The rejected month.
        month: u8,
    },
    /// Day outside 1..=31.
    DayOutOfRange {
        /// The rejected day.
        day: u8,
    },
}

impl core::fmt::Display for ReleaseYearError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Implausible { year, max } => write!(
                formatter,
                "release year {year} is outside the accepted window {EARLIEST_RELEASE_YEAR}..={max}"
            ),
            Self::PrecisionMismatch { precision } => write!(
                formatter,
                "release date parts do not match the declared {precision} precision",
                precision = precision.as_str()
            ),
            Self::MonthOutOfRange { month } => write!(formatter, "month {month} is out of range"),
            Self::DayOutOfRange { day } => write!(formatter, "day {day} is out of range"),
        }
    }
}

impl core::error::Error for ReleaseYearError {}

impl ReleaseYear {
    /// Validate a year-only date.
    ///
    /// `current_year` is supplied by the caller (the domain has no clock
    /// dependency); admission accepts up to `current_year + 1`.
    ///
    /// # Errors
    /// Rejects implausible years.
    pub fn year_only(year: u16, current_year: u16) -> Result<Self, ReleaseYearError> {
        Self::new(year, YearPrecision::Year, None, None, current_year)
    }

    /// Validate a date with declared precision.
    ///
    /// # Errors
    /// Rejects implausible years and date parts that contradict the precision.
    pub fn new(
        year: u16,
        precision: YearPrecision,
        month: Option<u8>,
        day: Option<u8>,
        current_year: u16,
    ) -> Result<Self, ReleaseYearError> {
        let max = current_year.saturating_add(1);
        if year < EARLIEST_RELEASE_YEAR || year > max {
            return Err(ReleaseYearError::Implausible { year, max });
        }
        let month_valid = month.is_some_and(|value| (1..=12).contains(&value));
        if month.is_some() && !month_valid {
            return Err(ReleaseYearError::MonthOutOfRange {
                month: month.unwrap_or_default(),
            });
        }
        if day.is_some_and(|value| !(1..=31).contains(&value)) {
            return Err(ReleaseYearError::DayOutOfRange {
                day: day.unwrap_or_default(),
            });
        }
        let parts_match = match precision {
            YearPrecision::Year => month.is_none() && day.is_none(),
            YearPrecision::Month => month.is_some() && day.is_none(),
            YearPrecision::Day => month.is_some() && day.is_some(),
        };
        if !parts_match {
            return Err(ReleaseYearError::PrecisionMismatch { precision });
        }
        Ok(Self {
            year,
            precision,
            month,
            day,
        })
    }

    /// The year.
    #[must_use]
    pub fn year(self) -> u16 {
        self.year
    }

    /// The declared precision.
    #[must_use]
    pub fn precision(self) -> YearPrecision {
        self.precision
    }

    /// The month, when known.
    #[must_use]
    pub fn month(self) -> Option<u8> {
        self.month
    }

    /// The day, when known.
    #[must_use]
    pub fn day(self) -> Option<u8> {
        self.day
    }
}

/// The single required main Artist of a Release.
///
/// A newtype rather than a list: the "exactly one" rule is structural, so no
/// code path can add a second main attribution by appending to a collection.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct MainArtistId(ArtistId);

impl MainArtistId {
    /// Wrap an Artist key as the main Release Artist.
    #[must_use]
    pub fn new(artist_id: ArtistId) -> Self {
        Self(artist_id)
    }

    /// The underlying Artist key.
    #[must_use]
    pub fn artist_id(self) -> ArtistId {
        self.0
    }
}

/// How a Release is attributed in presentation terms.
///
/// `VariousArtists` is a rendering of [`MainArtistId`] pointing at the reserved
/// system Artist; it is not a second nullable attribution path.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReleaseAttribution {
    /// A single (or meaningfully named) Artist.
    Artist(MainArtistId),
    /// The reserved Various Artists system identity for confirmed collections.
    VariousArtists,
}

impl ReleaseAttribution {
    /// The reserved public ID of the Various Artists identity.
    #[must_use]
    pub fn various_artists_public_id() -> PublicId<kind::Artist> {
        crate::artist::Artist::reserved_various_artists().public_id()
    }
}

/// Construction failures for a Release.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReleaseError {
    /// The title is not publishable text.
    Title(TextError),
    /// The title has no usable search key.
    UnusableTitleKey,
    /// The year or date parts are invalid.
    Year(ReleaseYearError),
}

impl core::fmt::Display for ReleaseError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Title(error) => write!(formatter, "invalid Release title: {error}"),
            Self::UnusableTitleKey => {
                formatter.write_str("Release title produces no usable normalized search key")
            }
            Self::Year(error) => write!(formatter, "invalid Release year: {error}"),
        }
    }
}

impl core::error::Error for ReleaseError {}

/// Construction failures for a Release alias.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReleaseAliasError {
    /// The alias is not publishable text.
    Name(TextError),
    /// The alias has no usable search key.
    UnusableNameKey,
    /// The scope assertion is blank.
    BlankScope,
    /// The scope exceeds the stored bound.
    ScopeTooLong,
}

impl core::fmt::Display for ReleaseAliasError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Name(error) => write!(formatter, "invalid Release alias: {error}"),
            Self::UnusableNameKey => {
                formatter.write_str("Release alias produces no usable normalized search key")
            }
            Self::BlankScope => formatter.write_str("Release alias scope must not be blank"),
            Self::ScopeTooLong => {
                formatter.write_str("Release alias scope must be at most 200 characters")
            }
        }
    }
}

impl core::error::Error for ReleaseAliasError {}

/// An alternate name for the same canonical Release.
///
/// Scope is part of the key. A Release alias is discovery metadata only: it
/// never resolves, merges or renames canonical catalog identities.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleaseAlias {
    release_id: ReleaseId,
    name: DisplayText,
    name_key: SearchKey,
    scope: String,
}

impl ReleaseAlias {
    /// Construct an alias for a Release.
    ///
    /// # Errors
    /// Rejects invalid alias text, an unusable key, and a blank scope.
    pub fn new(release_id: ReleaseId, name: &str, scope: &str) -> Result<Self, ReleaseAliasError> {
        let name = DisplayText::parse(name).map_err(ReleaseAliasError::Name)?;
        let name_key = search_key(name.as_str()).ok_or(ReleaseAliasError::UnusableNameKey)?;
        let scope = scope.trim();
        if scope.is_empty() {
            return Err(ReleaseAliasError::BlankScope);
        }
        if scope.chars().count() > 200 {
            return Err(ReleaseAliasError::ScopeTooLong);
        }
        Ok(Self {
            release_id,
            name,
            name_key,
            scope: scope.to_owned(),
        })
    }

    /// Owning Release internal key.
    #[must_use]
    pub fn release_id(&self) -> ReleaseId {
        self.release_id
    }

    /// Alias display text.
    #[must_use]
    pub fn name(&self) -> &DisplayText {
        &self.name
    }

    /// Alias lookup key.
    #[must_use]
    pub fn name_key(&self) -> &SearchKey {
        &self.name_key
    }

    /// Scope in which the alias is asserted.
    #[must_use]
    pub fn scope(&self) -> &str {
        &self.scope
    }
}

/// A canonical Release.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Release {
    id: ReleaseId,
    public_id: PublicId<kind::Release>,
    title: DisplayText,
    title_key: SearchKey,
    kind: ReleaseKind,
    classification: ReleaseClassification,
    main_artist: MainArtistId,
    year: ReleaseYear,
}

impl Release {
    /// Construct a Release from validated parts.
    ///
    /// # Errors
    /// Rejects invalid titles or years. There is no constructor without a main
    /// Artist.
    pub fn new(
        id: ReleaseId,
        public_id: PublicId<kind::Release>,
        title: &str,
        kind: ReleaseKind,
        classification: ReleaseClassification,
        main_artist: MainArtistId,
        year: ReleaseYear,
    ) -> Result<Self, ReleaseError> {
        let title = DisplayText::parse(title).map_err(ReleaseError::Title)?;
        let title_key = search_key(title.as_str()).ok_or(ReleaseError::UnusableTitleKey)?;
        Ok(Self {
            id,
            public_id,
            title,
            title_key,
            kind,
            classification,
            main_artist,
            year,
        })
    }

    /// Internal key.
    #[must_use]
    pub fn id(&self) -> ReleaseId {
        self.id
    }

    /// Stable public identifier.
    #[must_use]
    pub fn public_id(&self) -> PublicId<kind::Release> {
        self.public_id
    }

    /// Display title.
    #[must_use]
    pub fn title(&self) -> &DisplayText {
        &self.title
    }

    /// Non-unique lookup key.
    #[must_use]
    pub fn title_key(&self) -> &SearchKey {
        &self.title_key
    }

    /// Real or virtual.
    #[must_use]
    pub fn kind(&self) -> ReleaseKind {
        self.kind
    }

    /// Independent classification.
    #[must_use]
    pub fn classification(&self) -> ReleaseClassification {
        self.classification
    }

    /// The single main Artist.
    #[must_use]
    pub fn main_artist(&self) -> MainArtistId {
        self.main_artist
    }

    /// Original publication year.
    #[must_use]
    pub fn year(&self) -> ReleaseYear {
        self.year
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn year(raw: u16, current: u16) -> ReleaseYear {
        ReleaseYear::year_only(raw, current).expect("valid year")
    }

    #[test]
    fn year_window_rejects_zero_3934_and_far_future() {
        assert_eq!(
            ReleaseYear::year_only(0, 2026),
            Err(ReleaseYearError::Implausible { year: 0, max: 2027 })
        );
        assert!(ReleaseYear::year_only(1877, 2026).is_ok());
        assert!(ReleaseYear::year_only(2027, 2026).is_ok());
        assert!(ReleaseYear::year_only(2028, 2026).is_err());
        assert!(ReleaseYear::year_only(3934, 2026).is_err());
    }

    #[test]
    fn precision_must_match_supplied_parts() {
        assert_eq!(
            ReleaseYear::new(1997, YearPrecision::Month, None, None, 2026),
            Err(ReleaseYearError::PrecisionMismatch {
                precision: YearPrecision::Month
            })
        );
        assert_eq!(
            ReleaseYear::new(1997, YearPrecision::Year, Some(5), None, 2026),
            Err(ReleaseYearError::PrecisionMismatch {
                precision: YearPrecision::Year
            })
        );
        let dated = ReleaseYear::new(1997, YearPrecision::Day, Some(5), Some(21), 2026)
            .expect("valid date");
        assert_eq!(dated.day(), Some(21));
    }

    #[test]
    fn multi_artist_release_has_one_main_artist_value() {
        let main = MainArtistId::new(ArtistId::new(1).expect("key"));
        let release = Release::new(
            ReleaseId::new(10).expect("key"),
            PublicId::generate(),
            "Greatest Hits",
            ReleaseKind::Virtual,
            ReleaseClassification::Compilation,
            main,
            year(2026, 2026),
        );
        let release = release.expect("valid release");
        assert_eq!(release.main_artist(), main);
        assert_eq!(release.kind(), ReleaseKind::Virtual);
    }

    #[test]
    fn classifications_are_a_separate_dimension() {
        let kinds = [ReleaseKind::Real.as_str(), ReleaseKind::Virtual.as_str()];
        assert_eq!(kinds, ["real", "virtual"]);
        for classification in ReleaseClassification::all() {
            assert_ne!(classification.as_str(), "");
        }
    }
}
