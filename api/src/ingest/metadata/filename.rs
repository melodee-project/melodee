//! Filename track/disc/title inference (ADR-0094).

/// Filename-derived metadata hints.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ParsedFilename {
    /// Leading or embedded track number, when present and valid.
    pub position: Option<u16>,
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
            disc: None,
            title: (!rest.is_empty()).then(|| rest.to_owned()),
        }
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
    }
}
