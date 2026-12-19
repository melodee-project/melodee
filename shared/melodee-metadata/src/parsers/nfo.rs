//! NFO, including Kodi-style XML and plain text tracklists. No DTD or external
//! entity is ever resolved.

use crate::model::{
    Capability, Claim, Detection, Diagnostic, FieldKey, FieldKind, Location, MAX_CUE_TRACKS,
    MAX_LINE_CHARS, MetadataParser, ParseContext, ParseOutput, ParserDescriptor, ParserInput,
    Severity, SourceClass, TrackRef,
};
use crate::util::{clean_text, decode_entities, parse_year, safe_relative_path};

static CAPABILITIES: [Capability; 1] = [Capability::Metadata];
static EXTENSIONS: [&str; 1] = ["nfo"];
static APPLICATIONS: [&str; 1] = ["NFO text"];
static VERSIONS: [&str; 2] = ["XML-style", "plain text"];
static FIELDS: [&str; 6] = [
    "release title",
    "release artist",
    "year",
    "genre",
    "track position",
    "track title",
];
static DESCRIPTOR: ParserDescriptor = ParserDescriptor {
    id: "nfo",
    family: "nfo",
    description: "XML-style and plain-text NFO fields with numbered tracklists",
    extensions: &EXTENSIONS,
    applications: &APPLICATIONS,
    supported_versions: &VERSIONS,
    fields: &FIELDS,
    capabilities: &CAPABILITIES,
    priority: 60,
    fallback: false,
};

/// NFO parser.
#[derive(Debug, Clone, Copy, Default)]
pub struct NfoParser;

impl MetadataParser for NfoParser {
    fn descriptor(&self) -> &'static ParserDescriptor {
        &DESCRIPTOR
    }

    fn detect(&self, input: &ParserInput<'_>) -> Detection {
        let lower = input.text.to_ascii_lowercase();
        if lower.contains("<playlist") && (lower.contains("xspf") || lower.contains("<tracklist>"))
        {
            return Detection::absent();
        }
        let xml =
            lower.contains("<title>") || lower.contains("<album>") || lower.contains("<track>");
        let keyed = lower
            .lines()
            .filter(|line| {
                let line = line.trim_start();
                line.split_once(':').is_some_and(|(key, _)| {
                    matches!(
                        key.trim().trim_end_matches('.').trim(),
                        "title" | "artist" | "album" | "year"
                    )
                })
            })
            .count();
        if xml || keyed >= 2 {
            Detection::strong(
                "NFO",
                None,
                true,
                65,
                if xml {
                    "XML-style fields"
                } else {
                    "multiple keyed text fields"
                },
            )
        } else {
            let non_empty: Vec<&str> = input
                .text
                .lines()
                .map(|l| l.trim().trim_start_matches('\u{feff}'))
                .filter(|l| !l.is_empty())
                .collect();
            let numbered_count = non_empty.iter().filter(|l| numbered(l).is_some()).count();
            if numbered_count > 0 && (input.extension == "nfo" || numbered_count == non_empty.len())
            {
                Detection::strong("NFO", None, true, 40, "numbered NFO tracklist")
            } else {
                Detection::absent()
            }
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
        let xml =
            lower.contains("<title>") || lower.contains("<album>") || lower.contains("<track>");
        if xml {
            parse_xml(input.text, &mut out);
        }
        parse_plain(input.text, &mut out);
        out
    }
}

fn parse_xml(text: &str, out: &mut ParseOutput) {
    let mut fields = Vec::new();
    let mut tracks: Vec<(Option<u16>, Option<String>, Option<String>)> = Vec::new();
    let mut current_track = false;
    let mut track_position: Option<u16> = None;
    let mut track_title: Option<String> = None;
    let mut track_file: Option<String> = None;
    let mut cursor = text;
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
            .split(|character: char| character.is_whitespace() || character == '/')
            .next()
            .unwrap_or_default()
            .to_ascii_lowercase();
        if !closing && !tag.ends_with('/') {
            if let Some(value_end) = after[end + 1..].find('<') {
                let value = &after[end + 1..end + 1 + value_end];
                let next = &after[end + 1 + value_end..];
                let closing_tag = format!("</{name}>");
                if next.to_ascii_lowercase().starts_with(&closing_tag) {
                    let value = decode_entities(value).trim().to_owned();
                    match name.as_str() {
                        "track" => {
                            current_track = true;
                            track_position = None;
                            track_title = None;
                            track_file = None;
                        }
                        "position" | "tracknumber" if current_track => {
                            track_position = value
                                .parse::<u16>()
                                .ok()
                                .filter(|value| (1..=5_000).contains(value));
                        }
                        "title" if current_track => track_title = clean_text(&value),
                        "album" | "albumtitle" => {
                            if current_track {
                                if let Some(title) = clean_text(&value) {
                                    track_title = Some(title);
                                }
                            } else {
                                fields.push(("title", value, line));
                            }
                        }
                        "title" => fields.push(("title", value, line)),
                        "artist" | "albumartist" | "album_artist" if !current_track => {
                            fields.push(("artist", value, line));
                        }
                        "year" | "date" if !current_track => {
                            fields.push(("year", value, line));
                        }
                        "genre" if !current_track => fields.push(("genre", value, line)),
                        "file" if current_track => match safe_relative_path(&value) {
                            Ok(safe) => track_file = Some(safe),
                            Err(reason) => out.diagnostics.push(
                                Diagnostic::new(
                                    "UNSAFE_REFERENCE",
                                    Severity::Warning,
                                    format!("NFO track file reference was ignored: {reason}"),
                                )
                                .at(Location::Line { line }),
                            ),
                        },
                        _ => {}
                    }
                }
            } else {
                out.diagnostics.push(
                    Diagnostic::new(
                        "NFO_XML_INCOMPLETE",
                        Severity::Warning,
                        "XML markup is incomplete; partial fields were recovered",
                    )
                    .at(Location::Line { line }),
                );
            }
        } else if closing && name == "track" && current_track {
            tracks.push((track_position, track_title.take(), track_file.take()));
            current_track = false;
        }
        line = line
            .saturating_add(u32::try_from(after[..=end].matches('\n').count()).unwrap_or(u32::MAX));
        cursor = &after[end + 1..];
    }
    if current_track {
        tracks.push((track_position, track_title, track_file));
    }
    for (name, value, line) in fields {
        push_release_claim(out, name, &value, line);
    }
    for (index, (number, title, file)) in tracks.into_iter().enumerate() {
        let Some(number) = number.or_else(|| u16::try_from(index + 1).ok()) else {
            continue;
        };
        if index >= MAX_CUE_TRACKS {
            break;
        }
        let reference = TrackRef {
            disc: None,
            number: Some(number),
            file: file.clone(),
            segment: None,
        };
        if let Some(title) = title {
            out.claims.push(Claim::text(
                FieldKey::Track {
                    track: reference.clone(),
                    field: FieldKind::TrackTitle,
                },
                title,
                SourceClass::Nfo,
                "nfo",
                Location::File,
            ));
        }
        if let Some(file) = file {
            out.claims.push(Claim::text(
                FieldKey::Track {
                    track: reference,
                    field: FieldKind::TrackFile,
                },
                file,
                SourceClass::Nfo,
                "nfo",
                Location::File,
            ));
        }
    }
}

fn parse_plain(text: &str, out: &mut ParseOutput) {
    if out.claims.iter().any(|claim| {
        matches!(
            claim.key,
            FieldKey::Release(FieldKind::ReleaseTitle | FieldKind::ReleaseArtist)
        )
    }) {
        return;
    }
    for (index, raw) in text.lines().enumerate() {
        let line_number = u32::try_from(index + 1).unwrap_or(u32::MAX);
        if raw.chars().count() > MAX_LINE_CHARS {
            out.diagnostics.push(
                Diagnostic::new(
                    "LINE_TOO_LONG",
                    Severity::Warning,
                    "an NFO line exceeds the accepted length and was ignored",
                )
                .at(Location::Line { line: line_number }),
            );
            continue;
        }
        let line = raw.trim().trim_start_matches('\u{feff}');
        if line.is_empty() || line.starts_with('<') {
            continue;
        }
        if let Some((key, value)) = line.split_once(':') {
            let key = key.trim().trim_end_matches('.').trim().to_ascii_lowercase();
            let value = value.trim();
            if matches!(key.as_str(), "rip date" | "ripped" | "rls date") {
                out.diagnostics.push(
                    Diagnostic::new(
                        "RIP_DATE_IGNORED",
                        Severity::Info,
                        "rip date cannot establish a release year",
                    )
                    .at(Location::Line { line: line_number }),
                );
                continue;
            }
            if matches!(
                key.as_str(),
                "title"
                    | "album"
                    | "artist"
                    | "albumartist"
                    | "album_artist"
                    | "year"
                    | "date"
                    | "genre"
            ) {
                push_release_claim(out, key.as_str(), value, line_number);
                continue;
            }
        }
        if let Some((number, title)) = numbered(line) {
            if out
                .claims
                .iter()
                .filter(|claim| matches!(claim.key, FieldKey::Track { .. }))
                .count()
                < MAX_CUE_TRACKS
            {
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
                    title,
                    SourceClass::Nfo,
                    "nfo",
                    Location::Line { line: line_number },
                ));
            }
        }
    }
}

fn push_release_claim(out: &mut ParseOutput, name: &str, value: &str, line: u32) {
    let value = decode_entities(value);
    let Some(value) = clean_text(&value) else {
        return;
    };
    let location = Location::Line { line };
    match name {
        "title" | "album" | "albumtitle" => out.claims.push(Claim::text(
            FieldKey::Release(FieldKind::ReleaseTitle),
            value,
            SourceClass::Nfo,
            "nfo",
            location,
        )),
        "artist" | "albumartist" | "album_artist" => out.claims.push(Claim::text(
            FieldKey::Release(FieldKind::ReleaseArtist),
            value,
            SourceClass::Nfo,
            "nfo",
            location,
        )),
        "year" | "date" => {
            if let Some(year) = parse_year(&value) {
                out.claims.push(Claim::year(
                    FieldKey::Release(FieldKind::ReleaseYear),
                    year,
                    SourceClass::Nfo,
                    "nfo",
                    location,
                ));
            } else {
                out.diagnostics.push(
                    Diagnostic::new(
                        "NFO_DATE_INVALID",
                        Severity::Warning,
                        "NFO date is not a usable release year and was ignored",
                    )
                    .at(location),
                );
            }
        }
        "genre" => out.claims.push(Claim::text(
            FieldKey::Release(FieldKind::Genre),
            value,
            SourceClass::Nfo,
            "nfo",
            location,
        )),
        _ => {}
    }
}

fn numbered(line: &str) -> Option<(u16, String)> {
    let digits = line.chars().take_while(char::is_ascii_digit).count();
    if digits == 0 || digits > 4 {
        return None;
    }
    let number = line[..digits]
        .parse::<u16>()
        .ok()
        .filter(|value| *value > 0)?;
    let rest = line[digits..].trim_start();
    let rest = rest
        .strip_prefix(['.', '-', ')', ':'])
        .unwrap_or(rest)
        .trim_start();
    let stripped = strip_trailing_duration(rest);
    let title = clean_text(stripped)?;
    if title.chars().count() < 2 {
        return None;
    }
    Some((number, title))
}

fn strip_trailing_duration(value: &str) -> &str {
    let trimmed = value.trim_end();
    if let Some((head, tail)) = trimmed.rsplit_once(char::is_whitespace) {
        let is_duration = (tail.len() == 5 || tail.len() == 8)
            && tail.bytes().all(|b| b.is_ascii_digit() || b == b':')
            && tail.contains(':');
        if is_duration && !head.trim().is_empty() {
            return head.trim_end();
        }
    }
    trimmed
}
