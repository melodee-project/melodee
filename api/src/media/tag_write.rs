//! ID3-style tag write-back for the Track editor (ADR-0069).
//!
//! A rewrite is a stream copy: existing audio frames, embedded artwork and
//! unmanaged tag frames are preserved, while the bounded managed projection is
//! set or cleared. The result is a new file with a new digest; the caller
//! publishes it through the storage boundary and registers a new asset revision.
//!
//! This module never touches the database and never mutates the source object.

use super::{DURATION_TOLERANCE_MS, MediaError, MediaFacts, inspect, inspect_trusted_with_cancel};
use crate::subprocess;
use serde::Serialize;
use std::path::Path;
use std::process::Command;
use std::time::Duration;

/// Bound for one tag rewrite subprocess.
const REWRITE_TIMEOUT: Duration = Duration::from_secs(300);

/// The bounded tag projection written into a media file.
///
/// `None` means the managed field is cleared. The projection is deterministic
/// from canonical state and contains no arbitrary tag frames.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TagProjection {
    /// Track title.
    pub title: Option<String>,
    /// Track sort title.
    pub sort_title: Option<String>,
    /// Performing artist billing.
    pub artist: Option<String>,
    /// Release main artist billing.
    pub album_artist: Option<String>,
    /// Release title.
    pub album: Option<String>,
    /// Release original year.
    pub year: Option<i16>,
    /// Membership position.
    pub track_number: Option<i16>,
    /// Membership disc number.
    pub disc_number: Option<i16>,
    /// Canonical genre list rendered for players.
    pub genre: Option<String>,
    /// Composer credits.
    pub composer: Option<String>,
    /// Editorial comment.
    pub comment: Option<String>,
    /// Editorial BPM.
    pub bpm: Option<i16>,
}

impl TagProjection {
    /// The complete managed key/value set, including empty values that clear a
    /// previously written tag.
    #[must_use]
    pub fn metadata_pairs(&self) -> Vec<(&'static str, String)> {
        let text = |value: &Option<String>| value.clone().unwrap_or_default();
        let number = |value: Option<i16>| value.map_or_else(String::new, |value| value.to_string());
        vec![
            ("title", text(&self.title)),
            ("sort_title", text(&self.sort_title)),
            ("artist", text(&self.artist)),
            ("album_artist", text(&self.album_artist)),
            ("album", text(&self.album)),
            ("date", number(self.year)),
            ("track", number(self.track_number)),
            ("disc", number(self.disc_number)),
            ("genre", text(&self.genre)),
            ("composer", text(&self.composer)),
            ("comment", text(&self.comment)),
            ("bpm", number(self.bpm)),
        ]
    }

    /// Whether the projection can identify a Track title.
    #[must_use]
    pub fn has_title(&self) -> bool {
        self.title
            .as_deref()
            .is_some_and(|value| !value.trim().is_empty())
    }
}

/// Write the managed projection into a new file via a verified stream copy.
///
/// The source file is probed for its codec and duration; the output must decode,
/// keep the same codec and stay within the duration tolerance. The source file
/// is never modified.
///
/// # Errors
/// Returns [`MediaError::ToolMissing`] when `ffmpeg`/`ffprobe` are absent,
/// [`MediaError::ToolFailed`] when the rewrite fails,
/// [`MediaError::OutputInvalid`] when the output no longer matches the source
/// audio and [`MediaError::Io`] for filesystem failures.
pub fn rewrite(
    source: &Path,
    destination: &Path,
    tags: &TagProjection,
) -> Result<MediaFacts, MediaError> {
    if !tags.has_title() {
        return Err(MediaError::OutputInvalid {
            detail: "a media title is required for a tag write".to_owned(),
        });
    }
    if source == destination {
        return Err(MediaError::OutputInvalid {
            detail: "tag write must produce a new file".to_owned(),
        });
    }
    let source_facts = inspect_trusted_with_cancel(source, &|| false)?;
    let mut command = Command::new("ffmpeg");
    command
        .args(["-v", "error", "-nostdin", "-y", "-i"])
        .arg(source)
        .args([
            "-map",
            "0",
            "-c",
            "copy",
            "-write_id3v2",
            "1",
            "-id3v2_version",
            "3",
        ]);
    for (key, value) in tags.metadata_pairs() {
        command.arg("-metadata").arg(format!("{key}={value}"));
    }
    command.arg(destination);
    let output = subprocess::run(
        command,
        subprocess::OutputLimits {
            stdout: 1024 * 1024,
            stderr: 64 * 1024,
        },
        REWRITE_TIMEOUT,
        &|| false,
    )
    .map_err(|error| match error {
        subprocess::BoundedError::Io(error) if error.kind() == std::io::ErrorKind::NotFound => {
            MediaError::ToolMissing { tool: "ffmpeg" }
        }
        subprocess::BoundedError::Io(error) => MediaError::Io(error),
        other => MediaError::ToolFailed {
            operation: "tag-rewrite",
            detail: format!("tag rewrite failed: {other:?}"),
        },
    })?
    .into_output();
    if !output.status.success() {
        return Err(MediaError::ToolFailed {
            operation: "tag-rewrite",
            detail: super::stderr_tail(&output.stderr),
        });
    }
    let output_facts = inspect(destination)?;
    if !output_facts.decode_verified {
        return Err(MediaError::OutputInvalid {
            detail: "tag rewrite output did not decode".to_owned(),
        });
    }
    if output_facts.codec != source_facts.codec {
        return Err(MediaError::OutputInvalid {
            detail: format!(
                "tag rewrite changed codec {} -> {}",
                source_facts.codec, output_facts.codec
            ),
        });
    }
    let difference = output_facts.duration_ms.abs_diff(source_facts.duration_ms);
    if difference > DURATION_TOLERANCE_MS {
        return Err(MediaError::OutputInvalid {
            detail: format!(
                "tag rewrite duration changed by {difference} ms (allowed {DURATION_TOLERANCE_MS})"
            ),
        });
    }
    Ok(output_facts)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn projection() -> TagProjection {
        TagProjection {
            title: Some("Corrected Title".to_owned()),
            sort_title: Some("Title, Corrected".to_owned()),
            artist: Some("Example Artist".to_owned()),
            album_artist: Some("Example Artist".to_owned()),
            album: Some("Example Album".to_owned()),
            year: Some(1999),
            track_number: Some(3),
            disc_number: Some(1),
            genre: Some("Rock".to_owned()),
            composer: Some("Example Composer".to_owned()),
            comment: Some("Editorial note".to_owned()),
            bpm: Some(120),
        }
    }

    #[test]
    fn projection_sets_and_clears_every_managed_key() {
        let pairs = projection().metadata_pairs();
        assert_eq!(pairs.len(), 12);
        assert!(pairs.contains(&("title", "Corrected Title".to_owned())));
        assert!(pairs.contains(&("date", "1999".to_owned())));
        assert!(pairs.contains(&("comment", "Editorial note".to_owned())));
        let clear = TagProjection {
            title: Some("T".to_owned()),
            ..TagProjection::default()
        }
        .metadata_pairs();
        assert!(clear.contains(&("artist", String::new())));
        assert!(clear.contains(&("date", String::new())));
    }

    #[test]
    fn rewrite_sets_tags_and_preserves_the_source() {
        let dir = std::env::temp_dir().join(format!(
            "melodee-tag-write-{}-{}",
            std::process::id(),
            uuid_like()
        ));
        fs::create_dir_all(&dir).expect("work dir");
        let source = dir.join("source.mp3");
        let destination = dir.join("tagged.mp3");
        let status = Command::new("ffmpeg")
            .args([
                "-v",
                "error",
                "-y",
                "-f",
                "lavfi",
                "-i",
                "sine=frequency=440:duration=1:sample_rate=44100",
                "-ac",
                "2",
                "-c:a",
                "libmp3lame",
                "-b:a",
                "192k",
            ])
            .arg(&source)
            .status()
            .expect("ffmpeg");
        assert!(status.success());
        let before = fs::metadata(&source).expect("source metadata").len();
        let facts = rewrite(&source, &destination, &projection()).expect("rewrite");
        assert!(facts.decode_verified);
        assert_eq!(
            fs::metadata(&source).expect("source metadata").len(),
            before,
            "source object must not be mutated"
        );
        let tags = super::super::tags::probe(&destination).expect("probe");
        assert_eq!(tags.title.as_deref(), Some("Corrected Title"));
        assert_eq!(tags.year, Some(1999));
        assert_eq!(tags.track_number, Some(3));
        assert_eq!(tags.artist.as_deref(), Some("Example Artist"));
        assert_eq!(tags.genre.as_deref(), Some("Rock"));
        let _ = fs::remove_dir_all(dir);
    }

    fn uuid_like() -> String {
        use std::time::{SystemTime, UNIX_EPOCH};
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |value| value.as_nanos());
        format!("{nanos:x}")
    }
}
