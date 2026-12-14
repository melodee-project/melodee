//! Structured Artist credits.
//!
//! A credit binds an Artist to a Track or Release with a controlled role and a
//! presentation order. Billing strings stay as evidence on the credit; they never
//! become an Artist. Multiple primary Track Artists are valid; that does not give
//! a Release a second main Artist (see [`crate::release`]).

use crate::ids::ArtistId;
use crate::text::DisplayText;
use std::collections::HashSet;

/// What an Artist did.
///
/// `MainArtist` is deliberately absent: the main Release Artist is a required
/// column on the Release, not a credit role, so a Release cannot acquire a second
/// main attribution through the credit table.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum CreditRole {
    /// Performs the Track as a primary artist.
    PrimaryArtist,
    /// Performs on the Track as a featured artist.
    FeaturedArtist,
    /// Composed the work.
    Composer,
    /// Wrote the lyrics.
    Lyricist,
    /// Arranged the work.
    Arranger,
    /// Conducted the performance.
    Conductor,
    /// The credited orchestra.
    Orchestra,
    /// The credited ensemble.
    Ensemble,
    /// A featured soloist.
    Soloist,
    /// Narrated the Track.
    Narrator,
    /// Produced the recording.
    Producer,
    /// Remixed the recording.
    Remixer,
    /// Another controlled role that is not a main or performance attribution.
    Other,
}

impl CreditRole {
    /// Schema/log spelling.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::PrimaryArtist => "primary_artist",
            Self::FeaturedArtist => "featured_artist",
            Self::Composer => "composer",
            Self::Lyricist => "lyricist",
            Self::Arranger => "arranger",
            Self::Conductor => "conductor",
            Self::Orchestra => "orchestra",
            Self::Ensemble => "ensemble",
            Self::Soloist => "soloist",
            Self::Narrator => "narrator",
            Self::Producer => "producer",
            Self::Remixer => "remixer",
            Self::Other => "other",
        }
    }

    /// Whether the role is a performance attribution a listener searches by.
    ///
    /// The accepted product rule includes primary and featured performance.
    /// Composer/producer-only credits remain distinguishable and are not treated
    /// as performance by default (search-inclusion policy is a later product
    /// decision, not an inference made here).
    #[must_use]
    pub fn is_performance(self) -> bool {
        matches!(self, Self::PrimaryArtist | Self::FeaturedArtist)
    }

    /// Every role, for schema/registry parity tests.
    #[must_use]
    pub fn all() -> &'static [Self] {
        &[
            Self::PrimaryArtist,
            Self::FeaturedArtist,
            Self::Composer,
            Self::Lyricist,
            Self::Arranger,
            Self::Conductor,
            Self::Orchestra,
            Self::Ensemble,
            Self::Soloist,
            Self::Narrator,
            Self::Producer,
            Self::Remixer,
            Self::Other,
        ]
    }
}

/// A presentation position within one role for one Track.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CreditPosition(u16);

/// The accepted upper bound for credit positions, matching the schema check.
pub const MAX_CREDIT_POSITION: u16 = 1_000;

impl CreditPosition {
    /// Construct a credit position.
    ///
    /// # Errors
    /// Rejects zero and values above [`MAX_CREDIT_POSITION`].
    pub fn new(raw: u16) -> Result<Self, String> {
        if raw == 0 || raw > MAX_CREDIT_POSITION {
            return Err(format!(
                "credit position must be 1..={MAX_CREDIT_POSITION}, got {raw}"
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

/// One Artist participation on a Track.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrackCredit {
    artist_id: ArtistId,
    role: CreditRole,
    position: CreditPosition,
    billing: Option<DisplayText>,
}

impl TrackCredit {
    /// Construct a credit.
    ///
    /// `billing` preserves the source presentation ("Elton John ft. Dua Lipa")
    /// as evidence on the relationship; it never creates an Artist.
    #[must_use]
    pub fn new(
        artist_id: ArtistId,
        role: CreditRole,
        position: CreditPosition,
        billing: Option<DisplayText>,
    ) -> Self {
        Self {
            artist_id,
            role,
            position,
            billing,
        }
    }

    /// The credited Artist.
    #[must_use]
    pub fn artist_id(&self) -> ArtistId {
        self.artist_id
    }

    /// The credited role.
    #[must_use]
    pub fn role(&self) -> CreditRole {
        self.role
    }

    /// Presentation order inside the role.
    #[must_use]
    pub fn position(&self) -> CreditPosition {
        self.position
    }

    /// Source billing text, if the source supplied any.
    #[must_use]
    pub fn billing(&self) -> Option<&DisplayText> {
        self.billing.as_ref()
    }
}

/// Failure reasons for a credit set.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CreditSetError {
    /// Two credits claim the same role and position.
    DuplicatePosition {
        /// The contested role.
        role: CreditRole,
        /// The contested position.
        position: u16,
    },
    /// The same Artist is credited twice in the same role.
    DuplicateArtistRole {
        /// The duplicated Artist key.
        artist_id: ArtistId,
        /// The duplicated role.
        role: CreditRole,
    },
}

impl core::fmt::Display for CreditSetError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::DuplicatePosition { role, position } => write!(
                formatter,
                "two credits use role {role} at position {position}",
                role = role.as_str()
            ),
            Self::DuplicateArtistRole { artist_id, role } => write!(
                formatter,
                "Artist {} is credited twice as {role}",
                artist_id.raw(),
                role = role.as_str()
            ),
        }
    }
}

impl core::error::Error for CreditSetError {}

/// The ordered credit set of one Track.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrackCredits(Vec<TrackCredit>);

impl TrackCredits {
    /// Validate a credit set.
    ///
    /// # Errors
    /// Rejects duplicate presentation slots and duplicate Artist/role pairs.
    /// An empty set is structurally allowed here: "at least one accepted Artist
    /// Credit" is an admission rule applied before publication, not a storage
    /// constraint, because unresolved ingestion rows may exist.
    pub fn new(credits: Vec<TrackCredit>) -> Result<Self, CreditSetError> {
        let mut slots = HashSet::with_capacity(credits.len());
        let mut pairs = HashSet::with_capacity(credits.len());
        for credit in &credits {
            if !slots.insert((credit.role, credit.position)) {
                return Err(CreditSetError::DuplicatePosition {
                    role: credit.role,
                    position: credit.position.get(),
                });
            }
            if !pairs.insert((credit.artist_id, credit.role)) {
                return Err(CreditSetError::DuplicateArtistRole {
                    artist_id: credit.artist_id,
                    role: credit.role,
                });
            }
        }
        Ok(Self(credits))
    }

    /// The credits in storage order.
    #[must_use]
    pub fn as_slice(&self) -> &[TrackCredit] {
        &self.0
    }

    /// Whether any performance credit exists.
    #[must_use]
    pub fn has_performance_credit(&self) -> bool {
        self.0.iter().any(|credit| credit.role.is_performance())
    }

    /// Distinct Artists with a performance credit, in presentation order.
    #[must_use]
    pub fn performance_artist_ids(&self) -> Vec<ArtistId> {
        let mut seen = HashSet::new();
        let mut ordered: Vec<(CreditRole, CreditPosition, ArtistId)> = self
            .0
            .iter()
            .filter(|credit| credit.role.is_performance())
            .map(|credit| (credit.role, credit.position, credit.artist_id))
            .collect();
        ordered.sort();
        let mut artists = Vec::new();
        for (_, _, artist_id) in ordered {
            if seen.insert(artist_id) {
                artists.push(artist_id);
            }
        }
        artists
    }
}

/// A source billing string split conservatively into performance parts.
///
/// Only explicit featured markers (`feat.`, `feat`, `ft.`, `featuring`) split a
/// billing. Delimiters such as `&`, `and`, `/` and `,` are **not** split points:
/// `AC/DC`, `Earth, Wind & Fire` and `Simon & Garfunkel` are genuine names, and a
/// blind delimiter split would manufacture composite Artists (architecture 04 §5,
/// acceptance A02). A joint billing without a featured marker stays one candidate
/// Artist and the original billing is preserved as evidence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BillingParts {
    /// The primary billing text before any featured marker (at most one part).
    pub primary: Option<String>,
    /// Featured billing parts after a marker, in source order.
    pub featured: Vec<String>,
}

impl BillingParts {
    /// Whether the billing contains an explicit featured marker.
    #[must_use]
    pub fn has_featured_marker(&self) -> bool {
        !self.featured.is_empty()
    }
}

const FEATURED_MARKERS: [&str; 4] = ["featuring", "feat.", "feat", "ft."];

/// A trailing parenthesized or dash feature clause split out of a Track title.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TitleFeatureParts {
    /// Title with the trailing feature clause removed.
    pub title: String,
    /// Featured Artist names extracted from the clause.
    pub featured: Vec<String>,
}

/// Split an explicit trailing feature clause out of a Track title.
///
/// Only a suffix is considered. The marker must begin a clause inside a trailing
/// parenthesis/bracket or follow a separator; a marker elsewhere in the title is
/// evidence about the title, not something to edit. A missing closing delimiter
/// is accepted when the clause still reaches the end of the title. Bracket
/// content, additional annotations and delimiters inside the feature names are
/// refused rather than guessed at.
#[must_use]
pub fn parse_title_features(title: &str) -> Option<TitleFeatureParts> {
    let trimmed = title.trim();
    if trimmed.is_empty() {
        return None;
    }
    let lower = trimmed.to_ascii_lowercase();
    let mut found: Option<(usize, usize)> = None;
    for candidate in FEATURED_MARKERS {
        let mut offset = 0;
        while let Some(relative) = lower[offset..].find(candidate) {
            let index = offset + relative;
            let end = index + candidate.len();
            let before = lower[..index].chars().next_back();
            let after = lower[end..].chars().next();
            let left_ok =
                before.is_none_or(|value| value.is_whitespace() || value == '(' || value == '[');
            let right_ok = after.is_none_or(char::is_whitespace);
            if left_ok && right_ok && found.is_none_or(|(first, _)| index < first) {
                found = Some((index, end));
            }
            offset = end;
        }
    }
    let (marker_start, marker_end) = found?;
    let prefix = trimmed[..marker_start].trim_end();
    let feature_text = trimmed[marker_end..].trim();
    if feature_text.is_empty() {
        return None;
    }

    let mut base = prefix;
    let (base_after_open, close) = if let Some(rest) = prefix.strip_suffix('(') {
        (Some(rest.trim_end()), Some(')'))
    } else if let Some(rest) = prefix.strip_suffix('[') {
        (Some(rest.trim_end()), Some(']'))
    } else {
        (None, None)
    };
    if let Some(rest) = base_after_open {
        base = rest;
    }
    let enclosed = close.is_some();
    let mut feature_content = feature_text;
    if let Some(close) = close {
        if feature_content.ends_with(close) {
            feature_content =
                feature_content[..feature_content.len() - close.len_utf8()].trim_end();
        } else if feature_content.contains(close) {
            return None;
        }
    }
    if feature_content.contains(['(', '[']) {
        return None;
    }
    if close.is_none() && feature_content.contains([')', ']']) {
        return None;
    }
    if !enclosed {
        base = base.trim_end_matches('-').trim_end();
    }
    let base = base.trim_end_matches(',').trim_end();
    if base.is_empty() || feature_content.is_empty() {
        return None;
    }
    let featured = split_feature_names(feature_content);
    if featured.is_empty() {
        return None;
    }
    Some(TitleFeatureParts {
        title: base.to_owned(),
        featured,
    })
}

/// Split featured text without manufacturing names from commas and slashes.
fn split_feature_names(text: &str) -> Vec<String> {
    text.split(" & ")
        .flat_map(|part| part.split(" and "))
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .map(ToOwned::to_owned)
        .collect()
}

/// Split a billing string on explicit featured markers only.
///
/// Matching is case-insensitive and requires a word boundary before and after the
/// marker, so `Fitz` or `feature` are not treated as `ft.`/`feat`.
#[must_use]
pub fn parse_billing(billing: &str) -> BillingParts {
    let trimmed = billing.trim();
    if trimmed.is_empty() {
        return BillingParts {
            primary: None,
            featured: Vec::new(),
        };
    }
    if let Some(parts) = parse_title_features(trimmed) {
        return BillingParts {
            primary: Some(parts.title),
            featured: parts.featured,
        };
    }
    let lower = trimmed.to_lowercase();
    let mut marker: Option<(usize, usize)> = None;
    for candidate in FEATURED_MARKERS {
        if let Some(index) = find_bounded(&lower, candidate) {
            marker = Some(match marker {
                Some((start, _)) if start <= index => (start, marker.unwrap().1),
                Some((start, _)) => (index, start),
                None => (index, index + candidate.len()),
            });
        }
    }
    let Some((start, end)) = marker else {
        return BillingParts {
            primary: Some(trimmed.to_owned()),
            featured: Vec::new(),
        };
    };
    let primary = trimmed[..start].trim().trim_end_matches(',').trim();
    let featured_text = trimmed[end..].trim();
    let featured: Vec<String> = if featured_text.is_empty() {
        Vec::new()
    } else {
        split_feature_names(featured_text)
    };
    BillingParts {
        primary: (!primary.is_empty()).then(|| primary.to_owned()),
        featured,
    }
}

fn find_bounded(haystack: &str, needle: &str) -> Option<usize> {
    let mut offset = 0;
    while let Some(relative) = haystack[offset..].find(needle) {
        let index = offset + relative;
        let before = haystack[..index].chars().next_back();
        let after = haystack[index + needle.len()..].chars().next();
        let left_ok = before.is_none_or(char::is_whitespace);
        let right_ok = after.is_none_or(char::is_whitespace);
        if left_ok && right_ok {
            return Some(index);
        }
        offset = index + needle.len();
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn artist(raw: i64) -> ArtistId {
        ArtistId::new(raw).expect("positive key")
    }

    fn position(raw: u16) -> CreditPosition {
        CreditPosition::new(raw).expect("valid position")
    }

    #[test]
    fn roles_round_trip_through_schema_spelling() {
        for role in CreditRole::all() {
            assert_ne!(role.as_str(), "");
        }
        assert!(CreditRole::PrimaryArtist.is_performance());
        assert!(CreditRole::FeaturedArtist.is_performance());
        assert!(!CreditRole::Composer.is_performance());
        assert!(!CreditRole::Producer.is_performance());
    }

    #[test]
    fn credit_positions_are_bounded() {
        assert!(CreditPosition::new(1).is_ok());
        assert!(CreditPosition::new(MAX_CREDIT_POSITION).is_ok());
        assert!(CreditPosition::new(0).is_err());
        assert!(CreditPosition::new(MAX_CREDIT_POSITION + 1).is_err());
    }

    #[test]
    fn duplicate_slots_and_artist_roles_are_rejected() {
        let credits = vec![
            TrackCredit::new(artist(1), CreditRole::PrimaryArtist, position(1), None),
            TrackCredit::new(artist(2), CreditRole::PrimaryArtist, position(1), None),
        ];
        assert_eq!(
            TrackCredits::new(credits),
            Err(CreditSetError::DuplicatePosition {
                role: CreditRole::PrimaryArtist,
                position: 1
            })
        );

        let credits = vec![
            TrackCredit::new(artist(1), CreditRole::FeaturedArtist, position(1), None),
            TrackCredit::new(artist(1), CreditRole::FeaturedArtist, position(2), None),
        ];
        assert_eq!(
            TrackCredits::new(credits),
            Err(CreditSetError::DuplicateArtistRole {
                artist_id: artist(1),
                role: CreditRole::FeaturedArtist
            })
        );
    }

    #[test]
    fn joint_credit_keeps_two_artists_and_source_billing() {
        let billing = DisplayText::parse("Elton John ft. Dua Lipa").expect("billing");
        let credits = TrackCredits::new(vec![
            TrackCredit::new(
                artist(1),
                CreditRole::PrimaryArtist,
                position(1),
                Some(billing.clone()),
            ),
            TrackCredit::new(
                artist(2),
                CreditRole::FeaturedArtist,
                position(1),
                Some(billing),
            ),
        ])
        .expect("valid credits");

        assert!(credits.has_performance_credit());
        assert_eq!(credits.performance_artist_ids(), vec![artist(1), artist(2)]);
        assert_eq!(
            credits.as_slice()[0].billing().map(DisplayText::as_str),
            Some("Elton John ft. Dua Lipa")
        );
    }

    #[test]
    fn composer_only_credit_is_not_a_performance_credit() {
        let credits = TrackCredits::new(vec![TrackCredit::new(
            artist(3),
            CreditRole::Composer,
            position(1),
            None,
        )])
        .expect("valid credits");
        assert!(!credits.has_performance_credit());
        assert_eq!(credits.performance_artist_ids(), Vec::new());
    }

    #[test]
    fn featured_billing_splits_without_manufacturing_composite_names() {
        let parts = parse_billing("Elton John ft. Dua Lipa");
        assert_eq!(parts.primary.as_deref(), Some("Elton John"));
        assert_eq!(parts.featured, vec!["Dua Lipa"]);
        assert!(parts.has_featured_marker());

        let featuring = parse_billing("Elton John featuring Dua Lipa");
        assert_eq!(featuring.primary.as_deref(), Some("Elton John"));
        assert_eq!(featuring.featured, vec!["Dua Lipa"]);

        // `with` is deliberately not a marker: "Sleeping with Sirens" and
        // "With Confidence" are genuine names, so a joint billing stays intact
        // and is preserved as evidence rather than split.
        let joint = parse_billing("Tony Bennett with Lady Gaga");
        assert_eq!(
            joint.primary.as_deref(),
            Some("Tony Bennett with Lady Gaga")
        );
        assert_eq!(joint.featured.len(), 0);
    }

    #[test]
    fn punctuation_rich_and_ensemble_names_are_not_blindly_split() {
        for name in [
            "AC/DC",
            "Earth, Wind & Fire",
            "Simon & Garfunkel",
            "Florence + the Machine",
            "!!!",
        ] {
            let parts = parse_billing(name);
            assert_eq!(parts.primary.as_deref(), Some(name), "{name}");
            assert_eq!(parts.featured.len(), 0, "{name} must not split: {parts:?}");
        }
    }

    #[test]
    fn marker_like_substrings_do_not_split() {
        let parts = parse_billing("Fitz and the Tantrums");
        assert_eq!(parts.primary.as_deref(), Some("Fitz and the Tantrums"));
        assert_eq!(parts.featured.len(), 0);

        assert_eq!(
            parse_billing("   "),
            BillingParts {
                primary: None,
                featured: Vec::new()
            }
        );
    }

    #[test]
    fn trailing_feature_clause_is_removed_even_without_closing_parenthesis() {
        let parsed = parse_title_features("Diamonds (feat. Charli XCX").expect("fixture");
        assert_eq!(parsed.title, "Diamonds");
        assert_eq!(parsed.featured, vec!["Charli XCX"]);

        let billing = parse_billing("Diamonds (feat. Charli XCX");
        assert_eq!(billing.primary.as_deref(), Some("Diamonds"));
        assert_eq!(billing.featured, vec!["Charli XCX"]);

        let parsed = parse_title_features("Diamonds (ft. Charli XCX)").expect("fixture");
        assert_eq!(parsed.title, "Diamonds");
        assert_eq!(parsed.featured, vec!["Charli XCX"]);

        let parsed = parse_title_features("Diamonds feat. Charli XCX").expect("fixture");
        assert_eq!(parsed.title, "Diamonds");
        assert_eq!(parsed.featured, vec!["Charli XCX"]);
    }

    #[test]
    fn title_feature_parser_refuses_ambiguous_or_mid_title_markers() {
        assert_eq!(parse_title_features("Fitz and the Tantrums"), None);
        assert_eq!(parse_title_features("Feat. The Sun"), None);
        assert_eq!(
            parse_title_features("Diamonds (feat. Charli XCX) (Live)"),
            None
        );
        assert_eq!(parse_title_features("Diamonds (feat. (Charli XCX))"), None);
        assert_eq!(
            parse_title_features("Diamonds (feat. Charli XCX) [Remastered]"),
            None
        );
    }

    #[test]
    fn title_feature_parser_splits_only_explicit_feature_names() {
        let parsed = parse_title_features("Song (feat. A and B & C)").expect("fixture");
        assert_eq!(parsed.title, "Song");
        assert_eq!(parsed.featured, vec!["A", "B", "C"]);
        assert_eq!(
            parse_title_features("Earth, Wind & Fire (feat. X)")
                .expect("fixture")
                .title,
            "Earth, Wind & Fire"
        );
    }
}
