//! Release-directory name parsing and ancestor/path metadata fallback (ADR-0094).

use std::path::Path;

use crate::ingest::source::MAX_LINE_CHARS;

/// Low-confidence Artist/title/year parsed from a release directory name.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DirectoryMetadata {
    /// Parsed Artist fallback.
    pub artist: Option<String>,
    /// Parsed release title fallback.
    pub title: Option<String>,
    /// Parsed release year fallback.
    pub year: Option<u16>,
}

/// Focused directory-name metadata parser.
#[derive(Debug, Clone, Copy, Default)]
pub struct DirectoryNameParser;

impl DirectoryNameParser {
    /// Parse a release directory name into low-confidence Artist/title/year.
    #[must_use]
    pub fn parse(name: &str) -> DirectoryMetadata {
        let original = name.trim();
        // Strip leading bracketed year/label groups and leading parenthesised
        // year groups such as `(2024) Album`.
        let stripped = strip_leading_year_groups(original);
        let (year, without_year) = if let Some((year, rest)) = parse_leading_year(stripped.trim()) {
            (Some(year), rest.to_owned())
        } else {
            (parse_directory_year(original), stripped)
        };
        let base = without_year.trim();
        let (artist, title) = if let Some(rest) = strip_va_dotted_prefix(base) {
            (
                Some("Various Artists".to_owned()),
                strip_trailing_album_marks(&strip_leading_title_marks(rest)),
            )
        } else if let Some((left, right)) = split_spaced_dash(base) {
            let cleaned_left = clean_artist_name(left);
            let artist = if cleaned_left.as_deref().is_some_and(is_various_marker) {
                Some("Various Artists".to_owned())
            } else {
                cleaned_left
            };
            let title = strip_trailing_album_marks(&strip_leading_title_marks(right));
            (artist, title)
        } else if let Some((artist_part, title_part)) = split_artist_year_title(base) {
            let cleaned_left = clean_artist_name(artist_part);
            let artist = if cleaned_left.as_deref().is_some_and(is_various_marker) {
                Some("Various Artists".to_owned())
            } else {
                cleaned_left
            };
            let title = strip_trailing_album_marks(&strip_leading_title_marks(title_part));
            (artist, title)
        } else {
            (
                None,
                strip_trailing_album_marks(&strip_leading_title_marks(base)),
            )
        };
        DirectoryMetadata {
            artist: artist.filter(|value| !value.is_empty()),
            title: (!title.is_empty()).then_some(title),
            year,
        }
    }

    /// Resolve directory metadata for a release root and whether it is structural.
    #[must_use]
    pub fn resolve_path(root: &Path) -> (DirectoryMetadata, bool) {
        let Some(name) = root
            .file_name()
            .and_then(|name| name.to_str())
            .map(str::trim)
            .filter(|name| !name.is_empty())
        else {
            return (DirectoryMetadata::default(), false);
        };
        if is_structural_directory_name(name) {
            return (nearest_ancestor_metadata(root).unwrap_or_default(), true);
        }
        let mut meta = Self::parse(name);
        if let Some(parent) = nearest_ancestor_metadata(root) {
            let base = strip_leading_year_groups(name);
            if let Some((left, right)) = split_spaced_dash(&base)
                && let (Some(parent_artist), Some(parent_title)) =
                    (parent.artist.as_deref(), parent.title.as_deref())
            {
                let left_title = strip_trailing_album_marks(&strip_leading_title_marks(left));
                if crate::ingest::metadata::equivalence::MetadataEquivalence::artist_equivalent(
                    right,
                    parent_artist,
                ) && crate::ingest::metadata::equivalence::MetadataEquivalence::title_equivalent(
                    &left_title,
                    parent_title,
                ) {
                    meta.artist = clean_artist_name(right);
                    meta.title = (!left_title.is_empty()).then_some(left_title);
                }
            }
        }
        (meta, false)
    }

    /// Disc number parsed from a structural directory name (`CD1`, `Disc 2`).
    #[must_use]
    pub fn disc_number(name: &str) -> Option<u16> {
        parse_disc_number(name)
    }

    /// Disc number discovered in the release root or up to three ancestors.
    #[must_use]
    pub fn path_disc_number(root: &Path) -> Option<u16> {
        const STOP: [&str; 4] = ["complete", "incoming", "inbound", "media"];
        let mut current = Some(root);
        for _ in 0..3 {
            let directory = current?;
            let name = directory.file_name()?.to_str()?.trim();
            if STOP.contains(&name.to_ascii_lowercase().as_str()) {
                break;
            }
            if let Some(disc) = parse_disc_number(name) {
                return Some(disc);
            }
            current = directory.parent();
        }
        None
    }

    /// Artist carried by an ancestor directory, when present.
    #[must_use]
    pub fn ancestor_artist(root: &Path) -> Option<String> {
        const STOP: [&str; 4] = ["complete", "incoming", "inbound", "media"];
        let mut current = root.parent()?;
        for _ in 0..3 {
            let name = current.file_name()?.to_str()?.trim();
            if STOP.contains(&name.to_ascii_lowercase().as_str()) {
                return None;
            }
            if is_generic_directory_name(name) {
                current = current.parent()?;
                continue;
            }
            let parsed = Self::parse(name);
            let candidate = parsed
                .artist
                .or_else(|| clean_artist_name(&parsed.title.unwrap_or_default()));
            if let Some(candidate) = candidate
                && !candidate.is_empty()
                && !is_generic_directory_name(&candidate)
            {
                return Some(candidate);
            }
            current = current.parent()?;
        }
        None
    }

    /// Year carried by an ancestor directory, bounded to two levels (ADR-0085).
    #[must_use]
    pub fn ancestor_year(root: &Path) -> Option<u16> {
        const STOP: [&str; 4] = ["complete", "incoming", "inbound", "media"];
        let mut current = root.parent()?;
        for _ in 0..2 {
            let name = current.file_name()?.to_str()?.trim();
            if STOP.contains(&name.to_ascii_lowercase().as_str()) {
                return None;
            }
            if let Some(year) = parse_year_from_name(name) {
                return Some(year);
            }
            current = current.parent()?;
        }
        None
    }
}

/// Split `Artist (YYYY) Title` / `Artist [YYYY, Label] Title` without a spaced dash.
fn split_artist_year_title(input: &str) -> Option<(&str, &str)> {
    let bytes = input.as_bytes();
    for (index, byte) in bytes.iter().enumerate() {
        if !matches!(*byte, b'(' | b'[') {
            continue;
        }
        let close = if *byte == b'(' { b')' } else { b']' };
        let Some(rel_end) = input[index + 1..].find(close as char) else {
            continue;
        };
        let end = index + 1 + rel_end;
        let inner = &input[index + 1..end];
        if parse_year_from_name(inner).is_none() {
            continue;
        }
        let artist = input[..index].trim();
        let title = input[end + 1..].trim();
        if !artist.is_empty() && !title.is_empty() {
            return Some((artist, title));
        }
    }
    None
}

pub(crate) fn is_various_marker(value: &str) -> bool {
    matches!(
        value.trim().to_ascii_lowercase().as_str(),
        "va" | "v.a." | "v.a" | "various" | "various artists" | "various artist"
    )
}

fn strip_va_dotted_prefix(input: &str) -> Option<&str> {
    for prefix in ["qobuz.va.", "qobuz.v.a.", "va.", "v.a."] {
        if let Some(head) = input.get(..prefix.len())
            && head.eq_ignore_ascii_case(prefix)
        {
            let rest = input[prefix.len()..].trim();
            if !rest.is_empty() {
                return Some(rest);
            }
        }
    }
    None
}

fn strip_leading_title_marks(input: &str) -> String {
    let mut text = input.trim().to_owned();
    text = text
        .trim_start_matches([' ', '-', '\u{2013}', '\u{2014}', '_', '.'])
        .trim()
        .to_owned();
    if let Some((_, rest)) = parse_leading_year(&text) {
        text = rest
            .trim_start_matches([' ', '-', '\u{2013}', '\u{2014}', '_', '.'])
            .trim()
            .to_owned();
    }
    text
}

fn strip_leading_bracket_groups(input: &str) -> String {
    let mut text = input.trim();
    while let Some(rest) = text.strip_prefix('[')
        && let Some(end) = rest.find(']')
    {
        text = rest[end + 1..].trim();
    }
    text.to_owned()
}

fn strip_leading_year_groups(input: &str) -> String {
    let mut text = strip_leading_bracket_groups(input);
    loop {
        let trimmed = text.trim();
        let Some((open, close)) = trimmed.chars().next().and_then(|first| match first {
            '(' => Some(('(', ')')),
            '[' => Some(('[', ']')),
            '{' => Some(('{', '}')),
            _ => None,
        }) else {
            break;
        };
        let Some(end) = trimmed[open.len_utf8()..].find(close) else {
            break;
        };
        let inner = &trimmed[open.len_utf8()..open.len_utf8() + end];
        if parse_year_from_name(inner).is_none() {
            break;
        }
        text = trimmed[open.len_utf8() + end + close.len_utf8()..]
            .trim()
            .to_owned();
    }
    text
}

fn split_spaced_dash(input: &str) -> Option<(&str, &str)> {
    let mut best: Option<(usize, usize)> = None;
    for separator in [" - ", " \u{2013} ", " \u{2014} "] {
        if let Some(index) = input.find(separator)
            && best.is_none_or(|(best_index, _)| index < best_index)
        {
            best = Some((index, separator.len()));
        }
    }
    let (index, length) = best?;
    Some((input[..index].trim(), input[index + length..].trim()))
}

pub(crate) fn strip_trailing_album_marks(input: &str) -> String {
    let mut text = input.trim().to_owned();
    loop {
        let trimmed = text.trim();
        let mut changed = false;
        if let Some(index) = dotted_release_suffix_index(trimmed) {
            text = trimmed[..index].trim().to_owned();
            continue;
        }
        if let Some(inner) = trailing_group(trimmed, '[', ']')
            && group_is_marker(inner)
        {
            text = trimmed[..trimmed.len() - inner.len() - 2].trim().to_owned();
            changed = true;
        } else if let Some(inner) = trailing_group(trimmed, '(', ')')
            && group_is_marker(inner)
        {
            text = trimmed[..trimmed.len() - inner.len() - 2].trim().to_owned();
            changed = true;
        } else if let Some(inner) = trailing_group(trimmed, '{', '}')
            && group_is_marker(inner)
        {
            text = trimmed[..trimmed.len() - inner.len() - 2].trim().to_owned();
            changed = true;
        } else if let Some((head, tail)) = trimmed.rsplit_once(char::is_whitespace) {
            let token = tail.trim();
            let lower = token.to_ascii_lowercase();
            let year_token = parse_year_from_name(token).is_some() && token.len() == 4;
            let format_token = matches!(
                lower.as_str(),
                "flac" | "mp3" | "wav" | "aac" | "web" | "cd" | "320" | "320kbps" | "lossless"
            );
            if year_token || format_token {
                text = head.trim().to_owned();
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    text.trim().to_owned()
}

fn dotted_release_suffix_index(text: &str) -> Option<usize> {
    let bytes = text.as_bytes();
    let mut index = 0usize;
    while index < bytes.len() {
        if bytes[index] == b'.' {
            let tail = &text[index + 1..];
            if tail.len() >= 4
                && tail.as_bytes()[..4].iter().all(u8::is_ascii_digit)
                && tail.as_bytes().get(4).is_some_and(|next| *next == b'.')
                && let Ok(year) = tail[..4].parse::<u16>()
                && (1900..=2030).contains(&year)
            {
                let rest = &tail[4..];
                let is_date = rest
                    .strip_prefix('.')
                    .and_then(|date| date.split_once('.'))
                    .is_some_and(|(month, day)| {
                        month.len() <= 2
                            && day.len() >= 2
                            && month.bytes().all(|byte| byte.is_ascii_digit())
                            && day[..2.min(day.len())]
                                .bytes()
                                .all(|byte| byte.is_ascii_digit())
                    });
                if !is_date {
                    return Some(index);
                }
            }
            let lower = tail.to_ascii_lowercase();
            if lower.starts_with("flac.") || lower.starts_with("mp3.") {
                return Some(index);
            }
        }
        index += 1;
    }
    None
}

fn trailing_group(text: &str, open: char, close: char) -> Option<&str> {
    let inner_end = text.strip_suffix(close)?;
    let open_index = inner_end.rfind(open)?;
    Some(&inner_end[open_index + open.len_utf8()..])
}

fn group_is_marker(inner: &str) -> bool {
    if parse_year_from_name(inner).is_some() {
        return true;
    }
    let trimmed = inner.trim();
    if trimmed.len() >= 4
        && trimmed.as_bytes()[..4].iter().all(u8::is_ascii_digit)
        && trimmed
            .as_bytes()
            .get(4)
            .is_none_or(|next| !next.is_ascii_digit())
        && let Ok(year) = trimmed[..4].parse::<u16>()
        && (1900..=2030).contains(&year)
    {
        return true;
    }
    if crate::ingest::metadata::equivalence::is_grouped_edition_or_release_marker(inner) {
        return true;
    }
    let lower = inner.to_ascii_lowercase();
    [
        "flac", "mp3", "wav", "aac", "kbps", "web", "cd", "vinyl", "restor", "remaster",
        "lossless", "24bit", "16bit", "24-", "16-",
    ]
    .iter()
    .any(|marker| lower.contains(marker))
}

fn clean_artist_name(input: &str) -> Option<String> {
    let mut text = input.trim().to_owned();
    loop {
        let trimmed = text.trim();
        let Some((open, close)) = [('(', ')'), ('[', ']')]
            .into_iter()
            .find(|(open, close)| trailing_group(trimmed, *open, *close).is_some())
        else {
            break;
        };
        let Some(inner) = trailing_group(trimmed, open, close) else {
            break;
        };
        text = trimmed[..trimmed.len() - inner.len() - 2].trim().to_owned();
    }
    let cleaned = strip_leading_year_groups(&text).trim().to_owned();
    (!cleaned.is_empty() && cleaned.chars().count() <= MAX_LINE_CHARS).then_some(cleaned)
}

fn is_generic_directory_name(name: &str) -> bool {
    let trimmed = name.trim();
    // Strip leading numeric ordering prefixes like "01 — Albums" or "02 - Misc".
    let stripped = trimmed
        .trim_start_matches(|ch: char| ch.is_ascii_digit())
        .trim_start_matches([' ', '-', '\u{2013}', '\u{2014}', '_', '.'])
        .trim();
    let candidate = if stripped.is_empty() {
        trimmed
    } else {
        stripped
    };
    matches!(
        candidate.to_ascii_lowercase().as_str(),
        "albums"
            | "album"
            | "discography"
            | "singles"
            | "single"
            | "eps"
            | "ep"
            | "misc"
            | "miscellaneous"
            | "remixes"
            | "compilations"
            | "live"
            | "bootlegs"
            | "demos"
            | "extras"
            | "bonus"
            | "music"
            | "complete"
            | "incoming"
            | "inbound"
            | "media"
            | "downloads"
            | "releases"
            | "covers"
            | "artwork"
            | "scans"
            | "booklet"
            | "tech.info"
    )
}

fn parse_disc_number(name: &str) -> Option<u16> {
    let lower = name.trim().to_ascii_lowercase();
    let rest = lower
        .strip_prefix("disc")
        .or_else(|| lower.strip_prefix("disk"))
        .or_else(|| lower.strip_prefix("cd"))?;
    let rest = rest.trim_start_matches([' ', '-', '_', '.', '#']);
    if rest.is_empty() || !rest.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let value: u16 = rest.parse().ok()?;
    (1..=1_000).contains(&value).then_some(value)
}

fn is_structural_directory_name(name: &str) -> bool {
    if parse_disc_number(name).is_some() {
        return true;
    }
    matches!(
        name.trim().to_ascii_lowercase().as_str(),
        "artwork" | "scans" | "covers" | "booklet" | "tech.info" | "orig. cue" | "extras" | "bonus"
    )
}

fn nearest_ancestor_metadata(root: &Path) -> Option<DirectoryMetadata> {
    const STOP: [&str; 4] = ["complete", "incoming", "inbound", "media"];
    let mut current = root.parent()?;
    for _ in 0..2 {
        let name = current.file_name()?.to_str()?.trim();
        if STOP.contains(&name.to_ascii_lowercase().as_str()) {
            return None;
        }
        if is_structural_directory_name(name) {
            current = current.parent()?;
            continue;
        }
        let meta = DirectoryNameParser::parse(name);
        if meta.artist.is_some() || meta.title.is_some() || meta.year.is_some() {
            return Some(meta);
        }
        current = current.parent()?;
    }
    None
}

/// A leading four-digit year followed by whitespace (`1973 Album Title`).
fn parse_leading_year(name: &str) -> Option<(u16, &str)> {
    let bytes = name.as_bytes();
    if bytes.len() < 5 || !bytes[..4].iter().all(u8::is_ascii_digit) {
        return None;
    }
    let year: u16 = name[..4].parse().ok()?;
    if !(1900..=2030).contains(&year) {
        return None;
    }
    // Support full ISO/dotted leading dates like "2024.01.19 — Title" or "2024-01-19 - Title".
    if bytes.len() >= 11
        && (bytes[4] == b'.' || bytes[4] == b'-')
        && bytes[5..7].iter().all(u8::is_ascii_digit)
        && bytes[7] == bytes[4]
        && bytes[8..10].iter().all(u8::is_ascii_digit)
        && !bytes[10].is_ascii_digit()
    {
        let month: u8 = name[5..7].parse().ok()?;
        let day: u8 = name[8..10].parse().ok()?;
        if (1..=12).contains(&month) && (1..=31).contains(&day) {
            let rest = name[10..]
                .trim_start_matches([' ', '-', '\u{2013}', '\u{2014}', '_', '.'])
                .trim_start();
            if !rest.is_empty() {
                return Some((year, rest));
            }
        }
    }
    if bytes[4].is_ascii_digit() || !bytes[4].is_ascii_whitespace() {
        return None;
    }
    let rest = name[4..].trim_start();
    if rest.is_empty() {
        return None;
    }
    Some((year, rest))
}

/// Parse a release year out of a directory name (ADR-0085).
#[must_use]
pub fn parse_year_from_name(name: &str) -> Option<u16> {
    let chars: Vec<char> = name.chars().collect();
    let mut best: Option<(u8, u16)> = None;
    let mut i = 0usize;
    while i < chars.len() {
        if !chars[i].is_ascii_digit() {
            i += 1;
            continue;
        }
        let start = i;
        while i < chars.len() && chars[i].is_ascii_digit() {
            i += 1;
        }
        if i - start != 4 {
            continue;
        }
        let digits: String = chars[start..i].iter().collect();
        let Ok(year) = digits.parse::<u16>() else {
            continue;
        };
        let prev = start.checked_sub(1).map(|index| chars[index]);
        let prev2 = start.checked_sub(2).map(|index| chars[index]);
        let next = chars.get(i).copied();
        let next2 = chars.get(i + 1).copied();
        let date_like = |separator: Option<char>, digit: Option<char>| {
            matches!(separator, Some('-' | '.' | '/'))
                && digit.is_some_and(|value| value.is_ascii_digit())
        };
        if date_like(next, next2) || date_like(prev, prev2) {
            continue;
        }
        let wrapped = matches!(
            (prev, next),
            (Some('['), Some(']')) | (Some('('), Some(')')) | (Some('{'), Some('}'))
        );
        let opened_group = matches!(prev, Some('[' | '(' | '{'))
            && next.is_some_and(|character| !character.is_ascii_digit())
            && chars[i..]
                .iter()
                .any(|character| matches!(character, ']' | ')' | '}'));
        let closed_after = matches!(next, Some(']' | ')' | '}'));
        let separated = matches!(prev, Some('-' | '\u{2013}' | '\u{2014}' | '_'));
        let whole_name = prev.is_none() && next.is_none();
        let trailing = prev.is_some_and(char::is_whitespace) && next.is_none();
        let leading = prev.is_none() && next.is_some_and(char::is_whitespace);
        let (score, allowed) = if wrapped {
            (3u8, (1877..=2200).contains(&year))
        } else if closed_after || opened_group || separated || whole_name {
            (2, (1877..=2200).contains(&year))
        } else if trailing || leading {
            (1, (1900..=2030).contains(&year))
        } else {
            continue;
        };
        if !allowed {
            continue;
        }
        if best.is_none_or(|(best_score, _)| score > best_score) {
            best = Some((score, year));
        }
    }
    best.map(|(_, year)| year)
}

/// Directory-name year evidence including format words (`Title 2026 FLAC`).
#[must_use]
pub fn parse_directory_year(name: &str) -> Option<u16> {
    if let Some(year) = parse_year_from_name(name) {
        return Some(year);
    }
    let bytes = name.as_bytes();
    let mut dotted_year: Option<u16> = None;
    let mut index = 0usize;
    while index + 4 <= bytes.len() {
        if bytes[index..index + 4].iter().all(u8::is_ascii_digit)
            && (index == 0 || !bytes[index - 1].is_ascii_digit())
            && (index + 4 == bytes.len() || !bytes[index + 4].is_ascii_digit())
            && let Ok(year) = name[index..index + 4].parse::<u16>()
            && (1900..=2030).contains(&year)
        {
            let prev_boundary =
                index == 0 || matches!(bytes[index - 1], b'.' | b'_' | b' ' | b'[' | b'(' | b'{');
            let next_boundary = index + 4 == bytes.len()
                || matches!(bytes[index + 4], b'.' | b'_' | b' ' | b']' | b')' | b'}');
            let tail = &name[index + 4..];
            let date_like = tail.starts_with('.')
                && tail[1..].split_once('.').is_some_and(|(month, day)| {
                    month.len() <= 2
                        && day.len() >= 2
                        && month.bytes().all(|byte| byte.is_ascii_digit())
                        && day[..2.min(day.len())]
                            .bytes()
                            .all(|byte| byte.is_ascii_digit())
                });
            if prev_boundary && next_boundary && !date_like {
                dotted_year = Some(year);
            }
            index += 4;
        } else {
            index += 1;
        }
    }
    if let Some(year) = dotted_year {
        return Some(year);
    }
    let tokens: Vec<&str> = name.split_whitespace().collect();
    for (index, token) in tokens.iter().enumerate() {
        let Some(next) = tokens.get(index + 1) else {
            continue;
        };
        let next_lower = next.to_ascii_lowercase();
        let format_follows = [
            "flac", "mp3", "wav", "aac", "ogg", "opus", "alac", "web", "cd", "vinyl", "kbps",
            "lossless", "24-", "16-", "24bit", "16bit", "320",
        ]
        .iter()
        .any(|marker| next_lower.contains(marker));
        if format_follows
            && token.len() == 4
            && token.bytes().all(|byte| byte.is_ascii_digit())
            && let Ok(year) = token.parse::<u16>()
            && (1900..=2030).contains(&year)
        {
            return Some(year);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_artist_parenthesised_year_title_shapes() {
        let bad =
            DirectoryNameParser::parse("Bad English (1989) Price of Love {1990, UK, 655676 2}");
        assert_eq!(bad.artist.as_deref(), Some("Bad English"));
        assert_eq!(bad.title.as_deref(), Some("Price of Love"));
        assert_eq!(bad.year, Some(1989));

        let bev =
            DirectoryNameParser::parse("Beverley Craven (1993) Love Scenes {1993, UK, 659595 2}");
        assert_eq!(bev.artist.as_deref(), Some("Beverley Craven"));
        assert_eq!(bev.title.as_deref(), Some("Love Scenes"));

        let leading = DirectoryNameParser::parse("(2024) Artist - Some Album");
        assert_eq!(leading.artist.as_deref(), Some("Artist"));
        assert_eq!(leading.title.as_deref(), Some("Some Album"));
        assert_eq!(leading.year, Some(2024));
    }
}
