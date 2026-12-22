//! Deterministic local image classification (ADR-0100).
//!
//! A filename alone never establishes ownership or purpose. The classifier uses
//! a bounded set of conventional stems together with the directory context and
//! the resolved Release/Artist names. It is intentionally conservative: technical
//! analysis and provenance screenshots are excluded, thumbnails never become a
//! primary, and an unrecognised image is retained as unknown additional imagery
//! only when its owner is already unambiguous.
//!
//! No filesystem access happens here. The caller verifies source identity and
//! decodes the bytes through the shared artwork pipeline.

use std::path::Path;

use melodee_domain::text::search_key;

use crate::artwork::{ArtworkPurpose, OwnerKind};

/// Classification action for one local image.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalImageClassification {
    /// Owner kind the path context can attribute.
    pub owner: OwnerKind,
    /// Image purpose.
    pub purpose: ArtworkPurpose,
    /// Whether this image may satisfy the owner's missing primary.
    pub primary_candidate: bool,
    /// Whether the file is a thumbnail of another image.
    pub thumbnail: bool,
    /// Whether the image is technical analysis or source provenance and must
    /// never be stored as artwork.
    pub excluded: bool,
    /// Stable explanation used in audit records.
    pub reason: &'static str,
}

/// Supported local image extensions. WebP is deliberately absent: accepting a
/// suffix does not establish decode support (the artwork pipeline accepts JPEG
/// and PNG for ingestion; operator uploads have their own explicit policy).
const IMAGE_EXTENSIONS: [&str; 3] = ["jpg", "jpeg", "png"];

fn extension(name: &str) -> Option<String> {
    Path::new(name)
        .extension()
        .and_then(|value| value.to_str())
        .map(str::to_lowercase)
        .filter(|extension| IMAGE_EXTENSIONS.contains(&extension.as_str()))
}

fn key(value: &str) -> Option<String> {
    let normalized = value
        .replace(['\u{2018}', '\u{2019}'], "'")
        .replace(['\u{201c}', '\u{201d}'], "\"");
    search_key(&normalized).map(|key| key.as_str().to_owned())
}

fn file_stem(name: &str) -> String {
    Path::new(name)
        .file_stem()
        .and_then(|value| value.to_str())
        .unwrap_or(name)
        .to_lowercase()
}

fn contains_marker(stem: &str, marker: &str) -> bool {
    let normalized = stem
        .split(|character: char| !character.is_ascii_alphanumeric())
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    let padded = format!(" {normalized} ");
    padded.contains(&format!(" {marker} "))
}

fn is_technical(stem: &str, hint: &str) -> bool {
    const MARKERS: [&str; 11] = [
        "spectrogram",
        "spek",
        "waveform",
        "wave form",
        "audiocheck",
        "audio check",
        "aucdtect",
        "loudness",
        "fft",
        "dr meter",
        "dr value",
    ];
    if MARKERS.iter().any(|marker| contains_marker(stem, marker)) {
        return true;
    }
    // "Spectrum", "Frequency" and "Tracks" are common release titles. They are
    // technical only inside an explicit analysis context such as Tau Spectrum
    // or a Tau-prefixed analysis export.
    if hint.split('/').any(|part| part.contains("tau spectrum")) {
        return true;
    }
    if stem.starts_with("tau ") {
        return stem.contains("spectrum")
            || stem.contains("frequency")
            || stem.contains("tracks")
            || stem.contains("cd info");
    }
    false
}

fn is_provenance(stem: &str) -> bool {
    const MARKERS: [&str; 8] = [
        "pirate bay",
        "piratebay",
        "screenshot",
        "screen shot",
        "torrent",
        "source proof",
        "tracklist",
        "proof",
    ];
    MARKERS.iter().any(|marker| contains_marker(stem, marker))
}

fn is_thumbnail(stem: &str) -> bool {
    stem.starts_with("mini-")
        || stem.starts_with("mini_")
        || stem.ends_with("_min")
        || stem.ends_with("-min")
        || stem.ends_with("_thumb")
        || stem.ends_with("-thumb")
        || stem.ends_with(" thumbnail")
        || stem.ends_with("_small")
        || stem.ends_with("-small")
        || stem.ends_with("_preview")
        || stem.ends_with("-preview")
}

/// Remove a trailing separator/number suffix for conventional stems.
fn stem_base(stem: &str) -> &str {
    let trimmed = stem.trim_end_matches(|character: char| {
        character.is_ascii_digit() || matches!(character, ' ' | '-' | '_' | '.')
    });
    if trimmed.is_empty() { stem } else { trimmed }
}

fn matches_any(stem: &str, names: &[&str]) -> bool {
    names.iter().any(|name| {
        stem == *name
            || stem_base(stem) == *name
            || stem.strip_prefix(name).is_some_and(|rest| {
                rest.is_empty()
                    || rest.starts_with(|character: char| {
                        matches!(character, ' ' | '-' | '_' | '.' | '(')
                    })
            })
    })
}

fn matches_any_bounded(stem: &str, names: &[&str]) -> bool {
    names.iter().any(|name| {
        if stem == *name || stem_base(stem) == *name {
            return true;
        }
        stem.strip_prefix(name).is_some_and(|rest| {
            let rest = rest.trim_start_matches([' ', '-', '_', '.']);
            let rest = rest
                .strip_prefix('(')
                .and_then(|value| value.strip_suffix(')'))
                .unwrap_or(rest);
            !rest.is_empty() && rest.chars().all(|character| character.is_ascii_digit())
        })
    })
}

fn parent_hint(relative: &Path) -> String {
    let mut hints = Vec::new();
    for component in relative.parent().into_iter().flat_map(Path::components) {
        if let std::path::Component::Normal(part) = component {
            hints.push(part.to_string_lossy().to_lowercase());
        }
    }
    hints.join("/")
}

fn directory_owner(hint: &str) -> Option<OwnerKind> {
    if hint.split('/').any(|part| {
        part.split(|character: char| !character.is_ascii_alphanumeric())
            .any(|token| matches!(token, "band" | "artist" | "portrait"))
    }) {
        return Some(OwnerKind::Artist);
    }
    None
}

fn numbered_suffix(rest: &str) -> bool {
    let trimmed = rest.trim_start_matches([' ', '-', '_', '.']);
    !trimmed.is_empty() && trimmed.chars().all(|character| character.is_ascii_digit())
}

/// Classify one local image using its relative path and any resolved names.
///
/// `artist` and `release` are optional because ART-09 may recover imagery when
/// audio identification failed. They only strengthen an otherwise explicit
/// filename; they never manufacture ownership.
#[must_use]
#[allow(clippy::too_many_lines)] // explicit branch order and input breadth
pub fn classify(
    relative: &Path,
    artist: Option<&str>,
    release: Option<&str>,
) -> LocalImageClassification {
    let name = relative
        .file_name()
        .and_then(|value| value.to_str())
        .unwrap_or_default();
    let stem = file_stem(name);
    let hint = parent_hint(relative);
    let directory_artist = directory_owner(&hint) == Some(OwnerKind::Artist);
    let mut result = LocalImageClassification {
        owner: if directory_artist {
            OwnerKind::Artist
        } else {
            OwnerKind::Release
        },
        purpose: ArtworkPurpose::Unknown,
        primary_candidate: false,
        thumbnail: is_thumbnail(&stem),
        excluded: false,
        reason: "unknown",
    };

    if extension(name).is_none() {
        result.excluded = true;
        result.reason = "not-image";
        return result;
    }
    let technical = is_technical(&stem, &hint);
    let provenance = is_provenance(&stem);
    let release_key = release.and_then(key);
    let file_key = key(&stem);
    let title_collision = release_key.is_some() && release_key == file_key;
    if title_collision && (technical || provenance) {
        result.owner = OwnerKind::Release;
        result.purpose = ArtworkPurpose::Unknown;
        result.primary_candidate = false;
        result.reason = if technical {
            "ambiguous-technical-name"
        } else {
            "ambiguous-provenance-name"
        };
        return result;
    }
    if technical {
        result.excluded = true;
        result.reason = "technical";
        return result;
    }
    if stem == "jolly roger" {
        result.owner = OwnerKind::Release;
        result.purpose = ArtworkPurpose::Unknown;
        result.primary_candidate = false;
        if release.and_then(key).as_deref() == key(&stem).as_deref() {
            result.reason = "ambiguous-provenance-name";
            return result;
        }
        result.excluded = true;
        result.reason = "provenance";
        return result;
    }
    if provenance {
        result.excluded = true;
        result.reason = "provenance";
        return result;
    }

    let artist_key = artist.and_then(key);
    let combined = match (artist, release) {
        (Some(artist), Some(release)) => key(&format!("{artist} - {release}")),
        _ => None,
    };

    // High-confidence artist conventions.
    if matches_any_bounded(&stem, &["logo", "artistlogo", "artist logo", "band logo"])
        || (stem.starts_with("logo") && hint.contains("band"))
    {
        result.owner = OwnerKind::Artist;
        result.purpose = ArtworkPurpose::ArtistLogo;
        result.primary_candidate = false;
        result.reason = "artist-logo";
        return result;
    }
    let band_or_artist = stem == "artist"
        || stem == "band"
        || ["artist", "band"]
            .iter()
            .any(|base| stem.strip_prefix(base).is_some_and(numbered_suffix));
    let named_artist = artist_key.is_some() && file_key == artist_key;
    if (band_or_artist && !stem.contains("soundtrack")) || named_artist {
        result.owner = OwnerKind::Artist;
        result.purpose = ArtworkPurpose::ArtistPortrait;
        result.primary_candidate = !result.thumbnail;
        result.reason = if named_artist {
            "artist-name"
        } else {
            "artist-convention"
        };
        return result;
    }
    // Non-front packaging and disc evidence.
    if matches_any(&stem, &["back", "rear", "backcover", "back cover"]) {
        result.purpose = ArtworkPurpose::Back;
        result.reason = "back-cover";
        return result;
    }
    if matches_any(&stem, &["disc", "cd", "cd1", "cd2", "disk"]) || stem.contains(".cd") {
        result.purpose = ArtworkPurpose::Disc;
        result.reason = "disc";
        return result;
    }
    if matches_any(&stem, &["label", "labels"]) {
        result.purpose = ArtworkPurpose::Label;
        result.reason = "label";
        return result;
    }
    if matches_any(&stem, &["matrix", "runout", "etching"]) {
        result.purpose = ArtworkPurpose::Matrix;
        result.reason = "matrix";
        return result;
    }
    if matches_any(&stem, &["digipack", "digipak", "packaging", "sleeve"]) {
        result.purpose = ArtworkPurpose::Packaging;
        result.reason = "packaging";
        return result;
    }
    if matches_any(
        &stem,
        &["booklet", "booklets", "inlay", "insert", "inside", "page"],
    ) || (hint.contains("scan") && !hint.contains("band"))
        || hint.contains("booklet")
    {
        result.purpose = ArtworkPurpose::Booklet;
        result.reason = "booklet";
        return result;
    }

    // Release-specific named cover. The exact release title (or an explicit
    // `-Cover` suffix) is evidence; a bare `01.jpg` is not.
    let named_release = release.and_then(key).is_some_and(|release_key| {
        file_key.as_deref().is_some_and(|file_key| {
            file_key == release_key
                || file_key
                    .strip_prefix(&release_key)
                    .and_then(|rest| rest.trim_start_matches([' ', '-']).strip_prefix("cover"))
                    .is_some_and(str::is_empty)
        })
    });
    if named_release || (combined.is_some() && file_key == combined) {
        result.purpose = ArtworkPurpose::Front;
        result.primary_candidate = !result.thumbnail;
        result.reason = "release-name";
        return result;
    }

    // Explicit front conventions. Artist-scoped directories never promote a
    // generic front name to a Release cover.
    if !directory_artist
        && matches_any_bounded(
            &stem,
            &[
                "cover",
                "front",
                "front cover",
                "cover front",
                "albumart",
                "album art",
                "album",
                "art",
                "folder",
            ],
        )
    {
        result.purpose = ArtworkPurpose::Front;
        result.primary_candidate = !result.thumbnail;
        result.reason = "front-convention";
        return result;
    }

    // A thumbnail of a known front still carries front purpose so recovery can
    // use it only as the last-resort fallback.
    if result.thumbnail && (stem.contains("front") || stem.contains("cover")) {
        result.purpose = ArtworkPurpose::Front;
        result.primary_candidate = false;
        result.reason = "front-thumbnail";
        return result;
    }

    // Preserve unknown release imagery for review, never as a primary.
    result.purpose = ArtworkPurpose::Unknown;
    result.primary_candidate = false;
    result.reason = "unknown";
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    fn classify_path(path: &str) -> LocalImageClassification {
        classify(Path::new(path), Some("Winger"), Some("Pull"))
    }

    #[test]
    fn release_titles_colliding_with_sticker_names_remain_ambiguous() {
        for (name, reason) in [
            ("Proof.jpg", "ambiguous-provenance-name"),
            ("Tracklist.jpg", "ambiguous-provenance-name"),
            ("Loudness.jpg", "ambiguous-technical-name"),
        ] {
            let classification = classify(
                Path::new(name),
                Some("Artist"),
                Some(name.trim_end_matches(".jpg")),
            );
            assert!(
                !classification.excluded,
                "{name} must not be excluded: {classification:?}"
            );
            assert!(!classification.primary_candidate, "{name}");
            assert_eq!(classification.reason, reason, "{name}");
        }
    }

    #[test]
    fn conventional_names_accept_only_bounded_numbered_suffixes() {
        let release = "Example Release";
        for name in ["Cover Band.jpg", "Album Version.jpg", "Art Gallery.jpg"] {
            let classification = classify(Path::new(name), Some("Example Artist"), Some(release));
            assert_ne!(
                classification.purpose,
                ArtworkPurpose::Front,
                "{name} must not be a generic front: {classification:?}"
            );
        }
        for name in [
            "Cover 01.jpg",
            "Cover (1).jpg",
            "Album Art.jpg",
            "Front Cover.jpg",
        ] {
            let classification = classify(Path::new(name), Some("Example Artist"), Some(release));
            assert_eq!(classification.purpose, ArtworkPurpose::Front, "{name}");
            assert!(classification.primary_candidate, "{name}");
        }
    }

    #[test]
    fn packaging_evidence_precedes_a_release_title_front() {
        let back = classify(Path::new("Back.jpg"), Some("Artist"), Some("Back"));
        assert_eq!(back.purpose, ArtworkPurpose::Back);
        assert_eq!(back.reason, "back-cover");
    }

    #[test]
    fn conventional_fronts_and_thumbnails_are_distinct() {
        let front = classify_path("Cover.jpg");
        assert_eq!(front.purpose, ArtworkPurpose::Front);
        assert!(front.primary_candidate);
        let thumb = classify_path("Cover_min.jpg");
        assert_eq!(thumb.purpose, ArtworkPurpose::Front);
        assert!(thumb.thumbnail);
        assert!(!thumb.primary_candidate);
    }

    #[test]
    fn technical_and_provenance_images_are_excluded() {
        assert!(classify_path("Album.Spectrogram.png").excluded);
        assert!(classify_path("spek.png").excluded);
        assert!(classify_path("The Pirate Bay.png").excluded);
    }

    #[test]
    fn artist_logo_is_not_a_portrait() {
        let logo = classify_path("logo.png");
        assert_eq!(logo.owner, OwnerKind::Artist);
        assert_eq!(logo.purpose, ArtworkPurpose::ArtistLogo);
        assert!(!logo.primary_candidate);
        let band = classify_path("Band 02.jpg");
        assert_eq!(band.owner, OwnerKind::Artist);
        assert_eq!(band.purpose, ArtworkPurpose::ArtistPortrait);
        assert!(band.primary_candidate);
    }

    #[test]
    fn named_release_and_directory_context() {
        let named = classify_path("Winger - Pull.jpg");
        assert_eq!(named.purpose, ArtworkPurpose::Front);
        assert!(named.primary_candidate);
        let scans = classify_path("Kinks Scans/01.jpg");
        assert_eq!(scans.purpose, ArtworkPurpose::Booklet);
        assert!(!scans.primary_candidate);
        let cover = classify_path("Cover/01.jpg");
        assert_eq!(cover.purpose, ArtworkPurpose::Unknown);
        assert!(!cover.primary_candidate);
    }

    #[test]
    fn analysis_names_do_not_exclude_normal_release_titles() {
        for title in ["Spectrum.jpg", "Tracks.png", "Frequency.png"] {
            let release = title.rsplit_once('.').expect("extension").0;
            let classified = classify(Path::new(title), Some("Example Artist"), Some(release));
            assert_eq!(classified.purpose, ArtworkPurpose::Front, "{title}");
            assert!(classified.primary_candidate, "{title}");
        }
        for title in [
            "Tau Tracks.png",
            "Tau CD Info.png",
            "Tau Spectrum/Cover.jpg",
        ] {
            assert!(classify_path(title).excluded, "{title}");
        }
    }

    #[test]
    fn artist_substrings_and_numbered_directories_are_not_guesses() {
        for title in [
            "Bandicoot.jpg",
            "band live.jpg",
            "Artist Unknown - Frontiers.jpg",
        ] {
            let classified = classify_path(title);
            assert_eq!(classified.purpose, ArtworkPurpose::Unknown, "{title}");
            assert!(!classified.primary_candidate, "{title}");
        }
        let numbered = classify_path("Band & Logo/01.jpg");
        assert_eq!(numbered.purpose, ArtworkPurpose::Unknown);
        assert!(!numbered.primary_candidate);
        for card in ["Card 01.jpg", "Card 02.jpg"] {
            let classified = classify_path(card);
            assert_eq!(classified.purpose, ArtworkPurpose::Unknown, "{card}");
            assert!(!classified.primary_candidate, "{card}");
        }
    }

    #[test]
    fn directory_owner_markers_are_whole_words() {
        let band = classify_path("Band & Logo/01.jpg");
        assert_eq!(band.owner, OwnerKind::Artist);
        let bandwidth = classify_path("Bandwidth/01.jpg");
        assert_eq!(bandwidth.owner, OwnerKind::Release);
        let artists = classify_path("Artists/01.jpg");
        assert_eq!(artists.owner, OwnerKind::Release);
    }

    #[test]
    fn unicode_and_unknown_are_safe() {
        let unicode = classify_path("НЕ Для тех кому за 50 [45].jpg");
        assert_eq!(unicode.purpose, ArtworkPurpose::Unknown);
        assert!(!unicode.primary_candidate);
        let weird = classify_path("Golden Ballads.a-a1.jpg");
        assert_eq!(weird.purpose, ArtworkPurpose::Unknown);
        assert!(!weird.primary_candidate);
    }
}
