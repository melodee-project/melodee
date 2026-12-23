//! Inbound file/directory classification helpers (ADR-0079, ADR-0084, ADR-0094).

use std::path::Path;

/// Focused classifier for non-candidate inbound files and audiobook sources.
#[derive(Debug, Clone, Copy, Default)]
pub struct AudiobookClassifier;

impl AudiobookClassifier {
    /// Stable reason for a visible file directly in the drop root that the
    /// watcher ignores (the drop root is never a release candidate).
    #[must_use]
    pub fn root_file_reason(name: &str) -> &'static str {
        let extension = Path::new(name)
            .extension()
            .and_then(|value| value.to_str())
            .map_or_default(str::to_ascii_lowercase);
        if extension == "m4b" {
            "root.audiobook_container"
        } else if crate::ingest::source::audio_extensions().contains(&extension.as_str()) {
            "root.audio_file"
        } else if extension == "resume" || name.to_ascii_lowercase().contains(".resume") {
            "root.downloader_state"
        } else if matches!(
            extension.as_str(),
            "txt" | "nfo" | "json" | "jpg" | "jpeg" | "png"
        ) {
            "root.metadata_or_artwork"
        } else {
            "root.non_media"
        }
    }

    /// Whether a candidate directory is an excluded audiobook/spoken-word
    /// source rather than a music release.
    ///
    /// Detection is based on explicit audiobook markers in the inbound path or
    /// contiguous chapter/part filenames (`...-Part01.mp3`) plus a series/book
    /// marker; it never guesses from duration.
    #[must_use]
    pub fn is_excluded_directory(
        source_path: &str,
        audio_names: &[String],
        has_m4b_container: bool,
    ) -> bool {
        if has_m4b_container {
            return true;
        }
        if audio_names.is_empty() {
            return false;
        }
        let path_lower = source_path.to_ascii_lowercase();
        let path_marker = [
            "audiobook",
            "audio book",
            "spoken word",
            "unabridged",
            "abridged",
            "(abook)",
            "h\u{f6}rspiel",
            "hoerspiel",
            "h\u{f6}rbuch",
            "horbuch",
            "radio play",
            "radio drama",
            "radio theatre",
        ]
        .iter()
        .any(|marker| path_lower.contains(marker));
        if path_marker {
            return true;
        }
        let all_parts = audio_names
            .iter()
            .all(|name| is_audiobook_part_filename(name));
        if !all_parts {
            return false;
        }
        let series_marker = path_lower.contains("series")
            || path_lower.contains("book ")
            || path_lower.contains("novel");
        audio_names.len() >= 3 && (series_marker || audio_names.len() >= 5)
    }
}

fn is_audiobook_part_filename(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    if lower.contains("chapter") || lower.contains("kapitel") {
        return true;
    }
    for prefix in ["-part", "_part", " part"] {
        let mut search = lower.as_str();
        while let Some(idx) = search.find(prefix) {
            let after = &search[idx + prefix.len()..];
            let trimmed = after.trim_start_matches([' ', '-', '_', '.']);
            if trimmed.as_bytes().first().is_some_and(u8::is_ascii_digit) {
                return true;
            }
            search = after;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_root_files_and_audiobook_directories() {
        assert_eq!(
            AudiobookClassifier::root_file_reason("book.m4b"),
            "root.audiobook_container"
        );
        assert_eq!(
            AudiobookClassifier::root_file_reason("download.resume"),
            "root.downloader_state"
        );
        assert_eq!(
            AudiobookClassifier::root_file_reason("track.flac"),
            "root.audio_file"
        );
        let parts = vec![
            "The Library of the Unwritten-Part01.mp3".to_owned(),
            "The Library of the Unwritten-Part02.mp3".to_owned(),
            "The Library of the Unwritten-Part03.mp3".to_owned(),
        ];
        assert!(AudiobookClassifier::is_excluded_directory(
            "complete/LIBRARY OF THE UNWRITTEN SERIES/1 The Library of the Unwritten",
            &parts,
            false
        ));
        let roman_ep = vec![
            "01 - Part I_ Realization.mp3".to_owned(),
            "02 - Part II_ Through My Fingertips.mp3".to_owned(),
            "03 - Part III_ Trauma Dump.mp3".to_owned(),
            "04 - Part IV_ Murphy's Law.mp3".to_owned(),
            "05 - Part V_ By My Own Hand.mp3".to_owned(),
        ];
        assert!(!AudiobookClassifier::is_excluded_directory(
            "complete/Made in Taiwan - A Loss of Control (2025)",
            &roman_ep,
            false
        ));
        assert!(AudiobookClassifier::is_excluded_directory(
            "complete/Some Release",
            &[],
            true
        ));
        assert!(!AudiobookClassifier::is_excluded_directory(
            "complete/Artist - Album",
            &["01 - Track.flac".to_owned(), "02 - Other.flac".to_owned()],
            false
        ));
    }
}
