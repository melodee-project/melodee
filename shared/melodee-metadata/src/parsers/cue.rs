//! CUE sheets: descriptive claims plus structural facts, never split authority.

use crate::model::{
    Capability, Claim, CueStructure, CueTrackStructure, Detection, Diagnostic, FieldKey, FieldKind,
    Location, MAX_CUE_TRACKS, MAX_LINE_CHARS, MetadataParser, ParseContext, ParseOutput,
    ParserDescriptor, ParserInput, Severity, SourceClass, Structure, TrackRef,
};
type Track = CueTrackStructure;
use crate::util::{clean_text, parse_year, quoted, quoted_span, safe_relative_path};

static CAPABILITIES: [Capability; 1] = [Capability::Metadata];
static EXTENSIONS: [&str; 1] = ["cue"];
static APPLICATIONS: [&str; 3] = ["Exact Audio Copy", "XLD", "generic CUE"];
static VERSIONS: [&str; 1] = ["CUE sheet"];
static FIELDS: [&str; 8] = [
    "release title",
    "release artist",
    "year",
    "genre",
    "track title",
    "track artist",
    "file",
    "index",
];
static DESCRIPTOR: ParserDescriptor = ParserDescriptor {
    id: "cue",
    family: "cue",
    description: "CUE sheet descriptive fields and CD-frame structure",
    extensions: &EXTENSIONS,
    applications: &APPLICATIONS,
    supported_versions: &VERSIONS,
    fields: &FIELDS,
    capabilities: &CAPABILITIES,
    priority: 90,
    fallback: false,
};

/// CUE parser.
#[derive(Debug, Clone, Copy, Default)]
pub struct CueParser;

impl MetadataParser for CueParser {
    fn descriptor(&self) -> &'static ParserDescriptor {
        &DESCRIPTOR
    }

    fn detect(&self, input: &ParserInput<'_>) -> Detection {
        let mut track = false;
        let mut cue_word = false;
        for line in input.text.lines().take(400) {
            let line = line.trim().trim_start_matches('\u{feff}');
            let upper = line.to_ascii_uppercase();
            if upper.starts_with("TRACK ")
                && upper
                    .split_whitespace()
                    .nth(2)
                    .is_some_and(|kind| kind == "AUDIO" || kind == "MODE1/2352")
            {
                track = true;
            }
            if upper.starts_with("FILE ")
                || upper.starts_with("REM DATE")
                || upper.starts_with("PERFORMER ")
                || upper.starts_with("INDEX 01")
            {
                cue_word = true;
            }
        }
        if track && cue_word {
            Detection::strong("CUE sheet", None, true, 100, "FILE/TRACK/INDEX structure")
        } else {
            Detection::absent()
        }
    }

    #[allow(clippy::too_many_lines)]
    fn parse(&self, input: &ParserInput<'_>, _context: &ParseContext<'_>) -> ParseOutput {
        let mut out = ParseOutput::default();
        let mut title: Option<(String, u32)> = None;
        let mut performer: Option<(String, u32)> = None;
        let mut year: Option<(u16, u32)> = None;
        let mut genre: Option<(String, u32)> = None;
        let mut disc: Option<u16> = None;
        let mut tracks: Vec<Track> = Vec::new();
        let mut current: Option<Track> = None;
        let mut current_file: Option<String> = None;
        let mut current_file_safe = true;
        let mut files = Vec::new();
        let mut last_index: Option<u64> = None;
        let mut file_segments: Vec<Option<String>> = Vec::new();

        for (index, raw) in input.text.lines().enumerate() {
            let line_number = u32::try_from(index + 1).unwrap_or(u32::MAX);
            if raw.chars().count() > MAX_LINE_CHARS {
                out.diagnostics.push(
                    Diagnostic::new(
                        "LINE_TOO_LONG",
                        Severity::Error,
                        "a CUE line exceeds the accepted length and was ignored",
                    )
                    .at(Location::Line { line: line_number }),
                );
                continue;
            }
            let line = raw.trim().trim_start_matches('\u{feff}');
            if line.is_empty() {
                continue;
            }
            let upper = line.to_ascii_uppercase();
            if upper.starts_with("REM ") {
                let rest = line[4..].trim();
                let mut parts = rest.splitn(2, char::is_whitespace);
                let keyword = parts.next().unwrap_or_default().to_ascii_uppercase();
                let value = parts.next().unwrap_or_default().trim();
                if keyword == "DATE" {
                    if let Some(parsed) = parse_year(value.trim_matches('"')) {
                        if year.is_none() {
                            year = Some((parsed, line_number));
                        }
                    } else if !value.is_empty() {
                        out.diagnostics.push(
                            Diagnostic::new(
                                "CUE_DATE_INVALID",
                                Severity::Warning,
                                "REM DATE is not a four-digit release year",
                            )
                            .at(Location::Line { line: line_number }),
                        );
                    }
                } else if keyword == "GENRE"
                    && let Some(value) = clean_text(value.trim_matches('"'))
                {
                    genre.get_or_insert((value, line_number));
                } else if keyword == "DISCNUMBER"
                    && let Ok(parsed) = value.trim_matches('"').parse::<u16>()
                    && (1..=1_000).contains(&parsed)
                {
                    disc.get_or_insert(parsed);
                }
                continue;
            }
            if upper.starts_with("FILE ") {
                let raw_file = line[5..].trim();
                let name = quoted(raw_file).unwrap_or_else(|| {
                    raw_file
                        .split_whitespace()
                        .next()
                        .unwrap_or_default()
                        .trim_matches('"')
                        .to_owned()
                });
                match safe_relative_path(&name) {
                    Ok(safe) => {
                        current_file = Some(safe.clone());
                        current_file_safe = true;
                        files.push(safe);
                    }
                    Err(reason) => {
                        current_file = None;
                        current_file_safe = false;
                        out.diagnostics.push(
                            Diagnostic::new(
                                "UNSAFE_REFERENCE",
                                Severity::Warning,
                                format!("CUE FILE reference was not used: {reason}"),
                            )
                            .at(Location::Line { line: line_number }),
                        );
                    }
                }
                last_index = None;
                continue;
            }
            if upper.starts_with("TRACK ") {
                if let Some(track) = current.take() {
                    file_segments.push(track.file.clone());
                    tracks.push(track);
                }
                if tracks.len() >= MAX_CUE_TRACKS {
                    out.diagnostics.push(
                        Diagnostic::new(
                            "LIMIT_EXCEEDED",
                            Severity::Error,
                            format!("CUE exceeds the {MAX_CUE_TRACKS}-track limit"),
                        )
                        .at(Location::Line { line: line_number }),
                    );
                    break;
                }
                let Some(number) = line[6..]
                    .split_whitespace()
                    .next()
                    .and_then(|value| value.parse::<u16>().ok())
                else {
                    out.diagnostics.push(
                        Diagnostic::new(
                            "CUE_TRACK_NUMBER_INVALID",
                            Severity::Error,
                            "TRACK number is missing or invalid; later tracks were not parsed",
                        )
                        .at(Location::Line { line: line_number }),
                    );
                    break;
                };
                if number == 0 || number > 5_000 {
                    out.diagnostics.push(
                        Diagnostic::new(
                            "CUE_TRACK_NUMBER_INVALID",
                            Severity::Error,
                            "TRACK number is outside 1..=5000",
                        )
                        .at(Location::Line { line: line_number }),
                    );
                    continue;
                }
                current = Some(Track {
                    number,
                    title: None,
                    performer: None,
                    file: current_file.clone(),
                    index00_frames: None,
                    index01_frames: None,
                    file_safe: current_file_safe,
                });
                continue;
            }
            if upper.starts_with("INDEX ") {
                let mut parts = line.split_whitespace();
                let _ = parts.next();
                let index_number = parts.next().and_then(|value| value.parse::<u8>().ok());
                let time = parts.next();
                let frames = time.and_then(parse_cue_frames);
                let Some(track) = current.as_mut() else {
                    out.diagnostics.push(
                        Diagnostic::new(
                            "CUE_INDEX_WITHOUT_TRACK",
                            Severity::Error,
                            "INDEX appears before any TRACK entry",
                        )
                        .at(Location::Line { line: line_number }),
                    );
                    continue;
                };
                let (Some(kind), Some(frames)) = (index_number, frames) else {
                    out.diagnostics.push(
                        Diagnostic::new(
                            "CUE_INDEX_INVALID",
                            Severity::Error,
                            "INDEX number or mm:ss:ff time is invalid",
                        )
                        .at(Location::Line { line: line_number }),
                    );
                    continue;
                };
                if kind == 0 {
                    track.index00_frames = Some(frames);
                } else if kind == 1 {
                    if track.index01_frames.is_some() {
                        out.diagnostics.push(
                            Diagnostic::new(
                                "CUE_INDEX_REPEATED",
                                Severity::Warning,
                                "TRACK has more than one INDEX 01; the first was kept",
                            )
                            .at(Location::Line { line: line_number }),
                        );
                    } else {
                        track.file.clone_from(&current_file);
                        track.file_safe = current_file_safe;
                        track.index01_frames = Some(frames);
                    }
                    if let Some(previous) = last_index
                        && frames <= previous
                    {
                        out.diagnostics.push(
                            Diagnostic::new(
                                "CUE_INDEX_NOT_INCREASING",
                                Severity::Warning,
                                "INDEX 01 is not strictly increasing; splitting requires validation",
                            )
                            .at(Location::Line { line: line_number }),
                        );
                    }
                    last_index = Some(frames);
                }
                continue;
            }
            if upper.starts_with("TITLE ") {
                if let Some(value) = quoted_span(&line[6..]) {
                    if let Some(track) = current.as_mut() {
                        if track.title.is_none() {
                            track.title = Some(value);
                        }
                    } else if title.is_none() {
                        title = Some((value, line_number));
                    }
                } else {
                    out.diagnostics.push(
                        Diagnostic::new(
                            "CUE_TITLE_INVALID",
                            Severity::Warning,
                            "TITLE is empty or cannot be salvaged",
                        )
                        .at(Location::Line { line: line_number }),
                    );
                }
                continue;
            }
            if upper.starts_with("PERFORMER ")
                && let Some(value) = quoted_span(&line[10..])
            {
                if let Some(track) = current.as_mut() {
                    track.performer.get_or_insert(value);
                } else {
                    performer.get_or_insert((value, line_number));
                }
            }
        }
        if let Some(track) = current {
            file_segments.push(track.file.clone());
            tracks.push(track);
        }

        let mut per_file_counts: std::collections::BTreeMap<String, u16> =
            std::collections::BTreeMap::new();
        for file in file_segments.iter().flatten() {
            *per_file_counts.entry(file.clone()).or_insert(0) += 1;
        }
        let first_file = file_segments.first().cloned().flatten();
        let single_file = first_file.is_some()
            && file_segments
                .iter()
                .filter(|file| **file == first_file)
                .count()
                > 1;
        let mut per_file_ordinals: std::collections::BTreeMap<String, u16> =
            std::collections::BTreeMap::new();
        let source = "cue";
        if let Some((value, line)) = &title {
            out.claims.push(Claim::text(
                FieldKey::Release(FieldKind::ReleaseTitle),
                value.clone(),
                SourceClass::Cue,
                source,
                Location::Line { line: *line },
            ));
        }
        if let Some((value, line)) = &performer {
            out.claims.push(Claim::text(
                FieldKey::Release(FieldKind::ReleaseArtist),
                value.clone(),
                SourceClass::Cue,
                source,
                Location::Line { line: *line },
            ));
        }
        if let Some((value, line)) = &year {
            out.claims.push(Claim::year(
                FieldKey::Release(FieldKind::ReleaseYear),
                *value,
                SourceClass::Cue,
                source,
                Location::Line { line: *line },
            ));
        }
        if let Some((value, line)) = &genre {
            out.claims.push(Claim::text(
                FieldKey::Release(FieldKind::Genre),
                value.clone(),
                SourceClass::Cue,
                source,
                Location::Line { line: *line },
            ));
        }
        for track in &tracks {
            let segment = track.file.as_ref().and_then(|file| {
                if per_file_counts.get(file).copied().unwrap_or(0) > 1 {
                    let ord = per_file_ordinals.entry(file.clone()).or_insert(0);
                    *ord = ord.saturating_add(1);
                    Some(*ord)
                } else {
                    None
                }
            });
            let reference = TrackRef {
                disc,
                number: Some(track.number),
                file: track.file.clone(),
                segment,
            };
            if let Some(title) = &track.title {
                out.claims.push(Claim::text(
                    FieldKey::Track {
                        track: reference.clone(),
                        field: FieldKind::TrackTitle,
                    },
                    title.clone(),
                    SourceClass::Cue,
                    source,
                    Location::File,
                ));
            }
            if let Some(performer) = &track.performer {
                out.claims.push(Claim::text(
                    FieldKey::Track {
                        track: reference.clone(),
                        field: FieldKind::TrackArtist,
                    },
                    performer.clone(),
                    SourceClass::Cue,
                    source,
                    Location::File,
                ));
            }
            if let Some(file) = &track.file {
                out.claims.push(Claim::text(
                    FieldKey::Track {
                        track: reference.clone(),
                        field: FieldKind::TrackFile,
                    },
                    file.clone(),
                    SourceClass::Cue,
                    source,
                    Location::File,
                ));
            }
        }
        if tracks.is_empty() {
            out.diagnostics.push(Diagnostic::new(
                "CUE_NO_TRACKS",
                Severity::Error,
                "CUE sheet has no usable TRACK entries",
            ));
        }
        for track in &tracks {
            if track.index01_frames.is_none() {
                out.diagnostics.push(
                    Diagnostic::new(
                        "CUE_INDEX_MISSING",
                        Severity::Warning,
                        format!("Track {} has no usable INDEX 01", track.number),
                    )
                    .at(Location::File),
                );
            }
        }
        out.structure = Structure::Cue(CueStructure {
            title: title.map(|(value, _)| value),
            performer: performer.map(|(value, _)| value),
            year: year.map(|(value, _)| value),
            files,
            tracks: tracks
                .into_iter()
                .map(|track| CueTrackStructure {
                    number: track.number,
                    title: track.title,
                    performer: track.performer,
                    file: track.file,
                    index00_frames: track.index00_frames,
                    index01_frames: track.index01_frames,
                    file_safe: track.file_safe,
                })
                .collect(),
            single_file,
        });
        out
    }
}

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

// Keep the private helper name usable for compatibility with older import paths
// without exposing a second parser.
#[allow(dead_code)]
const _: fn(&str) -> Option<u64> = parse_cue_frames;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn binds_eac_gaps_appended_tracks_to_their_index01_file() {
        let cue = concat!(
            "TITLE \"East Meets West\"\n",
            "PERFORMER \"Ahmed Abdul-Malik\"\n",
            "REM DATE \"1959\"\n",
            "FILE \"01 - E-lail (The Night).flac\" WAVE\n",
            "  TRACK 01 AUDIO\n",
            "    TITLE \"E-lail (The Night)\"\n",
            "    INDEX 01 00:00:00\n",
            "  TRACK 02 AUDIO\n",
            "    TITLE \"La Ibky (Don't Cry)\"\n",
            "    INDEX 00 04:19:25\n",
            "FILE \"02 - La Ibky (Don't Cry).flac\" WAVE\n",
            "    INDEX 01 00:00:00\n",
        );
        let output = CueParser.parse(
            &ParserInput {
                name: "East Meets West.cue",
                extension: "cue",
                text: cue,
                role: crate::model::InputRole::Ordinary,
            },
            &ParseContext::default(),
        );
        let Structure::Cue(structure) = output.structure else {
            panic!("expected cue structure");
        };
        assert!(!structure.single_file);
        assert_eq!(structure.tracks.len(), 2);
        assert_eq!(
            structure.tracks[0].file.as_deref(),
            Some("01 - E-lail (The Night).flac")
        );
        assert_eq!(
            structure.tracks[1].file.as_deref(),
            Some("02 - La Ibky (Don't Cry).flac")
        );
    }
}
