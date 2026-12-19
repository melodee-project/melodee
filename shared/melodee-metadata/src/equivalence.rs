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
    let mut key = normalized_text_key(value);
    loop {
        let trimmed = key.trim().to_owned();
        let mut changed = false;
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
        FieldSemantics::Artist => normalized_artist_key(left) == normalized_artist_key(right),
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
            "A Release (EP)",
            "A Release",
            FieldSemantics::Title
        ));
        assert!(!equivalent("A", "B", FieldSemantics::Text));
    }
}
