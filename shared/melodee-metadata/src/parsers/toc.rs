//! CDRDAO .toc disc-layout and CD-TEXT parser.

use crate::model::{
    Capability, Claim, Detection, Diagnostic, FieldKey, FieldKind, Location, MAX_CUE_TRACKS,
    MAX_LINE_CHARS, MetadataParser, ParseContext, ParseOutput, ParserDescriptor, ParserInput,
    Severity, SourceClass, TrackRef,
};
use crate::util::{quoted, safe_relative_path};

static CAPABILITIES: [Capability; 1] = [Capability::Metadata];
static EXTENSIONS: [&str; 1] = ["toc"];
static APPLICATIONS: [&str; 2] = ["cdrdao", "whipper"];
static VERSIONS: [&str; 1] = ["CDRDAO TOC"];
static FIELDS: [&str; 5] = [
    "release title",
    "release artist",
    "track title",
    "track artist",
    "file",
];
static DESCRIPTOR: ParserDescriptor = ParserDescriptor {
    id: "toc",
    family: "cue",
    description: "CDRDAO TOC disc layout and CD-TEXT fields",
    extensions: &EXTENSIONS,
    applications: &APPLICATIONS,
    supported_versions: &VERSIONS,
    fields: &FIELDS,
    capabilities: &CAPABILITIES,
    priority: 85,
    fallback: false,
};

/// CDRDAO `.toc` parser.
#[derive(Debug, Clone, Copy, Default)]
pub struct TocParser;

impl MetadataParser for TocParser {
    fn descriptor(&self) -> &'static ParserDescriptor {
        &DESCRIPTOR
    }

    fn detect(&self, input: &ParserInput<'_>) -> Detection {
        let mut has_mode = false;
        let mut has_track = false;
        for line in input.text.lines().take(100) {
            let trimmed = line.trim().trim_start_matches('\u{feff}');
            let upper = trimmed.to_ascii_uppercase();
            if upper == "CD_DA" || upper == "CD_ROM" || upper == "CD_ROM_XA" {
                has_mode = true;
            }
            if upper == "TRACK AUDIO" || upper.starts_with("TRACK AUDIO ") {
                has_track = true;
            }
        }
        if has_mode && has_track {
            Detection::strong("CDRDAO TOC", None, true, 94, "CD_DA/TRACK AUDIO layout")
        } else {
            Detection::absent()
        }
    }

    fn parse(&self, input: &ParserInput<'_>, _context: &ParseContext<'_>) -> ParseOutput {
        let mut out = ParseOutput::default();
        let mut track_num = 0_u16;
        let mut in_track = false;
        let mut title: Option<(String, u32)> = None;
        let mut performer: Option<(String, u32)> = None;
        let mut track_title: Option<(String, u32)> = None;
        let mut track_performer: Option<(String, u32)> = None;
        let mut track_file: Option<(String, u32)> = None;

        for (index, raw) in input.text.lines().enumerate() {
            let line_number = u32::try_from(index + 1).unwrap_or(u32::MAX);
            if raw.chars().count() > MAX_LINE_CHARS {
                out.diagnostics.push(
                    Diagnostic::new(
                        "LINE_TOO_LONG",
                        Severity::Warning,
                        "a TOC line exceeds the accepted length and was ignored",
                    )
                    .at(Location::Line { line: line_number }),
                );
                continue;
            }
            let line = raw.trim().trim_start_matches('\u{feff}');
            if line.is_empty() || line.starts_with("//") {
                continue;
            }
            let upper = line.to_ascii_uppercase();
            if upper == "TRACK AUDIO" || upper.starts_with("TRACK AUDIO ") {
                if in_track {
                    flush_toc_track(
                        &mut out,
                        track_num,
                        track_title.take(),
                        track_performer.take(),
                        track_file.take(),
                    );
                }
                if usize::from(track_num) >= MAX_CUE_TRACKS {
                    out.diagnostics.push(Diagnostic::new(
                        "LIMIT_EXCEEDED",
                        Severity::Error,
                        format!("TOC exceeds the {MAX_CUE_TRACKS}-track limit"),
                    ));
                    in_track = false;
                    break;
                }
                in_track = true;
                track_num = track_num.saturating_add(1);
                continue;
            }
            if let Some(rest) = line.strip_prefix("TITLE ")
                && let Some(val) = quoted(rest)
            {
                if in_track {
                    track_title.get_or_insert((val, line_number));
                } else {
                    title.get_or_insert((val, line_number));
                }
                continue;
            }
            if let Some(rest) = line.strip_prefix("PERFORMER ")
                && let Some(val) = quoted(rest)
            {
                if in_track {
                    track_performer.get_or_insert((val, line_number));
                } else {
                    performer.get_or_insert((val, line_number));
                }
                continue;
            }
            if in_track
                && (upper.starts_with("FILE ") || upper.starts_with("AUDIOFILE "))
                && let Some(raw_file) = line.split_once(char::is_whitespace).map(|(_, r)| r)
                && let Some(name) = quoted(raw_file)
            {
                match safe_relative_path(&name) {
                    Ok(safe) => {
                        track_file.get_or_insert((safe, line_number));
                    }
                    Err(reason) => out.diagnostics.push(
                        Diagnostic::new(
                            "UNSAFE_REFERENCE",
                            Severity::Warning,
                            format!("TOC FILE reference was not used: {reason}"),
                        )
                        .at(Location::Line { line: line_number }),
                    ),
                }
            }
        }
        if in_track {
            flush_toc_track(
                &mut out,
                track_num,
                track_title,
                track_performer,
                track_file,
            );
        }
        if let Some((val, line)) = title {
            out.claims.push(Claim::text(
                FieldKey::Release(FieldKind::ReleaseTitle),
                val,
                SourceClass::Cue,
                "toc",
                Location::Line { line },
            ));
        }
        if let Some((val, line)) = performer {
            out.claims.push(Claim::text(
                FieldKey::Release(FieldKind::ReleaseArtist),
                val,
                SourceClass::Cue,
                "toc",
                Location::Line { line },
            ));
        }
        out
    }
}

fn flush_toc_track(
    out: &mut ParseOutput,
    number: u16,
    title: Option<(String, u32)>,
    performer: Option<(String, u32)>,
    file: Option<(String, u32)>,
) {
    let reference = TrackRef {
        disc: None,
        number: Some(number),
        file: file.as_ref().map(|(f, _)| f.clone()),
        segment: None,
    };
    if let Some((val, line)) = title {
        out.claims.push(Claim::text(
            FieldKey::Track {
                track: reference.clone(),
                field: FieldKind::TrackTitle,
            },
            val,
            SourceClass::Cue,
            "toc",
            Location::Line { line },
        ));
    }
    if let Some((val, line)) = performer {
        out.claims.push(Claim::text(
            FieldKey::Track {
                track: reference.clone(),
                field: FieldKind::TrackArtist,
            },
            val,
            SourceClass::Cue,
            "toc",
            Location::Line { line },
        ));
    }
    if let Some((val, line)) = file {
        out.claims.push(Claim::text(
            FieldKey::Track {
                track: reference,
                field: FieldKind::TrackFile,
            },
            val,
            SourceClass::Cue,
            "toc",
            Location::Line { line },
        ));
    }
}
