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
        if !closing && !tag.ends_with('/') && name == "track" {
            current_track = true;
            track_position = None;
            track_title = None;
            track_file = None;
        } else if !closing && !tag.ends_with('/') {
            if let Some(value_end) = after[end + 1..].find('<') {
                let value = &after[end + 1..end + 1 + value_end];
                let next = &after[end + 1 + value_end..];
                let closing_tag = format!("</{name}>");
                if next.to_ascii_lowercase().starts_with(&closing_tag) {
                    let value = decode_entities(value).trim().to_owned();
                    match name.as_str() {
                        "position" | "tracknumber" if current_track => {
                            track_position = value
                                .parse::<u16>()
                                .ok()
                                .filter(|value| (1..=5_000).contains(value));
                        }
                        "title" if current_track => {
                            track_title = clean_text(strip_trailing_duration(&value));
                        }
                        "album" | "albumtitle" => {
                            if current_track {
                                if let Some(title) = clean_text(strip_trailing_duration(&value)) {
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
    let (number, rest) = numbered_prefix(line.trim())?;
    let stripped = strip_trailing_duration(rest.trim_start());
    let title = clean_text(stripped)?;
    if title.chars().count() < 2 {
        return None;
    }
    Some((number, title))
}

fn numbered_prefix(line: &str) -> Option<(u16, &str)> {
    let (digits, rest) = if let Some(open) = line.chars().next().filter(|c| matches!(c, '[' | '('))
    {
        let close = if open == '[' { ']' } else { ')' };
        let end = line[1..].find(close)?;
        let inner = &line[1..=end];
        if inner.is_empty() || inner.len() > 4 || !inner.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        (inner, &line[1 + end + 1..])
    } else {
        let digits = line.chars().take_while(char::is_ascii_digit).count();
        if digits == 0 || digits > 4 {
            return None;
        }
        let rest = &line[digits..];
        if rest.starts_with(|c: char| c.is_alphanumeric()) {
            return None;
        }
        (&line[..digits], rest)
    };
    let number = digits.parse::<u16>().ok().filter(|value| *value > 0)?;
    let mut rest = rest.trim_start();
    if let Some(stripped) =
        rest.strip_prefix(['.', '-', ')', ':', '|', '\u{2013}', '\u{2014}', ']'])
    {
        rest = stripped.trim_start();
    }
    if rest.is_empty() {
        return None;
    }
    Some((number, rest))
}

fn strip_trailing_duration(value: &str) -> &str {
    let mut current = value.trim_end();
    loop {
        let group = trailing_group(current)
            .filter(|(head, inner)| !head.trim().is_empty() && is_duration(inner));
        if let Some((head, _)) = group {
            current = trim_duration_separator(head);
            continue;
        }
        if let Some((head, tail)) = current.rsplit_once(char::is_whitespace)
            && is_duration(tail)
        {
            let head = trim_duration_separator(head);
            if !head.trim().is_empty() {
                current = head;
                continue;
            }
        }
        break;
    }
    current
}

fn trailing_group(value: &str) -> Option<(&str, &str)> {
    let trimmed = value.trim_end();
    let close = trimmed.chars().last()?;
    let open = match close {
        ']' => '[',
        ')' => '(',
        '}' => '{',
        _ => return None,
    };
    let end = trimmed.len() - close.len_utf8();
    let index = trimmed[..end].rfind(open)?;
    Some((&trimmed[..index], &trimmed[index + open.len_utf8()..end]))
}

fn is_duration(value: &str) -> bool {
    let token = value.trim();
    if token.is_empty() || token.len() > 8 {
        return false;
    }
    let parts: Vec<&str> = token.split(':').collect();
    if !(2..=3).contains(&parts.len()) {
        return false;
    }
    if parts
        .iter()
        .any(|part| part.is_empty() || !part.bytes().all(|byte| byte.is_ascii_digit()))
    {
        return false;
    }
    parts[0].len() <= 3 && parts[1..].iter().all(|part| part.len() == 2)
}

fn trim_duration_separator(value: &str) -> &str {
    let trimmed = value.trim_end();
    for suffix in [" -", " \u{2013}", " \u{2014}", "-", "\u{2013}", "\u{2014}"] {
        if let Some(head) = trimmed.strip_suffix(suffix) {
            return head.trim_end();
        }
    }
    trimmed
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{InputRole, MetadataParser, ParseContext, ParserInput};

    fn parse_nfo(text: &str) -> ParseOutput {
        NfoParser.parse(
            &ParserInput {
                name: "Info.nfo",
                extension: "nfo",
                text,
                role: InputRole::Ordinary,
            },
            &ParseContext::default(),
        )
    }

    fn track_titles(output: &ParseOutput) -> Vec<(u16, String)> {
        output
            .claims
            .iter()
            .filter_map(|claim| match &claim.key {
                FieldKey::Track { track, field } if *field == FieldKind::TrackTitle => track
                    .number
                    .map(|number| (number, claim.value.as_text().unwrap_or_default().to_owned())),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn parses_quirky_plain_tracklists_and_strips_bracketed_durations() {
        let output = parse_nfo(concat!(
            "Artist...............: Mass Demonstration\n",
            "Album................: Oggi\n",
            "Year.................: 2026\n\n",
            "Tracklisting\n",
            "--------------------------------------------------------------\n",
            "001. Mass Demonstration - Oggi                                 [03:45]\n",
            "002. Mass Demonstration - Mezza Vita                           (04:10)\n",
            "[03] Mass Demonstration - Disordine                            - 03:12\n",
            "(04) Mass Demonstration - I Ragni Intorno                      1:02:03\n",
            "05 | Mass Demonstration - Panico!                              02:55\n",
        ));
        assert_eq!(
            track_titles(&output),
            vec![
                (1, "Mass Demonstration - Oggi".to_owned()),
                (2, "Mass Demonstration - Mezza Vita".to_owned()),
                (3, "Mass Demonstration - Disordine".to_owned()),
                (4, "Mass Demonstration - I Ragni Intorno".to_owned()),
                (5, "Mass Demonstration - Panico!".to_owned()),
            ]
        );
        let release_title = output.claims.iter().find_map(|claim| match claim.key {
            FieldKey::Release(FieldKind::ReleaseTitle) => claim.value.as_text().map(str::to_owned),
            _ => None,
        });
        assert_eq!(release_title.as_deref(), Some("Oggi"));
    }

    #[test]
    fn keeps_titles_that_are_not_durations() {
        let output = parse_nfo(concat!(
            "01. 24 Hours\n",
            "02. Love: Part 2 [Official]\n",
            "03. Song (Remix)\n",
            "04. Another 03:45 Anthem\n",
        ));
        assert_eq!(
            track_titles(&output),
            vec![
                (1, "24 Hours".to_owned()),
                (2, "Love: Part 2 [Official]".to_owned()),
                (3, "Song (Remix)".to_owned()),
                (4, "Another 03:45 Anthem".to_owned()),
            ]
        );
    }

    #[test]
    fn xml_header_can_be_followed_by_a_plain_tracklist() {
        let output = parse_nfo(concat!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n",
            "<album>\n",
            "  <title>Example Album</title>\n",
            "  <artist>Example Artist</artist>\n",
            "  <year>2001</year>\n",
            "</album>\n\n",
            "Tracklist:\n",
            "01 - Opening Track\n",
            "02 - Second Track\n",
        ));
        assert_eq!(
            track_titles(&output),
            vec![
                (1, "Opening Track".to_owned()),
                (2, "Second Track".to_owned()),
            ]
        );
    }

    #[test]
    fn xml_track_titles_also_drop_trailing_durations() {
        let output = parse_nfo(concat!(
            "<album><title>Album</title><artist>Artist</artist>",
            "<track><position>1</position><title>First [03:45]</title></track></album>",
        ));
        assert_eq!(track_titles(&output), vec![(1, "First".to_owned())]);
    }
}
