//! Safe, bounded M3U/M3U8 directive and entry parsing.

use crate::model::{
    Capability, Claim, Detection, Diagnostic, FieldKey, FieldKind, Location, MAX_LINE_CHARS,
    MAX_PLAYLIST_ENTRIES, MetadataParser, ParseContext, ParseOutput, ParserDescriptor, ParserInput,
    Severity, SourceClass, TrackRef,
};
use crate::util::{clean_text, parse_year, safe_relative_path};

static CAPABILITIES: [Capability; 1] = [Capability::Metadata];
static EXTENSIONS: [&str; 2] = ["m3u", "m3u8"];
static APPLICATIONS: [&str; 1] = ["M3U playlist"];
static VERSIONS: [&str; 2] = ["M3U", "M3U8"];
static FIELDS: [&str; 8] = [
    "release directive",
    "order",
    "position",
    "file",
    "title",
    "artist",
    "date",
    "album",
];
static DESCRIPTOR: ParserDescriptor = ParserDescriptor {
    id: "playlist.m3u",
    family: "playlist",
    description: "M3U/M3U8 release directives, EXTINF and safe relative entries",
    extensions: &EXTENSIONS,
    applications: &APPLICATIONS,
    supported_versions: &VERSIONS,
    fields: &FIELDS,
    capabilities: &CAPABILITIES,
    priority: 55,
    fallback: false,
};

/// M3U/M3U8 parser.
#[derive(Debug, Clone, Copy, Default)]
pub struct M3uParser;

impl MetadataParser for M3uParser {
    fn descriptor(&self) -> &'static ParserDescriptor {
        &DESCRIPTOR
    }

    fn detect(&self, input: &ParserInput<'_>) -> Detection {
        let first = input
            .text
            .lines()
            .map(str::trim)
            .find(|line| !line.is_empty())
            .unwrap_or_default();
        if first.eq_ignore_ascii_case("#EXTM3U") || first.eq_ignore_ascii_case("#EXTM3U8") {
            Detection::strong("M3U playlist", None, true, 85, "#EXTM3U header")
        } else if input
            .text
            .lines()
            .filter(|line| !line.trim().is_empty() && !line.trim_start().starts_with('#'))
            .all(|line| {
                let lower = line.to_ascii_lowercase();
                lower.ends_with(".flac")
                    || lower.ends_with(".mp3")
                    || lower.ends_with(".wav")
                    || lower.ends_with(".ogg")
                    || lower.ends_with(".m4a")
                    || lower.ends_with(".ape")
                    || lower.ends_with(".wv")
            })
            && input
                .text
                .lines()
                .filter(|line| !line.trim().is_empty() && !line.trim_start().starts_with('#'))
                .count()
                > 0
        {
            Detection::strong(
                "M3U playlist",
                None,
                true,
                45,
                "safe audio path entries without directives",
            )
        } else {
            Detection::absent()
        }
    }

    fn parse(&self, input: &ParserInput<'_>, _context: &ParseContext<'_>) -> ParseOutput {
        let mut out = ParseOutput::default();
        let mut entries = 0_usize;
        let mut pending_title: Option<(String, u32)> = None;
        for (index, raw) in input.text.lines().enumerate() {
            let line_number = u32::try_from(index + 1).unwrap_or(u32::MAX);
            if raw.chars().count() > MAX_LINE_CHARS {
                out.diagnostics.push(
                    Diagnostic::new(
                        "LINE_TOO_LONG",
                        Severity::Warning,
                        "a playlist line exceeds the accepted length and was ignored",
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
            if upper.starts_with("#EXTINF:") {
                let value = line.split_once(',').map_or("", |(_, value)| value).trim();
                if let Some(value) = clean_text(value) {
                    pending_title = Some((value, line_number));
                }
                continue;
            }
            if let Some(value) = line.strip_prefix('#') {
                let (directive, value) = value
                    .split_once(':')
                    .map_or((value.trim(), ""), |(name, value)| {
                        (name.trim(), value.trim())
                    });
                let directive = directive.to_ascii_uppercase();
                let location = Location::Line { line: line_number };
                match directive.as_str() {
                    "EXTM3U" | "EXTM3U8" => {}
                    "EXTALB" | "PLAYLIST" | "ALBUM" => {
                        push(&mut out, FieldKind::ReleaseTitle, value, location);
                    }
                    "EXTART" | "ARTIST" => {
                        push(&mut out, FieldKind::ReleaseArtist, value, location);
                    }
                    "EXTGENRE" | "GENRE" => push(&mut out, FieldKind::Genre, value, location),
                    "EXTDATE" | "DATE" => {
                        if let Some(year) = parse_year(value) {
                            out.claims.push(Claim::year(
                                FieldKey::Release(FieldKind::ReleaseYear),
                                year,
                                SourceClass::Playlist,
                                "playlist.m3u",
                                location,
                            ));
                        } else if !value.is_empty() {
                            out.diagnostics.push(Diagnostic::new(
                                "PLAYLIST_DATE_INVALID",
                                Severity::Warning,
                                "playlist date is not a four-digit release year and was ignored",
                            ).at(location));
                        }
                    }
                    _ => {}
                }
                continue;
            }
            entries += 1;
            if entries > MAX_PLAYLIST_ENTRIES {
                out.diagnostics.push(Diagnostic::new(
                    "LIMIT_EXCEEDED",
                    Severity::Error,
                    format!("playlist exceeds the {MAX_PLAYLIST_ENTRIES}-entry limit"),
                ));
                break;
            }
            let entry = match safe_relative_path(line) {
                Ok(path) => path,
                Err(reason) => {
                    out.diagnostics.push(
                        Diagnostic::new(
                            "UNSAFE_REFERENCE",
                            Severity::Warning,
                            format!("playlist entry was not used: {reason}"),
                        )
                        .at(Location::Line { line: line_number }),
                    );
                    pending_title = None;
                    continue;
                }
            };
            let reference = TrackRef {
                disc: None,
                number: u16::try_from(entries).ok(),
                file: Some(entry),
                segment: None,
            };
            out.claims.push(Claim::numeric(
                FieldKey::Track {
                    track: reference.clone(),
                    field: FieldKind::PlaylistOrder,
                },
                u32::try_from(entries).unwrap_or(u32::MAX),
                SourceClass::Playlist,
                "playlist.m3u",
                Location::Line { line: line_number },
            ));
            out.claims.push(Claim::numeric(
                FieldKey::Track {
                    track: reference.clone(),
                    field: FieldKind::TrackNumber,
                },
                u32::try_from(entries).unwrap_or(u32::MAX),
                SourceClass::Playlist,
                "playlist.m3u",
                Location::Line { line: line_number },
            ));
            if let Some((title, title_line)) = pending_title.take() {
                out.claims.push(Claim::text(
                    FieldKey::Track {
                        track: reference,
                        field: FieldKind::TrackTitle,
                    },
                    title,
                    SourceClass::Playlist,
                    "playlist.m3u",
                    Location::Line { line: title_line },
                ));
            }
        }
        out
    }
}

fn push(out: &mut ParseOutput, field: FieldKind, value: &str, location: Location) {
    if let Some(value) = clean_text(value) {
        out.claims.push(Claim::text(
            FieldKey::Release(field),
            value,
            SourceClass::Playlist,
            "playlist.m3u",
            location,
        ));
    }
}
