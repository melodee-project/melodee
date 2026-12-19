//! Synchronized lyrics (.lrc) metadata tag and line-count parser.

use crate::model::{
    Capability, Claim, Detection, Diagnostic, FieldKey, FieldKind, Location, MAX_LINE_CHARS,
    MetadataParser, ParseContext, ParseOutput, ParserDescriptor, ParserInput, Severity,
    SourceClass, Structure, TrackRef,
};
use crate::util::clean_text;

static CAPABILITIES: [Capability; 2] = [Capability::Metadata, Capability::Inventory];
static EXTENSIONS: [&str; 1] = ["lrc"];
static APPLICATIONS: [&str; 1] = ["LRC synchronized lyrics"];
static VERSIONS: [&str; 1] = ["LRC"];
static FIELDS: [&str; 4] = [
    "release artist",
    "release title",
    "track title",
    "line count",
];
static DESCRIPTOR: ParserDescriptor = ParserDescriptor {
    id: "lyrics.lrc",
    family: "lyrics",
    description: "LRC synchronized lyrics metadata tags and timestamped line counts",
    extensions: &EXTENSIONS,
    applications: &APPLICATIONS,
    supported_versions: &VERSIONS,
    fields: &FIELDS,
    capabilities: &CAPABILITIES,
    priority: 58,
    fallback: false,
};

/// LRC synchronized lyrics parser.
#[derive(Debug, Clone, Copy, Default)]
pub struct LrcParser;

impl MetadataParser for LrcParser {
    fn descriptor(&self) -> &'static ParserDescriptor {
        &DESCRIPTOR
    }

    fn detect(&self, input: &ParserInput<'_>) -> Detection {
        let mut timestamps = 0_usize;
        let mut tags = 0_usize;
        for line in input.text.lines().take(200) {
            let trimmed = line.trim().trim_start_matches('\u{feff}');
            if has_lrc_timestamp(trimmed) {
                timestamps += 1;
            }
            if parse_lrc_tag(trimmed).is_some() {
                tags += 1;
            }
        }
        if timestamps >= 2 || (timestamps >= 1 && tags >= 1) {
            Detection::strong(
                "LRC synchronized lyrics",
                None,
                true,
                84,
                "LRC timestamped lyric lines",
            )
        } else {
            Detection::absent()
        }
    }

    fn parse(&self, input: &ParserInput<'_>, _context: &ParseContext<'_>) -> ParseOutput {
        let mut out = ParseOutput::default();
        let mut lyric_lines = 0_usize;
        let track_number = leading_track_number(input.name);
        for (index, raw) in input.text.lines().enumerate() {
            let line_number = u32::try_from(index + 1).unwrap_or(u32::MAX);
            if raw.chars().count() > MAX_LINE_CHARS {
                out.diagnostics.push(
                    Diagnostic::new(
                        "LINE_TOO_LONG",
                        Severity::Warning,
                        "an LRC line exceeds the accepted length and was ignored",
                    )
                    .at(Location::Line { line: line_number }),
                );
                continue;
            }
            let line = raw.trim().trim_start_matches('\u{feff}');
            if line.is_empty() {
                continue;
            }
            if has_lrc_timestamp(line) {
                lyric_lines += 1;
                continue;
            }
            if let Some((tag, value)) = parse_lrc_tag(line) {
                let Some(value) = clean_text(value) else {
                    continue;
                };
                let location = Location::Line { line: line_number };
                match tag {
                    "ar" => out.claims.push(Claim::text(
                        FieldKey::Release(FieldKind::ReleaseArtist),
                        value,
                        SourceClass::Nfo,
                        "lyrics.lrc",
                        location,
                    )),
                    "al" => out.claims.push(Claim::text(
                        FieldKey::Release(FieldKind::ReleaseTitle),
                        value,
                        SourceClass::Nfo,
                        "lyrics.lrc",
                        location,
                    )),
                    "ti" => {
                        if let Some(number) = track_number {
                            out.claims.push(Claim::text(
                                FieldKey::Track {
                                    track: TrackRef {
                                        disc: None,
                                        number: Some(number),
                                        file: None,
                                        segment: None,
                                    },
                                    field: FieldKind::TrackTitle,
                                },
                                value,
                                SourceClass::Nfo,
                                "lyrics.lrc",
                                location,
                            ));
                        }
                    }
                    _ => {}
                }
            }
        }
        out.structure = Structure::Inventory {
            kind: "lrc",
            entries: lyric_lines,
            items: Vec::new(),
        };
        out
    }
}

fn has_lrc_timestamp(line: &str) -> bool {
    let Some(rest) = line.strip_prefix('[') else {
        return false;
    };
    let Some((inside, _)) = rest.split_once(']') else {
        return false;
    };
    let Some((min, sec)) = inside.split_once(':') else {
        return false;
    };
    !min.is_empty()
        && min.len() <= 3
        && min.bytes().all(|b| b.is_ascii_digit())
        && !sec.is_empty()
        && sec.bytes().all(|b| b.is_ascii_digit() || b == b'.')
}

fn parse_lrc_tag(line: &str) -> Option<(&str, &str)> {
    let inner = line.strip_prefix('[')?.strip_suffix(']')?;
    let (tag, value) = inner.split_once(':')?;
    let tag = tag.trim();
    if matches!(tag, "ar" | "al" | "ti" | "au" | "by" | "offset" | "length") {
        Some((tag, value.trim()))
    } else {
        None
    }
}

fn leading_track_number(name: &str) -> Option<u16> {
    let base = name.rsplit(['/', '\\']).next().unwrap_or(name);
    let digits: String = base.chars().take_while(char::is_ascii_digit).collect();
    if digits.is_empty() || digits.len() > 4 {
        return None;
    }
    digits
        .parse::<u16>()
        .ok()
        .filter(|n| (1..=5_000).contains(n))
}
