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
            && self.disc_number.is_none()
            && self.year.is_none()
            && self.composer.is_none()
            && self.sort_title.is_none()
            && self.comment.is_none()
            && self.bpm.is_none()
            && self.genre.is_none()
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
            "title" => set(&mut tags.title, value.to_owned()),
            "artist" => set(&mut tags.artist, value.to_owned()),
            "album_artist" | "albumartist" => set(&mut tags.album_artist, value.to_owned()),
            "album" => set(&mut tags.album, value.to_owned()),
            "composer" => set(&mut tags.composer, value.to_owned()),
            "sort_title" | "titlesort" | "title_sort" => {
                set(&mut tags.sort_title, value.to_owned());
            }
            "comment" => set(&mut tags.comment, value.to_owned()),
            "bpm" => match parse_leading_u16(value, 1_000) {
                Some(number) => set(&mut tags.bpm, number),
                None => tags.invalid.push("bpm"),
            },
            "genre" => set(&mut tags.genre, value.to_owned()),
            "track" | "tracknumber" => match parse_leading_u16(value, 5_000) {
                Some(number) => set(&mut tags.track_number, number),
                None => tags.invalid.push("track_number"),
            },
            "disc" | "discnumber" => match parse_leading_u16(value, 1_000) {
                Some(number) => set(&mut tags.disc_number, number),
                None => tags.invalid.push("disc_number"),
            },
            "date" | "year" | "originalyear" => match parse_year(value) {
                Some(year) => set(&mut tags.year, year),
                None => tags.invalid.push("year"),
            },
            _ => {}
        }
    }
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
}
