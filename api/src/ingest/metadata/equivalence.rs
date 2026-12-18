//! Metadata comparison and harmless-variant normalization (ADR-0094).

use std::collections::BTreeMap;

/// Focused metadata equivalence component.
#[derive(Debug, Clone, Copy, Default)]
pub struct MetadataEquivalence;

impl MetadataEquivalence {
    /// Typographic comparison key: curly quotes/dashes and whitespace
    /// differences do not create false metadata conflicts.
    #[must_use]
    pub fn normalized_text_key(value: &str) -> String {
        let mut out = String::with_capacity(value.len());
        let mut last_space = false;
        for character in value.trim().chars() {
            let mapped = match character {
                '\u{2019}' | '\u{2018}' | '\u{201a}' | '\u{201b}' | '`' | '\u{00b4}' => '\'',
                '\u{201c}' | '\u{201d}' | '\u{201e}' | '\u{201f}' => '"',
                '\u{2013}' | '\u{2014}' | '\u{2212}' | '\u{2010}' | '\u{2011}' => '-',
                other => other,
            };
            if mapped.is_whitespace() {
                if !last_space && !out.is_empty() {
                    out.push(' ');
                    last_space = true;
                }
            } else {
                for lower in mapped.to_lowercase() {
                    out.push(lower);
                }
                last_space = false;
            }
        }
        out.trim_end().to_owned()
    }

    /// Generic text equivalence.
    #[must_use]
    pub fn text_equivalent(left: &str, right: &str) -> bool {
        Self::normalized_text_key(left) == Self::normalized_text_key(right)
    }

    /// Artist-name equivalence, treating `Last, First` and `First Last` as the
    /// same billing without inventing or rewriting the display value.
    #[must_use]
    pub fn artist_equivalent(left: &str, right: &str) -> bool {
        let left_key = Self::normalized_artist_key(left);
        let right_key = Self::normalized_artist_key(right);
        left_key == right_key
    }

    /// Release/track title equivalence, ignoring release-type suffix markers
    /// such as `CDS`, `CD`, `EP`, `Single`, `LP` that caused false conflicts.
    #[must_use]
    pub fn title_equivalent(left: &str, right: &str) -> bool {
        Self::normalized_title_key(left) == Self::normalized_title_key(right)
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

    fn normalized_artist_key(value: &str) -> String {
        let key = Self::normalized_text_key(value);
        let Some((last, first)) = key.split_once(',') else {
            return key;
        };
        if last.contains(',')
            || first.contains(',')
            || last.trim().is_empty()
            || first.trim().is_empty()
        {
            return key;
        }
        format!("{} {}", first.trim(), last.trim())
    }

    fn normalized_title_key(value: &str) -> String {
        let mut key = Self::normalized_text_key(value);
        loop {
            let trimmed = key.trim().to_owned();
            let mut changed = false;
            // Strip trailing parenthetical/bracketed release-type markers.
            for (open, close) in [('(', ')'), ('[', ']')] {
                if trimmed.ends_with(close)
                    && let Some(start) = trimmed.rfind(open)
                {
                    let inner = &trimmed[start + 1..trimmed.len() - 1];
                    if is_release_type_marker(inner) {
                        trimmed[..start].trim_end().clone_into(&mut key);
                        changed = true;
                        break;
                    }
                }
            }
            if changed {
                continue;
            }
            // Strip trailing bare release-type words.
            if let Some((head, tail)) = trimmed.rsplit_once(' ')
                && is_release_type_marker(tail)
            {
                head.trim_end().clone_into(&mut key);
                changed = true;
            }
            if !changed {
                break;
            }
        }
        key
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

fn is_release_type_marker(value: &str) -> bool {
    let normalized = value
        .trim()
        .trim_matches(|character: char| !character.is_alphanumeric())
        .to_ascii_lowercase();
    matches!(
        normalized.as_str(),
        "cds" | "cd" | "ep" | "single" | "lp" | "maxi" | "maxi single"
    )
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
        assert!(!MetadataEquivalence::title_equivalent(
            "Love Scenes",
            "Blind Faith"
        ));
    }
}
