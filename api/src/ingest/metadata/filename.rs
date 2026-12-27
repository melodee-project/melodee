//! Filename track/disc/title inference (ADR-0094).

/// Filename-derived metadata hints.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ParsedFilename {
    /// Leading or embedded track number, when present and valid.
    pub position: Option<u16>,
    /// Vinyl side+track hint (for example `A1`, `D3`, `F4`).
    pub vinyl_position: Option<(char, u16)>,
    /// Bare vinyl side prefix hint (for example `A Title`) only promoted when
    /// the release carries other vinyl-numbered tracks.
    pub bare_vinyl_side: Option<char>,
    /// Disc number from `CDn` / `D-n` style prefixes, when present.
    pub disc: Option<u16>,
    /// Remaining stem, preserved as display text.
    pub title: Option<String>,
}

/// Focused filename parser component.
#[derive(Debug, Clone, Copy, Default)]
pub struct FilenameParser;

impl FilenameParser {
    /// Parse one audio filename into bounded track/disc/title hints.
    #[must_use]
    pub fn parse(file_name: &str) -> ParsedFilename {
        let stem = std::path::Path::new(file_name)
            .file_stem()
            .and_then(|stem| stem.to_str())
            .unwrap_or(file_name)
            .trim();
        if stem.is_empty() {
            return ParsedFilename::default();
        }
        // Multi-disc scene patterns: `CD1_1. Title`, `CD 2 - 03 - Title`,
        // `Disc1-01 Title`.
        if let Some(parsed) = parse_disc_track_prefix(stem) {
            return parsed;
        }
        // `1-01 Title` / `1.01 Title` disc-track prefixes.
        if let Some(parsed) = parse_leading_disc_track(stem) {
            return parsed;
        }
        // Vinyl side+track prefix: `A1 - Title`, `D4. Title`, `A1 Title`.
        if let Some(parsed) = parse_vinyl_prefix(stem) {
            return parsed;
        }
        // `Album-Part01`, `Chapter 01`, `Track 01` suffixes/prefixes.
        if let Some(parsed) = parse_part_naming(stem) {
            return parsed;
        }
        let digits: String = stem.chars().take_while(char::is_ascii_digit).collect();
        if digits.is_empty() || digits.len() > 3 {
            // Handle `Artist - Album - 01 Title` where the numbered segment is last.
            if let Some((_, tail)) = stem.rsplit_once(" - ")
                && let Some(guess) = leading_numbered_guess(tail)
            {
                return guess;
            }
            return ParsedFilename {
                position: None,
                vinyl_position: None,
                bare_vinyl_side: parse_bare_vinyl_side(stem),
                disc: None,
                title: Some(stem.to_owned()),
            };
        }
        let position = digits.parse::<u16>().ok().filter(|value| *value > 0);
        let after_digits = &stem[digits.len()..];
        let rest = if let Some(dotted) = after_digits.strip_prefix(" .") {
            let rest = dotted.trim();
            rest.split_once(". ")
                .map_or(rest, |(_, title)| title.trim())
        } else {
            after_digits.trim_start_matches([' ', '-', '.', '_']).trim()
        };
        ParsedFilename {
            position,
            vinyl_position: None,
            bare_vinyl_side: None,
            disc: None,
            title: (!rest.is_empty()).then(|| rest.to_owned()),
        }
    }
}

fn parse_vinyl_prefix(stem: &str) -> Option<ParsedFilename> {
    let mut chars = stem.chars();
    let side = chars.next()?;
    if !side.is_ascii_alphabetic() {
        return None;
    }
    let side_upper = side.to_ascii_uppercase();
    if !('A'..='L').contains(&side_upper) {
        return None;
    }
    let after_side = &stem[side.len_utf8()..];
    let digits_len = after_side.bytes().take_while(u8::is_ascii_digit).count();
    if digits_len == 0 || digits_len > 2 {
        return None;
    }
    let num: u16 = after_side[..digits_len].parse().ok()?;
    if !(1..=30).contains(&num) {
        return None;
    }
    let after_num = &after_side[digits_len..];
    if !after_num
        .chars()
        .next()
        .is_some_and(|first| matches!(first, ' ' | '.' | '-' | '_'))
    {
        return None;
    }
    let title = after_num.trim_start_matches([' ', '-', '.', '_']).trim();
    Some(ParsedFilename {
        position: None,
        vinyl_position: Some((side_upper, num)),
        bare_vinyl_side: None,
        disc: None,
        title: (!title.is_empty()).then(|| title.to_owned()),
    })
}

fn parse_bare_vinyl_side(stem: &str) -> Option<char> {
    let mut chars = stem.chars();
    let side = chars.next()?;
    if !('A'..='H').contains(&side) {
        return None;
    }
    let rest = &stem[side.len_utf8()..];
    if rest
        .chars()
        .next()
        .is_some_and(|first| matches!(first, ' ' | '.' | '-' | '_'))
        && !rest.trim_start_matches([' ', '.', '-', '_']).is_empty()
    {
        Some(side)
    } else {
        None
    }
}

fn parse_disc_track_prefix(stem: &str) -> Option<ParsedFilename> {
    let lower = stem.to_ascii_lowercase();
    let mut rest = lower.as_str();
    let mut consumed = 0usize;
    let disc_word = if rest.starts_with("disc") {
        "disc"
    } else if rest.starts_with("disk") {
        "disk"
    } else if rest.starts_with("cd") {
        "cd"
    } else {
        return None;
    };
    if !rest.starts_with(disc_word) {
        return None;
    }
    rest = &rest[disc_word.len()..];
    consumed += disc_word.len();
    let disc_digits_len = rest.chars().take_while(char::is_ascii_digit).count();
    if disc_digits_len == 0 {
        return None;
    }
    let disc: u16 = rest[..disc_digits_len].parse().ok()?;
    rest = &rest[disc_digits_len..];
    consumed += disc_digits_len;
    let sep_len = rest
        .chars()
        .take_while(|character| matches!(character, ' ' | '_' | '-' | '.'))
        .count();
    if sep_len == 0 {
        return None;
    }
    rest = &rest[sep_len..];
    consumed += sep_len;
    let track_digits_len = rest.chars().take_while(char::is_ascii_digit).count();
    if track_digits_len == 0 || track_digits_len > 3 {
        return None;
    }
    let position: u16 = rest[..track_digits_len].parse().ok()?;
    if position == 0 || disc == 0 {
        return None;
    }
    let after = &stem[consumed + track_digits_len..];
    let title = after.trim_start_matches([' ', '-', '.', '_', ':']).trim();
    Some(ParsedFilename {
        position: Some(position),
        vinyl_position: None,
        bare_vinyl_side: None,
        disc: Some(disc),
        title: (!title.is_empty()).then(|| title.to_owned()),
    })
}

fn parse_leading_disc_track(stem: &str) -> Option<ParsedFilename> {
    let bytes = stem.as_bytes();
    let first_digits = bytes
        .iter()
        .take_while(|byte| byte.is_ascii_digit())
        .count();
    if first_digits == 0 || first_digits > 2 || bytes.get(first_digits) != Some(&b'-') {
        return None;
    }
    let after_sep = &stem[first_digits + 1..];
    let track_digits = after_sep.bytes().take_while(u8::is_ascii_digit).count();
    if track_digits != 2 && track_digits != 1 {
        return None;
    }
    let disc: u16 = stem[..first_digits].parse().ok()?;
    let position: u16 = after_sep[..track_digits].parse().ok()?;
    if disc == 0 || position == 0 {
        return None;
    }
    let rest = &after_sep[track_digits..];
    if !rest
        .chars()
        .next()
        .is_some_and(|first| matches!(first, ' ' | '.' | '-' | '_'))
    {
        return None;
    }
    let title = rest.trim_start_matches([' ', '-', '.', '_']).trim();
    Some(ParsedFilename {
        position: Some(position),
        vinyl_position: None,
        bare_vinyl_side: None,
        disc: Some(disc),
        title: (!title.is_empty()).then(|| title.to_owned()),
    })
}

fn parse_part_naming(stem: &str) -> Option<ParsedFilename> {
    let lower = stem.to_ascii_lowercase();
    // `...-Part01` / `... Part 1` suffix.
    for marker in ["-part", "_part", " part ", " part", "-chapter", " chapter "] {
        if let Some(index) = lower.rfind(marker) {
            let after = &lower[index + marker.len()..];
            let digits = after.bytes().take_while(u8::is_ascii_digit).count();
            if digits > 0 && digits <= 3 {
                let position: u16 = after[..digits].parse().ok()?;
                if position == 0 {
                    return None;
                }
                let prefix = stem[..index].trim().trim_end_matches(['-', '_']).trim();
                let display = if prefix.is_empty() {
                    stem.trim().to_owned()
                } else {
                    prefix.to_owned()
                };
                return Some(ParsedFilename {
                    position: Some(position),
                    vinyl_position: None,
                    bare_vinyl_side: None,
                    disc: None,
                    title: (!display.is_empty()).then_some(display),
                });
            }
        }
    }
    None
}

fn leading_numbered_guess(candidate: &str) -> Option<ParsedFilename> {
    let candidate = candidate.trim();
    let digits: String = candidate.chars().take_while(char::is_ascii_digit).collect();
    if digits.is_empty() || digits.len() > 3 {
        return None;
    }
    let rest = &candidate[digits.len()..];
    if !rest
        .chars()
        .next()
        .is_some_and(|first| matches!(first, ' ' | '.' | '-' | '_'))
    {
        return None;
    }
    let position = digits.parse::<u16>().ok().filter(|value| *value > 0)?;
    let title = rest
        .trim_start_matches([' ', '-', '.', '_'])
        .trim()
        .to_owned();
    (!title.is_empty()).then_some(ParsedFilename {
        position: Some(position),
        vinyl_position: None,
        bare_vinyl_side: None,
        disc: None,
        title: Some(title),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_disc_track_and_audiobook_part_shapes() {
        let cd = FilenameParser::parse("CD1_1. Rough and Twisted.mp3");
        assert_eq!(cd.disc, Some(1));
        assert_eq!(cd.position, Some(1));
        assert_eq!(cd.title.as_deref(), Some("Rough and Twisted"));

        let disc_track = FilenameParser::parse("1-03 - Song Title.flac");
        assert_eq!(disc_track.disc, Some(1));
        assert_eq!(disc_track.position, Some(3));
        assert_eq!(disc_track.title.as_deref(), Some("Song Title"));

        let part = FilenameParser::parse("The Library of the Unwritten-Part01.mp3");
        assert_eq!(part.position, Some(1));
        assert_eq!(part.disc, None);

        let leading = FilenameParser::parse("02. Waiting For The Band.mp3");
        assert_eq!(leading.position, Some(2));
        assert_eq!(leading.title.as_deref(), Some("Waiting For The Band"));

        let vinyl = FilenameParser::parse("D4. Tattoo Indigo Part 3.dsf");
        assert_eq!(vinyl.position, None);
        assert_eq!(vinyl.vinyl_position, Some(('D', 4)));
        assert_eq!(vinyl.title.as_deref(), Some("Tattoo Indigo Part 3"));

        let bare_a = FilenameParser::parse("A Another Cha-Cha.dsf");
        assert_eq!(bare_a.vinyl_position, None);
        assert_eq!(bare_a.bare_vinyl_side, Some('A'));
        assert_eq!(bare_a.title.as_deref(), Some("A Another Cha-Cha"));
    }
}
