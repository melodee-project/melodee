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
            // Strip trailing parenthetical/bracketed/braced edition, region,
            // format, or catalog-number markers (e.g. "(BVCM-35132)",
            // "(Deluxe Edition)", "[Japan]", "{2017, FR, SDR05}").
            for (open, close) in [('(', ')'), ('[', ']'), ('{', '}')] {
                if trimmed.ends_with(close)
                    && let Some(start) = trimmed.rfind(open)
                {
                    let head = trimmed[..start].trim_end();
                    let inner = &trimmed[start + 1..trimmed.len() - 1];
                    if !head.is_empty() && is_grouped_edition_or_release_marker(inner) {
                        head.clone_into(&mut key);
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

/// Whether a parenthetical/bracketed/braced group is a catalog number, edition,
/// region, reissue, remaster, or format marker rather than part of the canonical
/// title.
pub(crate) fn is_grouped_edition_or_release_marker(value: &str) -> bool {
    const EDITION_KEYWORDS: &[&str] = &[
        "remaster",
        "reissue",
        "deluxe",
        "expanded",
        "anniversary",
        "special edition",
        "limited edition",
        "collector",
        "bonus",
        "edition",
        "japan",
        "japanese",
        "uk",
        "us",
        "usa",
        "europe",
        "eu",
        "mono",
        "stereo",
        "import",
        "promo",
        "unofficial",
        "bootleg",
        "shm-cd",
        "sacd",
        "hdcd",
        "mfsl",
        "pbthal",
        "vinyl",
        "flac",
        "lossless",
        "24bit",
        "16bit",
        "web",
        "2cd",
        "2 cd",
        "cd1",
        "cd2",
        "cd01",
        "cd02",
        "disc 1",
        "disc 2",
    ];
    if is_release_type_marker(value) {
        return true;
    }
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return false;
    }
    if trimmed.len() == 4
        && let Ok(year) = trimmed.parse::<u16>()
        && (1900..=2100).contains(&year)
    {
        return true;
    }
    let lower = trimmed.to_ascii_lowercase();
    if is_catalog_number_marker(trimmed) {
        return true;
    }
    EDITION_KEYWORDS.iter().any(|kw| {
        if kw.len() <= 3 {
            // Short region/format tokens match only as standalone words.
            lower
                .split(|c: char| !c.is_ascii_alphanumeric())
                .any(|word| word == *kw)
        } else {
            lower.contains(kw)
        }
    })
}

/// Recognize catalog numbers like `BVCM-35132`, `SICP-1234`, `SDR05`, `SN-37`,
/// or `WPCR 12345` without matching ordinary subtitles like `Part 2` or `Vol. 1`.
pub(crate) fn is_catalog_number_marker(value: &str) -> bool {
    let trimmed = value.trim();
    if trimmed.len() < 4 || trimmed.len() > 24 {
        return false;
    }
    if !trimmed
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b' ' | b'.' | b'/'))
    {
        return false;
    }
    let words: Vec<&str> = trimmed.split_whitespace().collect();
    if words.len() > 2 {
        return false;
    }
    let first_word = words[0]
        .trim_matches(|c: char| !c.is_ascii_alphanumeric())
        .to_ascii_lowercase();
    if matches!(
        first_word.as_str(),
        "part"
            | "vol"
            | "volume"
            | "act"
            | "chapter"
            | "book"
            | "side"
            | "no"
            | "episode"
            | "season"
    ) {
        return false;
    }
    let letters = trimmed.bytes().filter(u8::is_ascii_alphabetic).count();
    let digits = trimmed.bytes().filter(u8::is_ascii_digit).count();
    if letters >= 2 && digits >= 2 {
        return true;
    }
    // Purely numeric hyphenated catalog numbers like `2138-2` (no spaces).
    if letters == 0
        && words.len() == 1
        && let Some((left, right)) = trimmed.split_once('-')
        && !left.is_empty()
        && !right.is_empty()
        && left.bytes().all(|b| b.is_ascii_digit())
        && right.bytes().all(|b| b.is_ascii_digit())
        && (2..=12).contains(&digits)
    {
        return true;
    }
    false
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
