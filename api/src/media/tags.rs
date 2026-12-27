//! Embedded tag evidence (S1-04 / MQS-06).
//!
//! Tags are untrusted *claims*, not canonical facts. This module only reads a
//! bounded, typed view of them through `ffprobe`; it never decides identity and
//! never publishes. Values are trimmed and left as display text (the caller
//! validates them with [`melodee_domain::text::DisplayText`]); numeric fields are
//! parsed defensively and a malformed value is reported in
//! [`EmbeddedTags::invalid`] instead of being guessed.
//!
//! Arbitrary provider payloads are not retained: only the named fields below are
//! returned.

use super::MediaError;
use serde_json::Value;
use std::path::Path;
use std::process::Command;

/// Maximum length of one tag value that this layer will even consider.
pub const MAX_TAG_VALUE_CHARS: usize = 4_096;

/// Embedded tag claims for one audio file.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EmbeddedTags {
    /// Track title claim.
    pub title: Option<String>,
    /// Track Artist billing claim (preserved verbatim).
    pub artist: Option<String>,
    /// Release-level artist billing claim.
    pub album_artist: Option<String>,
    /// Release title claim.
    pub album: Option<String>,
    /// Track position claim.
    pub track_number: Option<u16>,
    /// Vinyl side+track position claim (for example `A1`, `B7`, `F4`).
    pub vinyl_position: Option<(char, u16)>,
    /// Disc number claim.
    pub disc_number: Option<u16>,
    /// Release year claim.
    pub year: Option<u16>,
    /// Composer credit claim.
    pub composer: Option<String>,
    /// Sort-title claim.
    pub sort_title: Option<String>,
    /// Comment claim.
    pub comment: Option<String>,
    /// Beats-per-minute claim.
    pub bpm: Option<u16>,
    /// Genre claim (retained as evidence, not an identity key).
    pub genre: Option<String>,
    /// Proposed `MusicBrainz` Release id from embedded tags.
    pub musicbrainz_album_id: Option<String>,
    /// Proposed `MusicBrainz` Artist id from embedded tags.
    pub musicbrainz_artist_id: Option<String>,
    /// Proposed `MusicBrainz` Release Group id from embedded tags.
    pub musicbrainz_release_group_id: Option<String>,
    /// Named fields whose value was present but unusable.
    pub invalid: Vec<&'static str>,
}

impl EmbeddedTags {
    /// Whether no usable or invalid field was observed.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.title.is_none()
            && self.artist.is_none()
            && self.album_artist.is_none()
            && self.album.is_none()
            && self.track_number.is_none()
            && self.vinyl_position.is_none()
            && self.disc_number.is_none()
            && self.year.is_none()
            && self.composer.is_none()
            && self.sort_title.is_none()
            && self.comment.is_none()
            && self.bpm.is_none()
            && self.genre.is_none()
            && self.musicbrainz_album_id.is_none()
            && self.musicbrainz_artist_id.is_none()
            && self.musicbrainz_release_group_id.is_none()
            && self.invalid.is_empty()
    }
}

/// Read embedded tag claims for a file.
///
/// # Errors
/// Returns [`MediaError::ToolMissing`] when `ffprobe` is absent,
/// [`MediaError::Unsupported`] when the file cannot be probed, and
/// [`MediaError::Io`] for other I/O failures.
pub fn probe(path: &Path) -> Result<EmbeddedTags, MediaError> {
    let mut command = Command::new("ffprobe");
    command
        .args([
            "-v",
            "error",
            "-print_format",
            "json",
            "-show_format",
            "-show_streams",
        ])
        .arg(path);
    let output = crate::subprocess::run(
        command,
        crate::subprocess::OutputLimits {
            stdout: 4 * 1024 * 1024,
            stderr: 64 * 1024,
        },
        std::time::Duration::from_secs(30),
        &|| false,
    )
    .map_err(|error| match error {
        crate::subprocess::BoundedError::Io(error)
            if error.kind() == std::io::ErrorKind::NotFound =>
        {
            MediaError::ToolMissing { tool: "ffprobe" }
        }
        crate::subprocess::BoundedError::Io(error) => MediaError::Io(error),
        other => MediaError::Unsupported {
            detail: format!("ffprobe tag probe failed: {other:?}"),
        },
    })?
    .into_output();
    if !output.status.success() {
        return Err(MediaError::Unsupported {
            detail: "ffprobe could not read embedded tags".to_owned(),
        });
    }
    let document: Value =
        serde_json::from_slice(&output.stdout).map_err(|error| MediaError::Unsupported {
            detail: format!("ffprobe tag output is not JSON: {error}"),
        })?;
    Ok(from_document(&document))
}

fn from_document(document: &Value) -> EmbeddedTags {
    let mut tags = EmbeddedTags::default();
    // The container-level tags are authoritative when both levels carry a key;
    // stream tags fill only the gaps. This keeps one file's ID3 and container
    // duplicates from producing an artificial conflict.
    if let Some(object) = document["format"]["tags"].as_object() {
        apply_tags(&mut tags, object);
    }
    if let Some(streams) = document["streams"].as_array() {
        for stream in streams
            .iter()
            .filter(|stream| stream["codec_type"] == "audio")
        {
            if let Some(object) = stream["tags"].as_object() {
                apply_tags(&mut tags, object);
            }
        }
    }
    tags
}

fn apply_tags(tags: &mut EmbeddedTags, object: &serde_json::Map<String, Value>) {
    for (key, value) in object {
        let Some(value) = value.as_str() else {
            continue;
        };
        if value.chars().count() > MAX_TAG_VALUE_CHARS {
            tags.invalid.push("tag_value_too_long");
            continue;
        }
        let value = value.trim();
        if value.is_empty() {
            continue;
        }
        match key.to_ascii_lowercase().as_str() {
            "title" => set(&mut tags.title, normalize_cp1252_c1(value).into_owned()),
            "artist" => set(&mut tags.artist, normalize_cp1252_c1(value).into_owned()),
            "album_artist" | "albumartist" => {
                set(
                    &mut tags.album_artist,
                    normalize_cp1252_c1(value).into_owned(),
                );
            }
            "album" => set(&mut tags.album, normalize_cp1252_c1(value).into_owned()),
            "composer" => set(&mut tags.composer, normalize_cp1252_c1(value).into_owned()),
            "sort_title" | "titlesort" | "title_sort" => {
                set(
                    &mut tags.sort_title,
                    normalize_cp1252_c1(value).into_owned(),
                );
            }
            "comment" => set(&mut tags.comment, normalize_cp1252_c1(value).into_owned()),
            "bpm" => match parse_leading_u16(value, 1_000) {
                Some(number) => set(&mut tags.bpm, number),
                None => tags.invalid.push("bpm"),
            },
            "genre" => set(&mut tags.genre, normalize_cp1252_c1(value).into_owned()),
            "musicbrainz album id" | "musicbrainz_albumid" | "musicbrainz_album_id" => {
                set(&mut tags.musicbrainz_album_id, value.to_owned());
            }
            "musicbrainz artist id" | "musicbrainz_artistid" | "musicbrainz_artist_id" => {
                set(&mut tags.musicbrainz_artist_id, value.to_owned());
            }
            "musicbrainz release group id"
            | "musicbrainz_releasegroupid"
            | "musicbrainz_release_group_id" => {
                set(&mut tags.musicbrainz_release_group_id, value.to_owned());
            }
            // `ffprobe` reports a translated semantic name for most ID3 frames
            // but passes some raw ID3v2 frame identifiers through unchanged. In
            // particular an ID3v2.2 source exposes its year as `TYER`, which the
            // semantic arms below missed entirely. Accept the raw frame keys for
            // the same fields, lowercased: `TRCK`, `TPOS`, and the year frames
            // `TYER` (v2.2), `TYE` (v2.3 release year), `TDRC` (v2.4 recording
            // time), plus the original-release variants `TDOR`/`TORY` that the
            // existing `originalyear` arm already models. A raw key whose value
            // does not parse still reports `invalid` and never fabricates a year.
            "track" | "tracknumber" | "trck" => {
                if let Some(number) = parse_leading_u16(value, 5_000) {
                    set(&mut tags.track_number, number);
                } else if let Some(vinyl) = parse_vinyl_position(value) {
                    set(&mut tags.vinyl_position, vinyl);
                } else {
                    tags.invalid.push("track_number");
                }
            }
            "disc" | "discnumber" | "tpos" => match parse_leading_u16(value, 1_000) {
                Some(number) => set(&mut tags.disc_number, number),
                None => tags.invalid.push("disc_number"),
            },
            "date" | "year" | "originalyear" | "original_year" | "originaldate"
            | "original_date" | "releasedate" | "release_date" | "release date"
            | "album_release_date" | "albumreleasedate" | "tyer" | "tye" | "tdrc" | "tdor"
            | "tory" => match parse_year(value) {
                Some(year) => set(&mut tags.year, year),
                None => tags.invalid.push("year"),
            },
            _ => {}
        }
    }
}

const CP1252_C1: [char; 32] = [
    '\u{20ac}', '\u{0081}', '\u{201a}', '\u{0192}', '\u{201e}', '\u{2026}', '\u{2020}', '\u{2021}',
    '\u{02c6}', '\u{2030}', '\u{0160}', '\u{2039}', '\u{0152}', '\u{008d}', '\u{017d}', '\u{008f}',
    '\u{0090}', '\u{2018}', '\u{2019}', '\u{201c}', '\u{201d}', '\u{2022}', '\u{2013}', '\u{2014}',
    '\u{02dc}', '\u{2122}', '\u{0161}', '\u{203a}', '\u{0153}', '\u{009d}', '\u{017e}', '\u{0178}',
];

/// Map CP1252-in-ISO-8859-1 C1 bytes (`0x80..=0x9F`) emitted by `ffprobe` for
/// mislabeled `ID3v2` tags to their Windows-1252 characters, while leaving the
/// five undefined CP1252 positions (`0x81`, `0x8D`, `0x8F`, `0x90`, `0x9D`)
/// and C0 controls unchanged so `DisplayText::parse` still rejects real
/// control characters.
fn normalize_cp1252_c1(value: &str) -> std::borrow::Cow<'_, str> {
    if !value
        .chars()
        .any(|character| ('\u{0080}'..='\u{009F}').contains(&character))
    {
        return std::borrow::Cow::Borrowed(value);
    }
    let normalized: String = value
        .chars()
        .map(|character| {
            let code = u32::from(character);
            if (0x80..=0x9F).contains(&code) {
                CP1252_C1[(code - 0x80) as usize]
            } else {
                character
            }
        })
        .collect();
    std::borrow::Cow::Owned(normalized)
}

fn set<T>(slot: &mut Option<T>, value: T) {
    if slot.is_none() {
        *slot = Some(value);
    }
}

/// Parse `3`, `03`, `3/12`; reject zero and values above `max`.
fn parse_leading_u16(value: &str, max: u16) -> Option<u16> {
    let head = value.split('/').next()?.trim();
    let number: u16 = head.parse().ok()?;
    (number > 0 && number <= max).then_some(number)
}

/// Parse vinyl side+track notation (`A1`, `B7`, `D3`, `F4`, `a2/10`) into
/// `(side_uppercase, track_on_side)`.
#[must_use]
pub fn parse_vinyl_position(raw: &str) -> Option<(char, u16)> {
    let head = raw.split('/').next()?.trim();
    let mut chars = head.chars();
    let side = chars.next()?;
    if !side.is_ascii_alphabetic() {
        return None;
    }
    let side_upper = side.to_ascii_uppercase();
    if !('A'..='L').contains(&side_upper) {
        return None;
    }
    let rest: String = chars.collect();
    if rest.is_empty() || rest.len() > 2 || !rest.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let number: u16 = rest.parse().ok()?;
    (1..=99).contains(&number).then_some((side_upper, number))
}

/// Parse a four-digit year from `YYYY`, `YYYY-MM-DD` or `YYYY/MM/DD`.
fn parse_year(value: &str) -> Option<u16> {
    let head = value
        .split(['-', '/', 'T', ' '])
        .next()
        .unwrap_or_default()
        .trim();
    if head.len() != 4 || !head.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let year: u16 = head.parse().ok()?;
    (1877..=2200).contains(&year).then_some(year)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tags_are_extracted_case_insensitively_and_bounded() {
        let document = serde_json::json!({
            "format": {
                "tags": {
                    "TITLE": "  This is \"SPECIAL\"  ",
                    "Artist": "Elton John ft. Dua Lipa",
                    "ALBUM": "Album",
                    "album_artist": "Album Artist",
                    "TRACK": "03/12",
                    "disc": "1/2",
                    "DATE": "2001-05-06",
                    "composer": "Composer",
                    "genre": "Rock",
                    "sort_title": "Title, Sorted",
                    "comment": "An editorial note",
                    "bpm": "128"
                }
            }
        });
        let tags = from_document(&document);
        assert_eq!(tags.title.as_deref(), Some("This is \"SPECIAL\""));
        assert_eq!(tags.artist.as_deref(), Some("Elton John ft. Dua Lipa"));
        assert_eq!(tags.track_number, Some(3));
        assert_eq!(tags.disc_number, Some(1));
        assert_eq!(tags.year, Some(2001));
        assert_eq!(tags.genre.as_deref(), Some("Rock"));
        assert_eq!(tags.sort_title.as_deref(), Some("Title, Sorted"));
        assert_eq!(tags.comment.as_deref(), Some("An editorial note"));
        assert_eq!(tags.bpm, Some(128));
        assert_eq!(tags.invalid.len(), 0);
    }

    #[test]
    fn musicbrainz_id_tags_are_preserved_as_evidence() {
        let document = serde_json::json!({
            "format": {
                "tags": {
                    "MusicBrainz Album Id": "11111111-1111-1111-1111-111111111111",
                    "MUSICBRAINZ_ARTISTID": "22222222-2222-2222-2222-222222222222",
                    "musicbrainz_release_group_id": "33333333-3333-3333-3333-333333333333"
                }
            }
        });
        let tags = from_document(&document);
        assert_eq!(
            tags.musicbrainz_album_id.as_deref(),
            Some("11111111-1111-1111-1111-111111111111")
        );
        assert_eq!(
            tags.musicbrainz_artist_id.as_deref(),
            Some("22222222-2222-2222-2222-222222222222")
        );
        assert_eq!(
            tags.musicbrainz_release_group_id.as_deref(),
            Some("33333333-3333-3333-3333-333333333333")
        );
    }

    #[test]
    fn invalid_numbers_and_years_are_reported_not_guessed() {
        let document = serde_json::json!({
            "format": {"tags": {"track": "0", "disc": "side-a", "date": "unknown"}}
        });
        let tags = from_document(&document);
        assert_eq!(tags.track_number, None);
        assert_eq!(tags.disc_number, None);
        assert_eq!(tags.year, None);
        assert!(tags.invalid.contains(&"track_number"));
        assert!(tags.invalid.contains(&"disc_number"));
        assert!(tags.invalid.contains(&"year"));
    }

    #[test]
    fn stream_tags_fill_gaps_but_do_not_override_container_tags() {
        let document = serde_json::json!({
            "format": {"tags": {"title": "Container Title"}},
            "streams": [
                {"codec_type": "audio", "tags": {"title": "Stream Title", "artist": "Stream Artist"}}
            ]
        });
        let tags = from_document(&document);
        assert_eq!(tags.title.as_deref(), Some("Container Title"));
        assert_eq!(tags.artist.as_deref(), Some("Stream Artist"));
    }

    #[test]
    fn oversized_values_are_rejected() {
        let document = serde_json::json!({
            "format": {"tags": {"title": "x".repeat(MAX_TAG_VALUE_CHARS + 1)}}
        });
        let tags = from_document(&document);
        assert_eq!(tags.title, None);
        assert!(tags.invalid.contains(&"tag_value_too_long"));
    }

    fn document_with_tags(pairs: &[(&str, &str)]) -> Value {
        let mut object = serde_json::Map::new();
        for (key, value) in pairs {
            object.insert((*key).to_owned(), Value::String((*value).to_owned()));
        }
        serde_json::json!({"format": {"tags": object}})
    }

    #[test]
    fn raw_id3_year_frames_are_recognized() {
        // `ffprobe` leaves raw ID3v2 frame keys in place for some containers;
        // production exposed the year only as `TYER`, so the semantic arms
        // missed it. The raw keys are matched case-insensitively.
        for (key, value, expected) in [
            ("TYER", "2026", 2026),
            ("tye", "2026", 2026),
            ("TDRC", "2026", 2026),
            ("TYER", "2026-05-01", 2026),
            ("TYE", "2026-05-01", 2026),
            ("TDRC", "2026-05-01", 2026),
            ("TDOR", "1999-01-01", 1999),
            ("TORY", "1999", 1999),
        ] {
            let tags = from_document(&document_with_tags(&[(key, value)]));
            assert_eq!(tags.year, Some(expected), "{key} = {value}");
            assert!(
                !tags.invalid.contains(&"year"),
                "{key} = {value} must not be reported invalid"
            );
        }
    }

    #[test]
    fn raw_id3_track_and_disc_frames_are_recognized() {
        let tags = from_document(&document_with_tags(&[("TRCK", "03/12"), ("TPOS", "1/2")]));
        assert_eq!(tags.track_number, Some(3));
        assert_eq!(tags.disc_number, Some(1));
        assert!(!tags.invalid.contains(&"track_number"));
        assert!(!tags.invalid.contains(&"disc_number"));
    }

    #[test]
    fn unparseable_raw_id3_year_frames_do_not_fabricate_a_year() {
        for key in ["TYER", "TYE", "TDRC"] {
            let tags = from_document(&document_with_tags(&[(key, "unknown")]));
            assert_eq!(tags.year, None, "{key}");
            assert!(tags.invalid.contains(&"year"), "{key}");
        }
    }
    #[test]
    fn release_date_key_aliases_supply_the_year() {
        for key in [
            "release date",
            "releasedate",
            "release_date",
            "ALBUM_RELEASE_DATE",
            "originaldate",
        ] {
            let document = serde_json::json!({
                "format": {"tags": {key: "1996-07-23"}}
            });
            let tags = from_document(&document);
            assert_eq!(tags.year, Some(1996), "{key}");
            assert!(!tags.invalid.contains(&"year"), "{key}");
        }
    }

    #[test]
    fn cp1252_c1_bytes_in_text_tags_are_normalized_and_real_controls_stay_preserved() {
        let document = serde_json::json!({
            "format": {
                "tags": {
                    "title": "Soleste De\u{0092} Bardi",
                    "album": "Until There\u{0092}s Nothing Left",
                    "artist": "Test\u{0096}Artist",
                    "comment": "Keep\u{0090}Control\nLine"
                }
            }
        });
        let tags = from_document(&document);
        assert_eq!(tags.title.as_deref(), Some("Soleste De\u{2019} Bardi"));
        assert_eq!(
            tags.album.as_deref(),
            Some("Until There\u{2019}s Nothing Left")
        );
        assert_eq!(tags.artist.as_deref(), Some("Test\u{2013}Artist"));
        assert_eq!(tags.comment.as_deref(), Some("Keep\u{0090}Control\nLine"));
    }

    #[test]
    fn vinyl_side_track_tags_parse_without_marking_track_number_invalid() {
        let document = serde_json::json!({
            "format": {"tags": {"track": "B7"}}
        });
        let tags = from_document(&document);
        assert_eq!(tags.track_number, None);
        assert_eq!(tags.vinyl_position, Some(('B', 7)));
        assert!(!tags.invalid.contains(&"track_number"));

        assert_eq!(parse_vinyl_position("A1"), Some(('A', 1)));
        assert_eq!(parse_vinyl_position("f4/12"), Some(('F', 4)));
        assert_eq!(parse_vinyl_position("A0"), None);
        assert_eq!(parse_vinyl_position("Z1"), None);
        assert_eq!(parse_vinyl_position("abc"), None);
    }
}
