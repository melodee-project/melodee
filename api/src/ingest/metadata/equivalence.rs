//! Metadata comparison and harmless-variant normalization (ADR-0094, ADR-0097).
//!
//! Delegates comparison and normalization to `melodee_metadata::equivalence`
//! so API ingestion and local CLI diagnostics apply identical rules.

use std::collections::BTreeMap;

use melodee_metadata::equivalence::{
    FieldSemantics, equivalent, normalized_artist,
    normalized_text_key as shared_normalized_text_key, normalized_title,
};
pub use melodee_metadata::equivalence::{
    is_catalog_number_marker, is_grouped_edition_or_release_marker,
};

/// Focused metadata equivalence component.
#[derive(Debug, Clone, Copy, Default)]
pub struct MetadataEquivalence;

impl MetadataEquivalence {
    /// Typographic comparison key: curly quotes/dashes and whitespace
    /// differences do not create false metadata conflicts.
    #[must_use]
    pub fn normalized_text_key(value: &str) -> String {
        shared_normalized_text_key(value)
    }

    /// Generic text equivalence.
    #[must_use]
    pub fn text_equivalent(left: &str, right: &str) -> bool {
        equivalent(left, right, FieldSemantics::Text)
    }

    /// Artist-name equivalence, treating `Last, First` and `First Last` and
    /// harmless billing conjunctions as the same billing without rewriting the
    /// display value.
    #[must_use]
    pub fn artist_equivalent(left: &str, right: &str) -> bool {
        equivalent(left, right, FieldSemantics::Artist)
    }

    /// Release/track title equivalence, ignoring edition/release-type suffix
    /// markers and harmless punctuation variants.
    #[must_use]
    pub fn title_equivalent(left: &str, right: &str) -> bool {
        equivalent(left, right, FieldSemantics::Title)
    }

    /// Field-scoped equivalence used by comparable-evidence selection.
    #[must_use]
    pub fn field_equivalent(field: &str, left: &str, right: &str) -> bool {
        match field {
            "main_artist" => Self::artist_equivalent(left, right),
            "release_title" | "track_title" => Self::title_equivalent(left, right),
            _ => Self::text_equivalent(left, right),
        }
    }

    /// Normalized title key used in tests and diagnostics.
    #[must_use]
    pub fn normalized_title_key(value: &str) -> String {
        normalized_title(value)
    }

    /// Normalized artist key used in tests and diagnostics.
    #[must_use]
    pub fn normalized_artist_key(value: &str) -> String {
        normalized_artist(value)
    }

    /// Group equivalent values by normalized key and choose the dominant display
    /// value deterministically.
    #[must_use]
    pub fn dominant_text(values: Vec<String>) -> Option<String> {
        let mut counts: BTreeMap<String, (usize, String)> = BTreeMap::new();
        for value in values {
            let key = Self::normalized_text_key(&value);
            let entry = counts.entry(key).or_insert((0, value));
            entry.0 += 1;
        }
        counts
            .into_values()
            .max_by(|left, right| left.0.cmp(&right.0).then_with(|| right.1.cmp(&left.1)))
            .map(|(_, value)| value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_artist_inverted_billing_and_title_release_markers() {
        assert!(MetadataEquivalence::artist_equivalent(
            "Craven, Beverley",
            "Beverley Craven"
        ));
        assert!(!MetadataEquivalence::artist_equivalent(
            "Beverley Craven",
            "Bad English"
        ));
        assert!(MetadataEquivalence::title_equivalent(
            "Price Of Love CDS",
            "Price of Love"
        ));
        assert!(MetadataEquivalence::title_equivalent(
            "Love Scenes CDS",
            "Love Scenes"
        ));
        assert!(MetadataEquivalence::title_equivalent(
            "One By One (BVCM-35132)",
            "One By One"
        ));
        assert!(MetadataEquivalence::title_equivalent(
            "Orgasmatron (40th Anniversary Deluxe Edition)",
            "Orgasmatron"
        ));
        assert!(MetadataEquivalence::title_equivalent(
            "Gatecrashing [Japan]",
            "Gatecrashing"
        ));
        assert!(MetadataEquivalence::title_equivalent(
            "Penguin (2138-2)",
            "Penguin"
        ));
        assert!(MetadataEquivalence::title_equivalent(
            "Claudia [2017]",
            "Claudia"
        ));
        assert!(MetadataEquivalence::title_equivalent(
            "E Je Ka Jo (1984)",
            "E Je Ka Jo"
        ));
        assert_eq!(
            MetadataEquivalence::normalized_title_key("(1984)"),
            "(1984)"
        );
        assert!(!MetadataEquivalence::title_equivalent(
            "Love Scenes",
            "Blind Faith"
        ));
        assert!(!MetadataEquivalence::title_equivalent(
            "Greatest Hits (Vol. 2)",
            "Greatest Hits"
        ));
    }
}
