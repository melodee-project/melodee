//! Safe, bounded M3U/M3U8 directive and entry parsing.

use std::collections::BTreeMap;

use crate::model::{
    Capability, Claim, Detection, Diagnostic, FieldKey, FieldKind, Location, MAX_LINE_CHARS,
    MAX_PLAYLIST_ENTRIES, MetadataParser, ParseContext, ParseOutput, ParserDescriptor, ParserInput,
    Severity, SourceClass, TrackRef,
};
use crate::util::{clean_text, decode_entities, parse_year, safe_relative_path};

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

static EXTENSIONS_PLS: [&str; 1] = ["pls"];
static PLS_APPS: [&str; 1] = ["PLS playlist"];
static PLS_VERSIONS: [&str; 1] = ["PLS v2"];
static PLS_FIELDS: [&str; 4] = ["order", "position", "file", "title"];
static PLS_DESCRIPTOR: ParserDescriptor = ParserDescriptor {
    id: "playlist.pls",
    family: "playlist",
    description: "PLS INI-style playlist entries and titles",
    extensions: &EXTENSIONS_PLS,
    applications: &PLS_APPS,
    supported_versions: &PLS_VERSIONS,
    fields: &PLS_FIELDS,
    capabilities: &CAPABILITIES,
    priority: 60,
    fallback: false,
};

static EXTENSIONS_XSPF: [&str; 1] = ["xspf"];
static XSPF_APPS: [&str; 1] = ["XSPF playlist"];
static XSPF_VERSIONS: [&str; 1] = ["XSPF 1"];
static XSPF_FIELDS: [&str; 7] = [
    "release title",
    "release artist",
    "order",
    "position",
    "file",
    "title",
    "artist",
];
static XSPF_DESCRIPTOR: ParserDescriptor = ParserDescriptor {
    id: "playlist.xspf",
    family: "playlist",
    description: "XSPF XML Shareable Playlist Format",
    extensions: &EXTENSIONS_XSPF,
    applications: &XSPF_APPS,
    supported_versions: &XSPF_VERSIONS,
    fields: &XSPF_FIELDS,
    capabilities: &CAPABILITIES,
    priority: 60,
    fallback: false,
};

/// M3U/M3U8 parser.
#[derive(Debug, Clone, Copy, Default)]
pub struct M3uParser;
/// PLS playlist parser.
#[derive(Debug, Clone, Copy, Default)]
pub struct PlsParser;
/// XSPF playlist parser.
#[derive(Debug, Clone, Copy, Default)]
pub struct XspfParser;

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
            return Detection::strong("M3U playlist", None, true, 85, "#EXTM3U header");
        }
        let entries: Vec<&str> = input
            .text
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty() && !line.starts_with('#'))
            .collect();
        if !entries.is_empty()
            && entries
                .iter()
                .all(|line| !looks_like_checksum_line(line) && has_audio_extension(line))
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

fn has_audio_extension(line: &str) -> bool {
    const EXTS: &[&str] = &[
        ".flac", ".mp3", ".wav", ".ogg", ".oga", ".opus", ".m4a", ".aac", ".alac", ".aiff", ".aif",
        ".ape", ".wv", ".dsf", ".dff", ".mpc",
    ];
    let lower = line.to_ascii_lowercase();
    EXTS.iter().any(|ext| lower.ends_with(ext))
}

fn looks_like_checksum_line(line: &str) -> bool {
    if line.contains(") = ") {
        return true;
    }
    if let Some((head, _)) = line.split_once(char::is_whitespace) {
        return matches!(head.len(), 8 | 32 | 40 | 64)
            && head.bytes().all(|byte| byte.is_ascii_hexdigit());
    }
    false
}

impl MetadataParser for PlsParser {
    fn descriptor(&self) -> &'static ParserDescriptor {
        &PLS_DESCRIPTOR
    }

    fn detect(&self, input: &ParserInput<'_>) -> Detection {
        let first = input
            .text
            .lines()
            .map(|l| l.trim().trim_start_matches('\u{feff}'))
            .find(|l| !l.is_empty())
            .unwrap_or_default();
        if first.eq_ignore_ascii_case("[playlist]") {
            Detection::strong("PLS playlist", None, true, 88, "[playlist] INI header")
        } else {
            Detection::absent()
        }
    }

    fn parse(&self, input: &ParserInput<'_>, _context: &ParseContext<'_>) -> ParseOutput {
        let mut out = ParseOutput::default();
        let mut files: BTreeMap<u16, (String, u32)> = BTreeMap::new();
        let mut titles: BTreeMap<u16, (String, u32)> = BTreeMap::new();
        for (index, raw) in input.text.lines().enumerate() {
            let line_number = u32::try_from(index + 1).unwrap_or(u32::MAX);
            if raw.chars().count() > MAX_LINE_CHARS {
                out.diagnostics.push(
                    Diagnostic::new(
                        "LINE_TOO_LONG",
                        Severity::Warning,
                        "a PLS line exceeds the accepted length and was ignored",
                    )
                    .at(Location::Line { line: line_number }),
                );
                continue;
            }
            let line = raw.trim().trim_start_matches('\u{feff}');
            if line.is_empty()
                || line.starts_with('[')
                || line.starts_with(';')
                || line.starts_with('#')
            {
                continue;
            }
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            let key = key.trim();
            let value = value.trim();
            let lower = key.to_ascii_lowercase();
            if let Some(num_str) = lower.strip_prefix("file")
                && let Ok(n) = num_str.parse::<u16>()
                && (1..=5_000).contains(&n)
            {
                if files.len() >= MAX_PLAYLIST_ENTRIES {
                    out.diagnostics.push(Diagnostic::new(
                        "LIMIT_EXCEEDED",
                        Severity::Error,
                        format!("playlist exceeds the {MAX_PLAYLIST_ENTRIES}-entry limit"),
                    ));
                    break;
                }
                match safe_relative_path(value) {
                    Ok(safe) => {
                        files.insert(n, (safe, line_number));
                    }
                    Err(reason) => {
                        out.diagnostics.push(
                            Diagnostic::new(
                                "UNSAFE_REFERENCE",
                                Severity::Warning,
                                format!("PLS entry was not used: {reason}"),
                            )
                            .at(Location::Line { line: line_number }),
                        );
                    }
                }
            } else if let Some(num_str) = lower.strip_prefix("title")
                && let Ok(n) = num_str.parse::<u16>()
                && (1..=5_000).contains(&n)
                && let Some(title) = clean_text(value)
            {
                titles.insert(n, (title, line_number));
            }
        }
        for (order_idx, (num, (file, line))) in files.into_iter().enumerate() {
            let order = u32::try_from(order_idx + 1).unwrap_or(u32::MAX);
            let reference = TrackRef {
                disc: None,
                number: Some(num),
                file: Some(file),
                segment: None,
            };
            out.claims.push(Claim::numeric(
                FieldKey::Track {
                    track: reference.clone(),
                    field: FieldKind::PlaylistOrder,
                },
                order,
                SourceClass::Playlist,
                "playlist.pls",
                Location::Line { line },
            ));
            out.claims.push(Claim::numeric(
                FieldKey::Track {
                    track: reference.clone(),
                    field: FieldKind::TrackNumber,
                },
                u32::from(num),
                SourceClass::Playlist,
                "playlist.pls",
                Location::Line { line },
            ));
            if let Some((title, title_line)) = titles.get(&num) {
                out.claims.push(Claim::text(
                    FieldKey::Track {
                        track: reference,
                        field: FieldKind::TrackTitle,
                    },
                    title.clone(),
                    SourceClass::Playlist,
                    "playlist.pls",
                    Location::Line { line: *title_line },
                ));
            }
        }
        out
    }
}

impl MetadataParser for XspfParser {
    fn descriptor(&self) -> &'static ParserDescriptor {
        &XSPF_DESCRIPTOR
    }

    fn detect(&self, input: &ParserInput<'_>) -> Detection {
        let lower = input.text.to_ascii_lowercase();
        if lower.contains("<playlist")
            && (lower.contains("xspf.org") || lower.contains("<tracklist>"))
        {
            Detection::strong("XSPF playlist", None, true, 88, "XSPF XML playlist")
        } else {
            Detection::absent()
        }
    }

    fn parse(&self, input: &ParserInput<'_>, _context: &ParseContext<'_>) -> ParseOutput {
        let mut out = ParseOutput::default();
        let lower = input.text.to_ascii_lowercase();
        if lower.contains("<!doctype") || lower.contains("<!entity") {
            out.diagnostics.push(Diagnostic::new(
                "EXTERNAL_ENTITY_REFUSED",
                Severity::Error,
                "DTD and entity declarations are refused; no external resource was resolved",
            ));
            return out;
        }
        let mut in_track = false;
        let mut track_location: Option<String> = None;
        let mut track_title: Option<String> = None;
        let mut track_artist: Option<String> = None;
        let mut order = 0_u32;
        let mut cursor = input.text;
        let mut line = 1_u32;
        while let Some(start) = cursor.find('<') {
            line = line.saturating_add(
                u32::try_from(cursor[..start].matches('\n').count()).unwrap_or(u32::MAX),
            );
            let after = &cursor[start + 1..];
            let Some(end) = after.find('>') else {
                break;
            };
            let tag = after[..end].trim();
            let closing = tag.starts_with('/');
            let name = tag
                .trim_start_matches('/')
                .split(|c: char| c.is_whitespace() || c == '/')
                .next()
                .unwrap_or_default()
                .to_ascii_lowercase();
            if !closing && !tag.ends_with('/') {
                if name == "track" {
                    in_track = true;
                    track_location = None;
                    track_title = None;
                    track_artist = None;
                } else if let Some(value_end) = after[end + 1..].find('<') {
                    let raw_val = &after[end + 1..end + 1 + value_end];
                    let next = &after[end + 1 + value_end..];
                    let closing_tag = format!("</{name}>");
                    if next.to_ascii_lowercase().starts_with(&closing_tag) {
                        let decoded = decode_entities(raw_val).trim().to_owned();
                        if in_track {
                            match name.as_str() {
                                "location" => {
                                    let path_str = percent_decode(&decoded);
                                    match safe_relative_path(&path_str) {
                                        Ok(safe) => track_location = Some(safe),
                                        Err(reason) => out.diagnostics.push(
                                            Diagnostic::new(
                                                "UNSAFE_REFERENCE",
                                                Severity::Warning,
                                                format!("XSPF location was not used: {reason}"),
                                            )
                                            .at(Location::Line { line }),
                                        ),
                                    }
                                }
                                "title" => track_title = clean_text(&decoded),
                                "creator" => track_artist = clean_text(&decoded),
                                _ => {}
                            }
                        } else {
                            match name.as_str() {
                                "title" => push_xspf_release(
                                    &mut out,
                                    FieldKind::ReleaseTitle,
                                    &decoded,
                                    line,
                                ),
                                "creator" => push_xspf_release(
                                    &mut out,
                                    FieldKind::ReleaseArtist,
                                    &decoded,
                                    line,
                                ),
                                _ => {}
                            }
                        }
                    }
                }
            } else if closing && name == "track" && in_track {
                in_track = false;
                if order as usize >= MAX_PLAYLIST_ENTRIES {
                    out.diagnostics.push(Diagnostic::new(
                        "LIMIT_EXCEEDED",
                        Severity::Error,
                        format!("playlist exceeds the {MAX_PLAYLIST_ENTRIES}-entry limit"),
                    ));
                    break;
                }
                if track_location.is_some() || track_title.is_some() {
                    order += 1;
                    let reference = TrackRef {
                        disc: None,
                        number: u16::try_from(order).ok(),
                        file: track_location.clone(),
                        segment: None,
                    };
                    out.claims.push(Claim::numeric(
                        FieldKey::Track {
                            track: reference.clone(),
                            field: FieldKind::PlaylistOrder,
                        },
                        order,
                        SourceClass::Playlist,
                        "playlist.xspf",
                        Location::Line { line },
                    ));
                    out.claims.push(Claim::numeric(
                        FieldKey::Track {
                            track: reference.clone(),
                            field: FieldKind::TrackNumber,
                        },
                        order,
                        SourceClass::Playlist,
                        "playlist.xspf",
                        Location::Line { line },
                    ));
                    if let Some(title) = track_title.take() {
                        out.claims.push(Claim::text(
                            FieldKey::Track {
                                track: reference.clone(),
                                field: FieldKind::TrackTitle,
                            },
                            title,
                            SourceClass::Playlist,
                            "playlist.xspf",
                            Location::Line { line },
                        ));
                    }
                    if let Some(artist) = track_artist.take() {
                        out.claims.push(Claim::text(
                            FieldKey::Track {
                                track: reference.clone(),
                                field: FieldKind::TrackArtist,
                            },
                            artist,
                            SourceClass::Playlist,
                            "playlist.xspf",
                            Location::Line { line },
                        ));
                    }
                    if let Some(file) = track_location.take() {
                        out.claims.push(Claim::text(
                            FieldKey::Track {
                                track: reference,
                                field: FieldKind::TrackFile,
                            },
                            file,
                            SourceClass::Playlist,
                            "playlist.xspf",
                            Location::Line { line },
                        ));
                    }
                }
            }
            line = line.saturating_add(
                u32::try_from(after[..=end].matches('\n').count()).unwrap_or(u32::MAX),
            );
            cursor = &after[end + 1..];
        }
        out
    }
}

fn push_xspf_release(out: &mut ParseOutput, field: FieldKind, value: &str, line: u32) {
    if let Some(value) = clean_text(value) {
        out.claims.push(Claim::text(
            FieldKey::Release(field),
            value,
            SourceClass::Playlist,
            "playlist.xspf",
            Location::Line { line },
        ));
    }
}

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let Ok(hex) = std::str::from_utf8(&bytes[i + 1..i + 3])
            && let Ok(byte) = u8::from_str_radix(hex, 16)
        {
            out.push(byte);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8(out).unwrap_or_else(|_| input.to_owned())
}
