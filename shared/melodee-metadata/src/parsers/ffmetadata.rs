//! FFmetadata (;FFMETADATA1) release and chapter parser.

use crate::model::{
    Capability, Claim, Detection, Diagnostic, FieldKey, FieldKind, Location, MAX_CUE_TRACKS,
    MAX_LINE_CHARS, MetadataParser, ParseContext, ParseOutput, ParserDescriptor, ParserInput,
    Severity, SourceClass, TrackRef,
};
use crate::util::{clean_text, parse_year};

static CAPABILITIES: [Capability; 1] = [Capability::Metadata];
static EXTENSIONS: [&str; 2] = ["ffmeta", "txt"];
static APPLICATIONS: [&str; 1] = ["FFmpeg FFmetadata"];
static VERSIONS: [&str; 1] = ["FFMETADATA1"];
static FIELDS: [&str; 6] = [
    "release title",
    "release artist",
    "year",
    "genre",
    "track position",
    "track title",
];
static DESCRIPTOR: ParserDescriptor = ParserDescriptor {
    id: "ffmetadata",
    family: "ffmetadata",
    description: "FFmpeg FFMETADATA1 global tags and [CHAPTER] track entries",
    extensions: &EXTENSIONS,
    applications: &APPLICATIONS,
    supported_versions: &VERSIONS,
    fields: &FIELDS,
    capabilities: &CAPABILITIES,
    priority: 72,
    fallback: false,
};

/// FFmpeg FFmetadata parser.
#[derive(Debug, Clone, Copy, Default)]
pub struct FfmetadataParser;

impl MetadataParser for FfmetadataParser {
    fn descriptor(&self) -> &'static ParserDescriptor {
        &DESCRIPTOR
    }

    fn detect(&self, input: &ParserInput<'_>) -> Detection {
        let first = input
            .text
            .lines()
            .map(|l| l.trim().trim_start_matches('\u{feff}'))
            .find(|l| !l.is_empty())
            .unwrap_or_default();
        if first == ";FFMETADATA1" {
            Detection::strong(
                "FFmpeg FFmetadata",
                Some("1".to_owned()),
                true,
                92,
                ";FFMETADATA1 header",
            )
        } else {
            Detection::absent()
        }
    }

    fn parse(&self, input: &ParserInput<'_>, _context: &ParseContext<'_>) -> ParseOutput {
        let mut out = ParseOutput {
            application: Some("FFmpeg FFmetadata".to_owned()),
            version: Some("1".to_owned()),
            ..ParseOutput::default()
        };
        let mut in_section = false;
        let mut in_chapter = false;
        let mut chapter_num = 0_u16;
        for (index, raw) in input.text.lines().enumerate() {
            let line_number = u32::try_from(index + 1).unwrap_or(u32::MAX);
            if raw.chars().count() > MAX_LINE_CHARS {
                out.diagnostics.push(
                    Diagnostic::new(
                        "LINE_TOO_LONG",
                        Severity::Warning,
                        "an FFmetadata line exceeds the accepted length and was ignored",
                    )
                    .at(Location::Line { line: line_number }),
                );
                continue;
            }
            let line = raw.trim().trim_start_matches('\u{feff}');
            if line.is_empty() || line.starts_with(';') || line.starts_with('#') {
                continue;
            }
            if line.starts_with('[') && line.ends_with(']') {
                in_section = true;
                if line.eq_ignore_ascii_case("[CHAPTER]") {
                    if usize::from(chapter_num) >= MAX_CUE_TRACKS {
                        out.diagnostics.push(Diagnostic::new(
                            "LIMIT_EXCEEDED",
                            Severity::Error,
                            format!("FFmetadata chapters exceed the {MAX_CUE_TRACKS}-track limit"),
                        ));
                        break;
                    }
                    in_chapter = true;
                    chapter_num = chapter_num.saturating_add(1);
                } else {
                    in_chapter = false;
                }
                continue;
            }
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            let key = key.trim().to_ascii_lowercase();
            let unescaped = unescape_ffmetadata(value.trim());
            let Some(clean) = clean_text(&unescaped) else {
                continue;
            };
            let location = Location::Line { line: line_number };
            if in_chapter {
                if key == "title" {
                    out.claims.push(Claim::text(
                        FieldKey::Track {
                            track: TrackRef {
                                disc: None,
                                number: Some(chapter_num),
                                file: None,
                                segment: None,
                            },
                            field: FieldKind::TrackTitle,
                        },
                        clean,
                        SourceClass::Nfo,
                        "ffmetadata",
                        location,
                    ));
                }
                continue;
            }
            if in_section {
                continue;
            }
            match key.as_str() {
                "album" | "title" => out.claims.push(Claim::text(
                    FieldKey::Release(FieldKind::ReleaseTitle),
                    clean,
                    SourceClass::Nfo,
                    "ffmetadata",
                    location,
                )),
                "album_artist" | "artist" => out.claims.push(Claim::text(
                    FieldKey::Release(FieldKind::ReleaseArtist),
                    clean,
                    SourceClass::Nfo,
                    "ffmetadata",
                    location,
                )),
                "date" | "year" => {
                    if let Some(year) = parse_year(&clean) {
                        out.claims.push(Claim::year(
                            FieldKey::Release(FieldKind::ReleaseYear),
                            year,
                            SourceClass::Nfo,
                            "ffmetadata",
                            location,
                        ));
                    }
                }
                "genre" => out.claims.push(Claim::text(
                    FieldKey::Release(FieldKind::Genre),
                    clean,
                    SourceClass::Nfo,
                    "ffmetadata",
                    location,
                )),
                _ => {}
            }
        }
        out
    }
}

fn unescape_ffmetadata(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    let mut escaped = false;
    for ch in value.chars() {
        if escaped {
            out.push(ch);
            escaped = false;
        } else if ch == '\\' {
            escaped = true;
        } else {
            out.push(ch);
        }
    }
    out
}
