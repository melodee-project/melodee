//! Harmless-variant comparison shared by parsers and resolution.

use unicode_normalization::UnicodeNormalization;

/// Comparison policy for a semantic field.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FieldSemantics {
    Text,
    Title,
    Artist,
}

/// Normalize typographic variants, Unicode composition and whitespace without
/// changing the display value.
#[must_use]
pub fn normalized_text_key(value: &str) -> String {
    let composed: String = value.trim().nfkc().collect();
    let mut out = String::with_capacity(composed.len());
    let mut last_space = false;
    for character in composed.chars() {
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

fn normalized_artist_key(value: &str) -> String {
    let key = normalized_text_key(value);
    if let Some((last, first)) = key.split_once(',')
        && !last.contains(',')
        && !first.contains(',')
    {
        let last = last.trim();
        let first = first.trim();
        if !last.is_empty() && !first.is_empty() && (!last.contains(' ') || !first.contains(' ')) {
            return strip_leading_the(&format!("{first} {last}"));
        }
    }
    let mut normalized = String::with_capacity(key.len());
    let mut prev_space = false;
    let tokens: Vec<&str> = key
        .split(|c: char| c.is_whitespace() || c == ',')
        .filter(|part| !part.is_empty())
        .collect();
    for token in tokens {
        if matches!(token, "&" | "+" | "and") {
            continue;
        }
        if !normalized.is_empty() && !prev_space {
            normalized.push(' ');
        }
        normalized.push_str(token);
        prev_space = false;
    }
    strip_leading_the(&normalized)
}

fn strip_leading_the(value: &str) -> String {
    if let Some(rest) = value.strip_prefix("the ")
        && !rest.trim().is_empty()
    {
        return rest.trim().to_owned();
    }
    value.to_owned()
}

fn artist_tokens_without_middle_initials(key: &str) -> Vec<&str> {
    let raw: Vec<&str> = key.split_whitespace().collect();
    if raw.len() < 3 {
        return raw;
    }
    let mut filtered = Vec::with_capacity(raw.len());
    for (index, token) in raw.iter().enumerate() {
        let stripped = token.trim_end_matches('.');
        let is_middle_initial = index > 0
            && index + 1 < raw.len()
            && stripped.chars().count() == 1
            && stripped.chars().all(char::is_alphabetic);
        if !is_middle_initial {
            filtered.push(*token);
        }
    }
    filtered
}

fn artists_equivalent_with_middle_initials(left_key: &str, right_key: &str) -> bool {
    if left_key == right_key {
        return true;
    }
    let left_tokens = artist_tokens_without_middle_initials(left_key);
    let right_tokens = artist_tokens_without_middle_initials(right_key);
    left_tokens.len() >= 2 && left_tokens == right_tokens
}

fn normalized_title_key(value: &str) -> String {
    let mut key = normalized_text_key(value);
    loop {
        let trimmed = key.trim().to_owned();
        let mut changed = false;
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
        for suffix in [
            ": original motion picture soundtrack",
            " - original motion picture soundtrack",
            ": original soundtrack",
            " - original soundtrack",
        ] {
            if let Some(head) = trimmed.strip_suffix(suffix)
                && !head.trim().is_empty()
            {
                head.trim_end().clone_into(&mut key);
                changed = true;
                break;
            }
        }
        if changed {
            continue;
        }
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
    normalize_harmless_title_punctuation(&key)
}

fn normalize_harmless_title_punctuation(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    let mut last_space = false;
    for character in value.chars() {
        if character == '\'' {
            continue;
        }
        let mapped = match character {
            ':' | ',' | ';' | '-' => ' ',
            other => other,
        };
        if mapped.is_whitespace() {
            if !last_space && !out.is_empty() {
                out.push(' ');
                last_space = true;
            }
        } else {
            out.push(mapped);
            last_space = false;
        }
    }
    out.trim_end().to_owned()
}

/// Expose normalized artist comparison key for adapters.
#[must_use]
pub fn normalized_artist(value: &str) -> String {
    normalized_artist_key(value)
}

/// Expose normalized title comparison key for adapters.
#[must_use]
pub fn normalized_title(value: &str) -> String {
    normalized_title_key(value)
}

/// Whether a parenthetical/bracketed/braced group is a catalog number, edition,
/// region, reissue, remaster, or format marker rather than part of the canonical
/// title.
#[must_use]
pub fn is_grouped_edition_or_release_marker(value: &str) -> bool {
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
        "non-lp",
        "b-side",
        "flexi",
        "soundtrack",
        "original motion picture",
        "paper sleeve",
        "dcc",
        "2cd",
        "2 cd",
        "cd1",
        "cd2",
        "cd3",
        "cd4",
        "cd01",
        "cd02",
        "cd03",
        "cd04",
        "cd 1",
        "cd 2",
        "cd 3",
        "cd 4",
        "cd 01",
        "cd 02",
        "cd 03",
        "cd 04",
        "disc 1",
        "disc 2",
        "disc 3",
        "disc 4",
        "disc 01",
        "disc 02",
        "disc 03",
        "disc 04",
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
    if is_year_and_label_marker(&lower) {
        return true;
    }
    EDITION_KEYWORDS.iter().any(|kw| {
        if kw.len() <= 3 {
            lower
                .split(|c: char| !c.is_ascii_alphanumeric())
                .any(|word| word == *kw)
        } else {
            lower.contains(kw)
        }
    })
}

fn is_year_and_label_marker(lower: &str) -> bool {
    let words: Vec<&str> = lower.split_whitespace().collect();
    if words.len() < 2 || words.len() > 5 {
        return false;
    }
    let has_year = words.iter().any(|word| {
        let digits = word.trim_matches(|c: char| !c.is_ascii_digit());
        digits.len() == 4
            && digits
                .parse::<u16>()
                .is_ok_and(|year| (1900..=2100).contains(&year))
    });
    if !has_year {
        return false;
    }
    let starts_with_year = words[0]
        .trim_matches(|c: char| !c.is_ascii_digit())
        .parse::<u16>()
        .is_ok_and(|year| (1900..=2100).contains(&year) && words[0].trim_matches(',').len() == 4);
    let has_label_word = words
        .iter()
        .any(|word| matches!(*word, "records" | "music" | "label" | "collection"));
    starts_with_year || has_label_word
}

/// Recognize catalog numbers like `BVCM-35132`, `SICP-1234`, `SDR05`, `SN-37`,
/// `WPCR 12345`, or barcode numbers like `88697 73818 2` without matching
/// ordinary subtitles like `Part 2` or `Vol. 1`.
#[must_use]
pub fn is_catalog_number_marker(value: &str) -> bool {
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
    if words.len() > 4 {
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
    if words.len() <= 2 && letters >= 2 && digits >= 2 {
        return true;
    }
    if letters == 0
        && words.len() <= 4
        && digits >= 6
        && trimmed
            .bytes()
            .all(|b| b.is_ascii_digit() || matches!(b, b'-' | b' '))
    {
        return true;
    }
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

/// Compare values using field-specific harmless-variant rules.
#[must_use]
pub fn equivalent(left: &str, right: &str, semantics: FieldSemantics) -> bool {
    match semantics {
        FieldSemantics::Text => normalized_text_key(left) == normalized_text_key(right),
        FieldSemantics::Artist => artists_equivalent_with_middle_initials(
            &normalized_artist_key(left),
            &normalized_artist_key(right),
        ),
        FieldSemantics::Title => normalized_title_key(left) == normalized_title_key(right),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn artist_and_title_equivalence_do_not_rewrite_values() {
        assert!(equivalent(
            "Craven, Beverley",
            "Beverley Craven",
            FieldSemantics::Artist
        ));
        assert!(equivalent(
            "Tyler Bates and Joel J. Richard",
            "Tyler Bates, Joel Richard",
            FieldSemantics::Artist
        ));
        assert!(equivalent(
            "Guido & Maurizio De Angelis",
            "Guido Maurizio De Angelis",
            FieldSemantics::Artist
        ));
        assert!(equivalent(
            "The Three Suns",
            "Three Suns",
            FieldSemantics::Artist
        ));
        assert!(!equivalent(
            "Frank Sinatra",
            "Nancy Sinatra",
            FieldSemantics::Artist
        ));
        assert!(equivalent(
            "A Release (EP)",
            "A Release",
            FieldSemantics::Title
        ));
        assert!(equivalent(
            "The Bruce Broughton Collection: Volume 1",
            "The Bruce Broughton Collection, Volume 1",
            FieldSemantics::Title
        ));
        assert!(equivalent(
            "Santa Claus Is Comin' To Town",
            "Santa Claus Is Comin To Town",
            FieldSemantics::Title
        ));
        assert!(equivalent(
            "Blizzard Of Ozz (88697 73818 2)",
            "Blizzard Of Ozz (Expanded Edition)",
            FieldSemantics::Title
        ));
        assert!(equivalent(
            "You Looking At Me, Looking At You (Non-LP B-Side) (Bonus Track)",
            "You Looking At Me, Looking At You",
            FieldSemantics::Title
        ));
        assert!(!equivalent("A", "B", FieldSemantics::Text));
    }
}
