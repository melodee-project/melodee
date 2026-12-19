//! Bounded, resilient CUE sheet parsing (ADR-0090, ADR-0094).

use std::path::Path;

use crate::ingest::source::SourceError;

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
    /// Parse through the shared metadata engine so ingestion and diagnostics
    /// use the same bounded CUE parser. Descriptive claims are produced by that
    /// engine; this adapter exposes only the structural facts ingestion needs
    /// for technical split validation.
    pub fn parse(input: &str) -> Result<CueSheet, SourceError> {
        let registry = melodee_metadata::Registry::production();
        let parsed = melodee_metadata::parse_bytes(
            &registry,
            "input.cue",
            input.as_bytes(),
            melodee_metadata::InputRole::Ordinary,
            &melodee_metadata::ParseContext::default(),
            Some("cue"),
        )
        .map_err(|_| malformed("cue", 0, "shared CUE parser unavailable"))?;
        let melodee_metadata::Structure::Cue(structure) = parsed.structure else {
            return Err(malformed("cue", 0, "CUE structure was not produced"));
        };
        if structure.tracks.is_empty() {
            return Err(malformed("cue", 0, "no TRACK entries"));
        }
        let tracks: Vec<CueTrack> = structure
            .tracks
            .into_iter()
            .map(|track| CueTrack {
                number: track.number,
                title: track.title,
                performer: track.performer,
                file: track.file.and_then(|file| {
                    Path::new(&file)
                        .file_name()
                        .map(|name| name.to_string_lossy().to_string())
                }),
                index01_frames: track.index01_frames,
            })
            .collect();
        Ok(CueSheet {
            title: structure.title,
            performer: structure.performer,
            year: structure.year,
            single_file: structure.single_file,
            tracks,
        })
    }
}

fn malformed(kind: &'static str, line_number: usize, detail: &str) -> SourceError {
    SourceError::Malformed {
        kind,
        detail: format!("line {}: {detail}", line_number.saturating_add(1)),
    }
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
