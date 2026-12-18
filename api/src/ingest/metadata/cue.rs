//! Bounded, resilient CUE sheet parsing (ADR-0090, ADR-0094).

use std::path::Path;

use crate::ingest::source::{MAX_CUE_TRACKS, MAX_LINE_CHARS, SourceError};

/// A CUE sheet (metadata evidence only).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CueSheet {
    /// Album title.
    pub title: Option<String>,
    /// Album performer.
    pub performer: Option<String>,
    /// `REM DATE` value.
    pub year: Option<u16>,
    /// Tracks in sheet order.
    pub tracks: Vec<CueTrack>,
    /// True when several TRACK entries share one FILE (segment extraction not
    /// applied to separate files yet).
    pub single_file: bool,
}

/// One CUE track.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CueTrack {
    /// Number from `TRACK`.
    pub number: u16,
    /// Track title.
    pub title: Option<String>,
    /// Track performer.
    pub performer: Option<String>,
    /// Referenced file name (basename only for matching).
    pub file: Option<String>,
    /// `INDEX 01` position in CD frames (75 frames per second).
    pub index01_frames: Option<u64>,
}

/// Focused CUE sheet parser component.
#[derive(Debug, Clone, Copy, Default)]
pub struct CueSheetParser;

impl CueSheetParser {
    /// Parse a bounded CUE sheet, salvaging valid TRACK numbers/dates when a
    /// metadata line (TITLE/PERFORMER) is malformed or truncated.
    #[allow(clippy::too_many_lines)]
    pub fn parse(input: &str) -> Result<CueSheet, SourceError> {
        let mut sheet = CueSheet::default();
        let mut current: Option<CueTrack> = None;
        let mut files_per_track: Vec<Option<String>> = Vec::new();
        let mut current_file: Option<String> = None;
        for (line_number, raw) in input.lines().enumerate() {
            if raw.chars().count() > MAX_LINE_CHARS {
                return Err(malformed("cue", line_number, "line too long"));
            }
            let line = raw.trim().trim_start_matches('\u{feff}');
            if line.is_empty() {
                continue;
            }
            let upper = line.to_ascii_uppercase();
            if upper.starts_with("REM DATE") {
                if sheet.year.is_none()
                    && let Some(value) = line.split_whitespace().nth(2)
                    && let Some(year) = parse_year(value.trim_matches('"'))
                {
                    sheet.year = Some(year);
                }
            } else if upper.starts_with("FILE ") {
                let file = quoted_or_unquoted(&line[5..]);
                let base = Path::new(&file)
                    .file_name()
                    .map(|name| name.to_string_lossy().to_string());
                current_file = base;
            } else if upper.starts_with("TRACK ") {
                if let Some(track) = current.take() {
                    files_per_track.push(track.file.clone());
                    sheet.tracks.push(track);
                    if sheet.tracks.len() > MAX_CUE_TRACKS {
                        return Err(malformed("cue", line_number, "too many tracks"));
                    }
                }
                let number = line[6..]
                    .split_whitespace()
                    .next()
                    .and_then(|value| value.parse::<u16>().ok())
                    .ok_or_else(|| malformed("cue", line_number, "invalid TRACK number"))?;
                if number == 0 || number > 5_000 {
                    return Err(malformed("cue", line_number, "TRACK number out of range"));
                }
                current = Some(CueTrack {
                    number,
                    title: None,
                    performer: None,
                    file: current_file.clone(),
                    index01_frames: None,
                });
            } else if upper.starts_with("INDEX ") {
                let mut parts = line.split_whitespace();
                let _keyword = parts.next();
                let index_number = parts
                    .next()
                    .and_then(|value| value.parse::<u8>().ok())
                    .ok_or_else(|| malformed("cue", line_number, "invalid INDEX number"))?;
                let time = parts
                    .next()
                    .ok_or_else(|| malformed("cue", line_number, "missing INDEX time"))?;
                let frames = parse_cue_frames(time)
                    .ok_or_else(|| malformed("cue", line_number, "invalid INDEX time"))?;
                let track = current
                    .as_mut()
                    .ok_or_else(|| malformed("cue", line_number, "INDEX appears before TRACK"))?;
                if index_number == 1 {
                    track.index01_frames = Some(frames);
                }
            } else if upper.starts_with("TITLE ") {
                if let Some(value) = quote_metadata_value(&line[6..]) {
                    if let Some(track) = current.as_mut() {
                        if track.title.is_none() {
                            track.title = Some(value);
                        }
                    } else if sheet.title.is_none() {
                        sheet.title = Some(value);
                    }
                }
            } else if upper.starts_with("PERFORMER ")
                && let Some(value) = quote_metadata_value(&line[10..])
            {
                if let Some(track) = current.as_mut() {
                    if track.performer.is_none() {
                        track.performer = Some(value);
                    }
                } else if sheet.performer.is_none() {
                    sheet.performer = Some(value);
                }
            }
        }
        if let Some(track) = current.take() {
            files_per_track.push(track.file.clone());
            sheet.tracks.push(track);
        }
        if sheet.tracks.is_empty() {
            return Err(malformed("cue", 0, "no TRACK entries"));
        }
        if files_per_track.first().is_some_and(Option::is_some) {
            let first = files_per_track.first().cloned().flatten();
            sheet.single_file = files_per_track
                .iter()
                .filter(|file| **file == first)
                .count()
                > 1;
        }
        Ok(sheet)
    }
}

fn quote_metadata_value(input: &str) -> Option<String> {
    if let Ok(value) = quoted(input, 0) {
        return Some(value);
    }
    // Salvage truncated/unterminated metadata lines by taking the text after the
    // opening quote, bounded by line length.
    let trimmed = input.trim();
    let rest = trimmed.strip_prefix('"')?;
    let value = rest.trim_end_matches('"').trim();
    if value.is_empty() || value.chars().count() > MAX_LINE_CHARS {
        None
    } else {
        Some(value.to_owned())
    }
}

fn quoted_or_unquoted(input: &str) -> String {
    quoted(input, 0).unwrap_or_else(|_| {
        input
            .trim()
            .trim_matches('"')
            .rsplit_once(char::is_whitespace)
            .map_or_else(
                || input.trim().trim_matches('"').to_owned(),
                |(head, _)| head.to_owned(),
            )
    })
}

fn quoted(input: &str, line_number: usize) -> Result<String, SourceError> {
    let input = input.trim();
    if input.len() < 2 || !input.starts_with('"') {
        return Err(malformed("cue", line_number, "expected a quoted value"));
    }
    let mut out = String::new();
    let mut escaped = false;
    for character in input[1..].chars() {
        if escaped {
            out.push(character);
            escaped = false;
        } else if character == '\\' {
            escaped = true;
        } else if character == '"' {
            return Ok(out);
        } else {
            out.push(character);
        }
        if out.chars().count() > MAX_LINE_CHARS {
            return Err(malformed("cue", line_number, "quoted value too long"));
        }
    }
    Err(malformed("cue", line_number, "unterminated quote"))
}

fn malformed(kind: &'static str, line_number: usize, detail: &str) -> SourceError {
    SourceError::Malformed {
        kind,
        detail: format!("line {}: {detail}", line_number.saturating_add(1)),
    }
}

fn parse_year(value: &str) -> Option<u16> {
    let head = value
        .trim()
        .split(['-', '/', 'T', ' '])
        .next()
        .unwrap_or_default();
    if head.len() != 4 || !head.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let year: u16 = head.parse().ok()?;
    (1877..=2200).contains(&year).then_some(year)
}

/// Parse a CUE `mm:ss:ff` time into CD frames (75 frames per second).
fn parse_cue_frames(value: &str) -> Option<u64> {
    let mut parts = value.split(':');
    let minutes: u64 = parts.next()?.parse().ok()?;
    let seconds: u64 = parts.next()?.parse().ok()?;
    let frames: u64 = parts.next()?.parse().ok()?;
    if parts.next().is_some() || minutes > 100_000 || seconds >= 60 || frames >= 75 {
        return None;
    }
    Some(
        (minutes.saturating_mul(60).saturating_add(seconds))
            .saturating_mul(75)
            .saturating_add(frames),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn salvages_track_numbers_when_a_metadata_line_is_truncated() {
        let cue = "PERFORMER \"Artist\"\nTITLE \"Album\"\nFILE \"album.flac\" WAVE\n  TRACK 01 AUDIO\n    TITLE \"One\n    INDEX 01 00:00:00\n  TRACK 02 AUDIO\n    TITLE \"Two\"\n    INDEX 01 03:00:00\n";
        let sheet = CueSheetParser::parse(cue).expect("parse");
        assert!(sheet.single_file);
        assert_eq!(sheet.tracks.len(), 2);
        assert_eq!(sheet.tracks[0].number, 1);
        assert_eq!(sheet.tracks[1].number, 2);
        assert_eq!(sheet.tracks[1].title.as_deref(), Some("Two"));
    }

    #[test]
    fn still_rejects_missing_track_entries() {
        assert!(CueSheetParser::parse("TITLE \"No tracks\"").is_err());
    }
}
