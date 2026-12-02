//! Closed canonical genre vocabulary (S4 C3).
//!
//! The registry is deliberately small and versioned. It is the ID3 baseline of
//! 128 entries (indices 0–127) plus the Melodee **Christmas** extension at index
//! 128. Ingestion maps observed tag text through [`normalize_key`] and
//! [`alias_target`]; an unknown value never creates a canonical genre, it is
//! recorded as `Other` with the original text kept as bounded source evidence.
//!
//! Migration `0051` seeds the same list; `tests/database.rs` compares the two so
//! the SQL seed and this registry cannot drift.

/// Registry version. Changing the vocabulary requires a migration and a new
/// version; it is part of API provenance.
pub const GENRE_REGISTRY_VERSION: u32 = 1;

/// The 128-entry ID3 baseline, index 0–127.
pub const ID3_BASELINE: [&str; 128] = [
    "Blues",
    "Classic Rock",
    "Country",
    "Dance",
    "Disco",
    "Funk",
    "Grunge",
    "Hip-Hop",
    "Jazz",
    "Metal",
    "New Age",
    "Oldies",
    "Other",
    "Pop",
    "R&B",
    "Rap",
    "Reggae",
    "Rock",
    "Techno",
    "Industrial",
    "Alternative",
    "Ska",
    "Death Metal",
    "Pranks",
    "Soundtrack",
    "Euro-Techno",
    "Ambient",
    "Trip-Hop",
    "Vocal",
    "Jazz+Funk",
    "Fusion",
    "Trance",
    "Classical",
    "Instrumental",
    "Acid",
    "House",
    "Game",
    "Sound Clip",
    "Gospel",
    "Noise",
    "AlternRock",
    "Bass",
    "Soul",
    "Punk",
    "Space",
    "Meditative",
    "Instrumental Pop",
    "Instrumental Rock",
    "Ethnic",
    "Gothic",
    "Darkwave",
    "Techno-Industrial",
    "Electronic",
    "Pop-Folk",
    "Eurodance",
    "Dream",
    "Southern Rock",
    "Comedy",
    "Cult",
    "Gangsta",
    "Top 40",
    "Christian Rap",
    "Pop/Funk",
    "Jungle",
    "Native American",
    "Cabaret",
    "New Wave",
    "Psychedelic",
    "Rave",
    "Showtunes",
    "Trailer",
    "Lo-Fi",
    "Tribal",
    "Acid Punk",
    "Acid Jazz",
    "Polka",
    "Retro",
    "Musical",
    "Rock & Roll",
    "Hard Rock",
    "Folk",
    "Folk-Rock",
    "National Folk",
    "Swing",
    "Fast Fusion",
    "Bebob",
    "Latin",
    "Revival",
    "Celtic",
    "Bluegrass",
    "Avantgarde",
    "Gothic Rock",
    "Progressive Rock",
    "Psychedelic Rock",
    "Symphonic Rock",
    "Slow Rock",
    "Big Band",
    "Chorus",
    "Easy Listening",
    "Acoustic",
    "Humour",
    "Speech",
    "Chanson",
    "Opera",
    "Chamber Music",
    "Sonata",
    "Symphony",
    "Booty Bass",
    "Primus",
    "Porn Groove",
    "Satire",
    "Slow Jam",
    "Club",
    "Tango",
    "Samba",
    "Folklore",
    "Ballad",
    "Power Ballad",
    "Rhythmic Soul",
    "Freestyle",
    "Duet",
    "Punk Rock",
    "Drum Solo",
    "A Cappella",
    "Euro-House",
    "Dance Hall",
    "Goa",
    "Drum & Bass",
];

/// Melodee extension genre name (index 128).
pub const CHRISTMAS_EXTENSION: &str = "Christmas";

/// Canonical name for an index, including the extension.
#[must_use]
pub fn name_for_index(index: i32) -> Option<&'static str> {
    match index {
        0..=127 => Some(ID3_BASELINE[usize::try_from(index).ok()?]),
        128 => Some(CHRISTMAS_EXTENSION),
        _ => None,
    }
}

/// Normalize observed tag text to the registry key shape (`[a-z0-9 ]+`).
#[must_use]
pub fn normalize_key(raw: &str) -> String {
    let mut text = String::with_capacity(raw.len());
    for character in raw.to_lowercase().chars() {
        if character.is_ascii_alphanumeric() {
            text.push(character);
        } else if character == '&' {
            text.push_str(" and ");
        } else {
            text.push(' ');
        }
    }
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Controlled alias targets for spellings that are not the canonical name.
const ALIASES: [(&str, &str); 45] = [
    ("a capella", "a cappella"),
    ("acappella", "a cappella"),
    ("alt rock", "alternative"),
    ("altrock", "alternative"),
    ("bebop", "bebob"),
    ("christian", "gospel"),
    ("christian rock", "gospel"),
    ("christmas", "christmas"),
    ("classic", "classical"),
    ("classical music", "classical"),
    ("contemporary christian", "gospel"),
    ("dance hall", "dance hall"),
    ("dance music", "dance"),
    ("dnb", "drum and bass"),
    ("drum n bass", "drum and bass"),
    ("euro house", "euro house"),
    ("edm", "electronic"),
    ("electronica", "electronic"),
    ("festive", "christmas"),
    ("game soundtrack", "game"),
    ("heavy metal", "hard rock"),
    ("hiphop", "hip hop"),
    ("holiday", "christmas"),
    ("holidays", "christmas"),
    ("indie", "alternative"),
    ("indie rock", "alternative"),
    ("jazz funk", "jazz funk"),
    ("lo fi", "lo fi"),
    ("lofi", "lo fi"),
    ("original soundtrack", "soundtrack"),
    ("ost", "soundtrack"),
    ("r and b", "r and b"),
    ("rhythm and blues", "r and b"),
    ("rnb", "r and b"),
    ("rock n roll", "rock and roll"),
    ("seasonal", "christmas"),
    ("singer songwriter", "vocal"),
    ("top40", "top 40"),
    ("video game", "game"),
    ("x mas", "christmas"),
    ("xmas", "christmas"),
    ("indie pop", "alternative"),
    ("synthpop", "techno"),
    ("adult contemporary", "easy listening"),
    ("orchestral", "symphony"),
];

/// Resolve observed tag text to a canonical genre name.
///
/// The resolution order is: canonical name, controlled alias, otherwise `None`.
/// Callers record `Other` explicitly so "unknown" stays distinguishable from an
/// absent genre claim.
#[must_use]
pub fn canonical_for_tag(raw: &str) -> Option<&'static str> {
    let key = normalize_key(raw);
    if key.is_empty() {
        return None;
    }
    for name in &ID3_BASELINE {
        if normalize_key(name) == key {
            return Some(name);
        }
    }
    if key == normalize_key(CHRISTMAS_EXTENSION) {
        return Some(CHRISTMAS_EXTENSION);
    }
    let target = ALIASES
        .iter()
        .find(|(alias, _)| *alias == key)
        .map(|(_, target)| *target)?;
    if target == normalize_key(CHRISTMAS_EXTENSION).as_str() {
        return Some(CHRISTMAS_EXTENSION);
    }
    ID3_BASELINE
        .iter()
        .find(|name| normalize_key(name) == target)
        .copied()
}

/// The canonical `Other` genre name.
#[must_use]
pub fn other() -> &'static str {
    "Other"
}

/// Parse one observed genre tag into canonical names.
///
/// Handles the common `Rock; Pop` list form, numeric ID3 references such as
/// `(17)` or `17`, and punctuation variants through the alias table. Unknown text
/// resolves to `Other` so the claim is not silently dropped. A blank tag yields no
/// genres at all.
#[must_use]
pub fn canonical_names_for_observed(raw: &str) -> Vec<&'static str> {
    let mut names: Vec<&'static str> = Vec::new();
    let mut saw_unknown = false;
    for token in raw.split([';', '\0', '\n', '|']) {
        let token = token.trim();
        if token.is_empty() {
            continue;
        }
        let numeric = token.trim_start_matches('(').trim_end_matches(')').trim();
        if let Ok(index) = numeric.parse::<i32>()
            && let Some(name) = name_for_index(index)
        {
            names.push(name);
            continue;
        }
        match canonical_for_tag(token) {
            Some(name) => names.push(name),
            None => saw_unknown = true,
        }
    }
    if saw_unknown {
        names.push(other());
    }
    names.sort_unstable();
    names.dedup();
    names
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn baseline_is_exactly_128_entries_plus_the_christmas_extension() {
        assert_eq!(ID3_BASELINE.len(), 128);
        assert_eq!(name_for_index(127), Some("Drum & Bass"));
        assert_eq!(name_for_index(128), Some("Christmas"));
        assert!(name_for_index(129).is_none());
        let mut keys: Vec<String> = ID3_BASELINE
            .iter()
            .map(|name| normalize_key(name))
            .collect();
        keys.push(normalize_key(CHRISTMAS_EXTENSION));
        let unique: std::collections::BTreeSet<_> = keys.iter().collect();
        assert_eq!(unique.len(), keys.len(), "genre name keys must be unique");
        for key in keys {
            assert!(
                key.bytes()
                    .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b' '),
                "unexpected key shape {key:?}"
            );
        }
    }

    #[test]
    fn alias_mapping_is_bounded_and_never_creates_a_genre() {
        assert_eq!(canonical_for_tag("Rock"), Some("Rock"));
        assert_eq!(canonical_for_tag("hip hop"), Some("Hip-Hop"));
        assert_eq!(canonical_for_tag("Hip-Hop"), Some("Hip-Hop"));
        assert_eq!(canonical_for_tag("XMAS"), Some("Christmas"));
        assert_eq!(canonical_for_tag("Drum & Bass"), Some("Drum & Bass"));
        assert_eq!(canonical_for_tag("drum and bass"), Some("Drum & Bass"));
        assert_eq!(
            canonical_for_tag("  Progressive   Rock "),
            Some("Progressive Rock")
        );
        assert_eq!(canonical_for_tag("Melodee Scrapecore"), None);
        assert_eq!(canonical_for_tag(""), None);
        assert_eq!(canonical_for_tag("   "), None);
    }

    #[test]
    fn observed_tag_lists_numbers_and_unknown_text_are_bounded() {
        assert_eq!(
            canonical_names_for_observed("Rock; Pop"),
            vec!["Pop", "Rock"]
        );
        assert_eq!(canonical_names_for_observed("(17)"), vec!["Rock"]);
        assert_eq!(canonical_names_for_observed("17"), vec!["Rock"]);
        assert_eq!(canonical_names_for_observed("xmas"), vec!["Christmas"]);
        assert_eq!(
            canonical_names_for_observed("Melodee Scrapecore"),
            vec!["Other"]
        );
        assert_eq!(canonical_names_for_observed(""), Vec::<&'static str>::new());
        assert_eq!(
            canonical_names_for_observed("Rock; Melodee Scrapecore"),
            vec!["Other", "Rock"]
        );
        assert_eq!(canonical_names_for_observed("(999)"), vec!["Other"]);
    }

    #[test]
    fn aliases_target_registry_entries_only() {
        for (alias, target) in ALIASES {
            assert_eq!(normalize_key(alias), alias, "alias key must be normalized");
            assert!(
                ID3_BASELINE
                    .iter()
                    .any(|name| normalize_key(name) == target)
                    || target == normalize_key(CHRISTMAS_EXTENSION),
                "alias {alias:?} targets a non-registry genre {target:?}"
            );
        }
    }
}
