//! Automatic Release cover detection during ingestion.
//!
//! Two detection lanes, tried in evidence order:
//!
//! 1. a conventional cover file inside the discovered Release tree
//!    (`cover`/`front`/`albumart`/`album`/`art`/`folder` + `.jpg`/`.jpeg`/`.png`);
//! 2. the first embedded attached picture on any audio file of the Release.
//!
//! Every candidate must pass the same verification a browser upload must pass:
//! the file is re-opened without following symlinks, read under a hard byte
//! bound, decoded by `ffprobe`, and must be at least [`MIN_COVER_PIXELS`] on
//! both edges. A tiny favicon-style embedded image therefore never becomes a
//! canonical cover. Detection never mutates the source tree and never
//! overwrites artwork an owner already set; only an owner with no current
//! artwork receives an automatic import (`source_kind = auto_ingest`).

use std::path::{Path, PathBuf};
use std::process::Command;

use melodee_domain::public_id::{PublicId, kind};
use melodee_domain::reporting::Timestamp;
use sqlx::PgPool;
use sqlx::types::Uuid;

use crate::artwork::{self, OwnerKind};
use crate::ingest::source::FileIdentity;
use crate::storage::Volume;

/// Minimum accepted width and height, in pixels, for an automatic cover.
pub const MIN_COVER_PIXELS: u32 = 300;
/// Hard read bound for one candidate image file.
const MAX_IMAGE_BYTES: u64 = 20 * 1024 * 1024;
/// Maximum candidate files considered per name preference.
const MAX_CANDIDATES: usize = 16;
/// Maximum tree depth scanned for cover files.
const MAX_DEPTH: usize = 4;
/// Maximum embedded-picture probes before giving up.
const MAX_EMBEDDED_PROBES: usize = 8;
/// Preference order for conventional cover file names.
const NAME_PREFERENCE: [&str; 6] = ["cover", "front", "albumart", "album", "art", "folder"];
/// Accepted cover extensions.
const IMAGE_EXTENSIONS: [&str; 3] = ["jpg", "jpeg", "png"];

/// Where one verified cover image was found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CoverOrigin {
    /// A conventional cover file inside the Release tree (relative path).
    File {
        /// Path relative to the Release root (never absolute).
        relative_path: String,
    },
    /// An attached picture embedded in an audio file.
    Embedded {
        /// Audio file path relative to the Release root.
        audio_relative_path: String,
    },
}

/// One detected, size-verified cover image and its decoded facts.
#[derive(Debug, Clone)]
pub struct DetectedCover {
    /// Where it came from.
    pub origin: CoverOrigin,
    /// Authoritative image bytes.
    pub bytes: Vec<u8>,
    /// Declared media type of the bytes.
    pub media_type: &'static str,
    /// Verified width.
    pub width: u32,
    /// Verified height.
    pub height: u32,
}

/// What automatic cover attachment did for one ingestion.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CoverOutcome {
    /// A verified cover was imported as a new artwork revision.
    Attached {
        /// Artwork public id (hyphenated).
        artwork_id: String,
        /// Assigned revision.
        revision: i32,
        /// Human-readable origin.
        origin: String,
    },
    /// The owner already has current artwork; nothing was overwritten.
    AlreadyPresent,
    /// No candidate passed verification; the Release simply has no usable cover.
    None,
    /// Detection/import failed for a stable reason. Attachment is best-effort
    /// and never fails the ingestion itself.
    Failed {
        /// Stable reason code.
        reason: &'static str,
    },
}

impl CoverOutcome {
    /// Stable audit detail for the outcome.
    #[must_use]
    pub fn audit_detail(&self) -> String {
        match self {
            Self::Attached {
                artwork_id,
                revision,
                origin,
            } => format!("attached artwork={artwork_id} revision={revision} origin={origin}"),
            Self::AlreadyPresent => "owner already has current artwork".to_owned(),
            Self::None => "no verified cover found".to_owned(),
            Self::Failed { reason } => format!("cover attachment failed: {reason}"),
        }
    }
}

/// Scan the Release tree for conventional cover files, best candidate first.
///
/// Symlinks and hidden entries are skipped, matching source discovery. The scan
/// is bounded by depth and candidate count; it never follows links out of the
/// Release root.
#[must_use]
pub fn find_cover_files(root: &Path) -> Vec<PathBuf> {
    let mut found: Vec<(usize, usize, PathBuf)> = Vec::new();
    collect_candidates(root, root, 0, &mut found);
    found.sort_by(|left, right| {
        left.0
            .cmp(&right.0)
            .then(left.1.cmp(&right.1))
            .then(left.2.cmp(&right.2))
    });
    found.truncate(MAX_CANDIDATES);
    found.into_iter().map(|(_, _, path)| path).collect()
}

/// Scan the direct children of one release-root cover directory (ADR-0065).
///
/// Only direct children qualify: a conventional cover file deeper inside an
/// ancestor directory belongs to a nested collection or a sibling release and
/// must never be selected through a cover root. Symlinks and hidden entries
/// are skipped, matching source discovery, and candidates are ordered by the
/// same name preference as [`find_cover_files`].
#[must_use]
pub fn find_release_root_cover_files(root: &Path) -> Vec<PathBuf> {
    let mut found: Vec<(usize, String, PathBuf)> = Vec::new();
    let Ok(entries) = std::fs::read_dir(root) else {
        return Vec::new();
    };
    let mut entries: Vec<_> = entries.collect::<Result<_, _>>().unwrap_or_default();
    entries.sort_by_key(std::fs::DirEntry::file_name);
    for entry in entries {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if name.starts_with('.') {
            continue;
        }
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        if file_type.is_symlink() || !file_type.is_file() {
            continue;
        }
        let path = entry.path();
        let stem = path.file_stem().map_or_else(String::new, |value| {
            value.to_string_lossy().to_ascii_lowercase()
        });
        let extension = path
            .extension()
            .and_then(|value| value.to_str())
            .map_or_else(String::new, str::to_ascii_lowercase);
        if !IMAGE_EXTENSIONS.contains(&extension.as_str()) {
            continue;
        }
        let Some(rank) = NAME_PREFERENCE
            .iter()
            .position(|want| *want == stem.as_str())
        else {
            continue;
        };
        found.push((rank, name.into_owned(), path));
        if found.len() >= MAX_CANDIDATES {
            break;
        }
    }
    found.sort_by(|left, right| left.0.cmp(&right.0).then(left.1.cmp(&right.1)));
    found.into_iter().map(|(_, _, path)| path).collect()
}

fn collect_candidates(
    root: &Path,
    directory: &Path,
    depth: usize,
    found: &mut Vec<(usize, usize, PathBuf)>,
) {
    if depth > MAX_DEPTH || found.len() >= MAX_CANDIDATES {
        return;
    }
    let Ok(entries) = std::fs::read_dir(directory) else {
        return;
    };
    let mut entries: Vec<_> = entries.collect::<Result<_, _>>().unwrap_or_default();
    entries.sort_by_key(std::fs::DirEntry::file_name);
    for entry in entries {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if name.starts_with('.') {
            continue;
        }
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        if file_type.is_symlink() {
            continue;
        }
        let path = entry.path();
        if file_type.is_dir() {
            let Ok(relative) = path.strip_prefix(root) else {
                continue;
            };
            if !crate::ingest::artwork_recovery::is_approved_artwork_directory(relative) {
                continue;
            }
            collect_candidates(root, &path, depth + 1, found);
            continue;
        }
        if !file_type.is_file() {
            continue;
        }
        let stem = path.file_stem().map_or_else(String::new, |value| {
            value.to_string_lossy().to_ascii_lowercase()
        });
        let extension = path
            .extension()
            .and_then(|value| value.to_str())
            .map_or_else(String::new, str::to_ascii_lowercase);
        if !IMAGE_EXTENSIONS.contains(&extension.as_str()) {
            continue;
        }
        let Some(rank) = NAME_PREFERENCE
            .iter()
            .position(|want| *want == stem.as_str())
        else {
            continue;
        };
        found.push((rank, depth, path));
    }
}

/// Read and size-verify one image file. Returns `None` when the file cannot be
/// read within the byte bound, does not decode, or is below the minimum
/// resolution.
fn verify_image_file(path: &Path) -> Option<(Vec<u8>, &'static str, u32, u32)> {
    let metadata = std::fs::metadata(path).ok()?;
    if !metadata.is_file() || metadata.len() == 0 || metadata.len() > MAX_IMAGE_BYTES {
        return None;
    }
    let bytes = std::fs::read(path).ok()?;
    let media_type = match path
        .extension()
        .and_then(|value| value.to_str())
        .map(str::to_ascii_lowercase)
        .as_deref()
    {
        Some("png") => "image/png",
        _ => "image/jpeg",
    };
    let (width, height) = image_dimensions(&bytes, media_type)?;
    if width < MIN_COVER_PIXELS || height < MIN_COVER_PIXELS {
        return None;
    }
    Some((bytes, media_type, width, height))
}

/// Write candidate bytes to a private scratch file and probe decoded dimensions.
fn image_dimensions(bytes: &[u8], media_type: &str) -> Option<(u32, u32)> {
    let nonce = PublicId::<kind::Artwork>::generate();
    let directory = std::env::temp_dir().join(format!("melodee-cover-probe-{nonce}"));
    let _ = std::fs::create_dir_all(&directory);
    let extension = if media_type == "image/png" {
        "png"
    } else {
        "jpg"
    };
    let path = directory.join(format!("probe.{extension}"));
    let result = (|| -> Option<(u32, u32)> {
        std::fs::write(&path, bytes).ok()?;
        probe_decoded_dimensions(&path)
    })();
    let _ = std::fs::remove_dir_all(&directory);
    result
}

fn probe_decoded_dimensions(path: &Path) -> Option<(u32, u32)> {
    let mut command = Command::new("ffprobe");
    command.args([
        "-v",
        "error",
        "-select_streams",
        "v:0",
        "-show_entries",
        "stream=width,height",
        "-of",
        "csv=s=x:p=0",
    ]);
    command.arg(path);
    let bounded = crate::subprocess::run(
        command,
        crate::subprocess::OutputLimits {
            stdout: 4 * 1024,
            stderr: 8 * 1024,
        },
        std::time::Duration::from_secs(15),
        &|| false,
    )
    .ok()?;
    if !bounded.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&bounded.stdout).trim().to_owned();
    let (width, height) = text.split_once('x')?;
    let width: u32 = width.parse().ok()?;
    let height: u32 = height.parse().ok()?;
    if width == 0 || height == 0 {
        return None;
    }
    Some((width, height))
}

/// Whether one audio file carries an embedded video (attached-picture) stream.
fn has_embedded_picture(path: &Path) -> bool {
    let mut command = Command::new("ffprobe");
    command.args([
        "-v",
        "error",
        "-select_streams",
        "v",
        "-show_entries",
        "stream=codec_type",
        "-of",
        "csv=p=0",
    ]);
    command.arg(path);
    let Ok(bounded) = crate::subprocess::run(
        command,
        crate::subprocess::OutputLimits {
            stdout: 4 * 1024,
            stderr: 8 * 1024,
        },
        std::time::Duration::from_secs(15),
        &|| false,
    ) else {
        return false;
    };
    // A video stream listed on an audio container is attached art in practice.
    bounded.status.success() && String::from_utf8_lossy(&bounded.stdout).contains("video")
}

/// Extract the first embedded picture as decodable JPEG bytes, size-verified.
fn extract_embedded(path: &Path) -> Option<DetectedCover> {
    let nonce = PublicId::<kind::Artwork>::generate();
    let directory = std::env::temp_dir().join(format!("melodee-cover-embedded-{nonce}"));
    let _ = std::fs::create_dir_all(&directory);
    let output = directory.join("cover.jpg");
    let result = (|| -> Option<DetectedCover> {
        let mut command = Command::new("ffmpeg");
        command.args(["-v", "error", "-y", "-i"]);
        command.arg(path);
        command
            .args(["-map", "0:v:0", "-frames:v", "1", "-q:v", "3"])
            .arg(&output);
        let bounded = crate::subprocess::run(
            command,
            crate::subprocess::OutputLimits {
                stdout: 4 * 1024,
                stderr: 8 * 1024,
            },
            std::time::Duration::from_secs(30),
            &|| false,
        )
        .ok()?;
        if !bounded.status.success() {
            return None;
        }
        let metadata = std::fs::metadata(&output).ok()?;
        if metadata.len() == 0 || metadata.len() > MAX_IMAGE_BYTES {
            return None;
        }
        let bytes = std::fs::read(&output).ok()?;
        let (width, height) = probe_decoded_dimensions(&output)?;
        if width < MIN_COVER_PIXELS || height < MIN_COVER_PIXELS {
            return None;
        }
        Some(DetectedCover {
            origin: CoverOrigin::Embedded {
                audio_relative_path: String::new(),
            },
            bytes,
            media_type: "image/jpeg",
            width,
            height,
        })
    })();
    let _ = std::fs::remove_dir_all(&directory);
    result
}

/// Detect the best verified cover for one Release tree.
///
/// `audio_files` are the Release's audio paths. File candidates win over
/// embedded ones; among embedded candidates, the first file whose picture
/// passes verification wins. Probes are bounded by [`MAX_EMBEDDED_PROBES`].
///
/// `cover_roots` are the release-root cover directories of a nested watcher
/// candidate (ADR-0065), nearest first. After the Release's own tree, the
/// conventional cover files among each root's direct children are verified in
/// order; a root contributes nothing beyond its direct children, so a sibling
/// release's nested artwork is unreachable.
#[must_use]
pub fn detect(
    root: &Path,
    cover_roots: &[PathBuf],
    audio_files: &[PathBuf],
) -> Option<DetectedCover> {
    for candidate in find_cover_files(root) {
        if let Some((bytes, media_type, width, height)) = verify_image_file(&candidate) {
            let relative = candidate
                .strip_prefix(root)
                .unwrap_or(candidate.as_path())
                .to_string_lossy()
                .into_owned();
            return Some(DetectedCover {
                origin: CoverOrigin::File {
                    relative_path: relative,
                },
                bytes,
                media_type,
                width,
                height,
            });
        }
    }
    for cover_root in cover_roots {
        for candidate in find_release_root_cover_files(cover_root) {
            if let Some((bytes, media_type, width, height)) = verify_image_file(&candidate) {
                let relative = candidate
                    .strip_prefix(cover_root)
                    .unwrap_or(candidate.as_path())
                    .to_string_lossy()
                    .into_owned();
                return Some(DetectedCover {
                    origin: CoverOrigin::File {
                        relative_path: relative,
                    },
                    bytes,
                    media_type,
                    width,
                    height,
                });
            }
        }
    }
    detect_embedded(root, audio_files)
}

/// Extract the first safely readable embedded front image from the bounded
/// audio-file set. Returns `None` when no file carries a decodable attached
/// picture meeting the cover floor.
#[must_use]
pub fn detect_embedded(root: &Path, audio_files: &[PathBuf]) -> Option<DetectedCover> {
    for audio in audio_files.iter().take(MAX_EMBEDDED_PROBES) {
        if !has_embedded_picture(audio) {
            continue;
        }
        let Some(mut cover) = extract_embedded(audio) else {
            continue;
        };
        let relative = audio
            .strip_prefix(root)
            .unwrap_or(audio.as_path())
            .to_string_lossy()
            .into_owned();
        cover.origin = CoverOrigin::Embedded {
            audio_relative_path: relative,
        };
        return Some(cover);
    }
    None
}

/// Re-open one candidate cover file with its recorded identity and verify it.
///
/// A cover file replaced between discovery and attachment is refused exactly
/// like a replaced audio source.
///
/// # Errors
/// Returns a stable reason when the file was replaced or moved, is unreadable,
/// or fails the resolution floor.
pub fn verify_identity_and_read(
    root: &Path,
    relative: &Path,
    identity: Option<FileIdentity>,
) -> Result<DetectedCover, &'static str> {
    let target = root.join(relative);
    let opened =
        crate::ingest::source::VerifiedSource::open(root, &target, identity).map_err(|error| {
            match error.kind() {
                std::io::ErrorKind::NotFound => "ingest.cover_missing",
                _ => "ingest.cover_changed",
            }
        })?;
    let (bytes, media_type, width, height) =
        verify_image_file(opened.path()).ok_or("ingest.cover_below_minimum")?;
    Ok(DetectedCover {
        origin: CoverOrigin::File {
            relative_path: relative.to_string_lossy().into_owned(),
        },
        bytes,
        media_type,
        width,
        height,
    })
}

/// Maximum number of additional gallery images attached per release run.
const MAX_GALLERY_FILES: usize = 32;

/// Classify one conventional legacy image filename by artwork owner (ADR-0054).
///
/// `artist.jpg` itself is the artist's primary artwork and is handled by
/// [`attach_artist_artwork`]; other conventional artist photographs map to the
/// artist and conventional extra fronts map to the release. Numbered band
/// photographs (`band.jpg`, `band01.jpg`, `Band 02.jpg`, ADR-0066) are artist
/// photographs too.
#[must_use]
pub fn legacy_gallery_owner(name: &str) -> Option<OwnerKind> {
    let lower = name.to_ascii_lowercase();
    if lower == "artist.jpg" {
        return None;
    }
    let stem = Path::new(&lower)
        .file_stem()
        .and_then(|value| value.to_str())
        .unwrap_or(&lower);
    let has_token = |markers: &[&str]| {
        stem.split(|character: char| !character.is_ascii_alphanumeric())
            .any(|token| markers.contains(&token))
    };
    if has_token(&["artist"]) || lower.ends_with("band.jpg") || is_band_photo_name(&lower) {
        return Some(OwnerKind::Artist);
    }
    if has_token(&["front", "secondaryfront", "frontcover", "coverfront"]) {
        return Some(OwnerKind::Release);
    }
    None
}

/// Conventional artist primary filenames, in preference order within one root
/// (ADR-0066).
const ARTIST_PRIMARY_NAMES: [&str; 2] = ["artist.jpg", "Artist.jpg"];

/// Whether a filename matches the numbered band photograph stem convention
/// (ADR-0066): the stem `band` optionally followed only by digits and the
/// separators space, hyphen or underscore, with an extension present.
///
/// `bandicoot.jpg` and `band live.jpg` are **not** band photographs; callers
/// additionally restrict the extension to the supported image formats.
#[must_use]
fn is_band_photo_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    let Some((stem, _extension)) = lower.rsplit_once('.') else {
        return false;
    };
    let Some(rest) = stem.strip_prefix("band") else {
        return false;
    };
    if rest.is_empty() {
        return true;
    }
    rest.chars()
        .all(|ch| ch.is_ascii_digit() || matches!(ch, ' ' | '-' | '_'))
        && rest.chars().any(|ch| ch.is_ascii_digit())
}

/// Conventional artist-image candidates for one ingest, in preference order
/// (ADR-0066): within each root, `artist.jpg`/`Artist.jpg` first and then band
/// photographs sorted by name; the candidate's own tree is searched before
/// each cover root, nearest root first. Only direct children of each root
/// qualify, so a sibling release's photographs stay unreachable.
#[must_use]
fn artist_image_candidates(root: &Path, cover_roots: &[PathBuf]) -> Vec<PathBuf> {
    let mut candidates = Vec::new();
    for base in std::iter::once(root).chain(cover_roots.iter().map(PathBuf::as_path)) {
        let Ok(entries) = std::fs::read_dir(base) else {
            continue;
        };
        let mut found: Vec<PathBuf> = entries
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| path.is_file())
            .filter(|path| {
                path.extension().is_some_and(|ext| {
                    matches!(
                        ext.to_string_lossy().to_lowercase().as_str(),
                        "jpg" | "jpeg" | "png" | "webp"
                    )
                })
            })
            .filter(|path| {
                let name = path
                    .file_name()
                    .map_or(String::new(), |name| name.to_string_lossy().into_owned());
                ARTIST_PRIMARY_NAMES.contains(&name.as_str()) || is_band_photo_name(&name)
            })
            .collect();
        found.sort_by(|left, right| {
            let rank = |path: &Path| {
                let name = path
                    .file_name()
                    .map_or(String::new(), |name| name.to_string_lossy().into_owned());
                ARTIST_PRIMARY_NAMES
                    .iter()
                    .position(|preferred| *preferred == name)
                    .unwrap_or(usize::MAX)
            };
            rank(left).cmp(&rank(right)).then_with(|| left.cmp(right))
        });
        candidates.extend(found);
    }
    candidates
}

/// Attach a legacy multi-image gallery as `additional` artwork (ADR-0054,
/// ADR-0066).
///
/// Every conventional additional artist photograph (including numbered band
/// photographs) and extra release image in the release tree and the cover
/// roots' direct children is imported as `additional` artwork for the resolved
/// release's main artist and release. Deduplicated by content digest, bounded
/// by [`MAX_GALLERY_FILES`], and best-effort: failures skip the file and never
/// change the ingest outcome.
pub async fn attach_legacy_artwork_gallery(
    pool: &PgPool,
    volume: &Volume,
    volume_id: i64,
    release_public_id: Uuid,
    root: &Path,
    cover_roots: &[PathBuf],
    now: Timestamp,
) -> usize {
    let Ok(artist) = sqlx::query_scalar(
        "SELECT a.public_id FROM release r JOIN artist a ON a.id = r.main_artist_id \
         WHERE r.public_id = $1 AND r.retired_at IS NULL AND a.retired_at IS NULL \
           AND a.kind <> 'system'",
    )
    .bind(release_public_id)
    .fetch_optional(pool)
    .await
    else {
        return 0;
    };
    let Some(artist) = artist else {
        return 0;
    };
    let mut candidates: Vec<std::path::PathBuf> = std::iter::once(root)
        .chain(cover_roots.iter().map(PathBuf::as_path))
        .filter_map(|base| std::fs::read_dir(base).ok())
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.is_file())
        .filter(|path| {
            let name = path
                .file_name()
                .map_or(String::new(), |name| name.to_string_lossy().into_owned());
            let known_extension = path.extension().is_some_and(|ext| {
                matches!(
                    ext.to_string_lossy().to_lowercase().as_str(),
                    "jpg" | "jpeg" | "png" | "webp"
                )
            });
            known_extension && legacy_gallery_owner(&name).is_some()
        })
        .collect();
    candidates.sort();
    candidates.truncate(MAX_GALLERY_FILES);
    let mut attached = 0usize;
    for path in candidates {
        let Some(name) = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
        else {
            continue;
        };
        let Some(owner_kind) = legacy_gallery_owner(&name) else {
            continue;
        };
        let owner_public_id = if owner_kind == OwnerKind::Artist {
            artist
        } else {
            release_public_id
        };
        let Some((bytes, media_type, _width, _height)) =
            tokio::task::spawn_blocking(move || verify_image_file(&path))
                .await
                .ok()
                .flatten()
        else {
            continue;
        };
        let media_type = media_type.to_string();
        let Ok(Ok(prepared)) =
            tokio::task::spawn_blocking(move || artwork::prepare(&bytes, &media_type)).await
        else {
            continue;
        };
        if artwork::import(
            pool,
            volume,
            volume_id,
            owner_kind,
            owner_public_id,
            &prepared,
            "auto_ingest",
            artwork::ArtworkRole::Additional,
            now,
        )
        .await
        .is_ok()
        {
            attached += 1;
        }
    }
    attached
}

/// Attach an automatic artist artwork to a resolved Release's main Artist when
/// that Artist has no current artwork and the Release tree or the cover roots'
/// direct children carry a conventional `artist.jpg` or a numbered band
/// photograph (ADR-0066). The first verifiable candidate in preference order
/// wins. Best-effort by design: failures are reported inside [`CoverOutcome`]
/// and never hold up audio ingestion.
///
/// # Errors
/// Never fails; every failure path yields a [`CoverOutcome`] variant.
pub async fn attach_artist_artwork(
    pool: &PgPool,
    volume: &Volume,
    volume_id: i64,
    release_public_id: Uuid,
    root: &Path,
    cover_roots: &[PathBuf],
    now: Timestamp,
) -> CoverOutcome {
    let Ok(artist) = sqlx::query_scalar(
        "SELECT a.public_id FROM release r JOIN artist a ON a.id = r.main_artist_id \
         WHERE r.public_id = $1 AND r.retired_at IS NULL AND a.retired_at IS NULL \
           AND a.kind <> 'system'",
    )
    .bind(release_public_id)
    .fetch_optional(pool)
    .await
    else {
        return CoverOutcome::Failed {
            reason: "artwork.read",
        };
    };
    let Some(artist) = artist else {
        return CoverOutcome::None;
    };
    match artwork::current(pool, OwnerKind::Artist, artist).await {
        Ok(Some(_)) => return CoverOutcome::AlreadyPresent,
        Ok(None) => {}
        Err(_) => {
            return CoverOutcome::Failed {
                reason: "artwork.read",
            };
        }
    }
    let mut chosen: Option<(PathBuf, Vec<u8>, &'static str)> = None;
    let mut saw_candidate = false;
    for candidate in artist_image_candidates(root, cover_roots) {
        saw_candidate = true;
        if let Some((bytes, media_type, _width, _height)) = verify_image_file(&candidate) {
            chosen = Some((candidate, bytes, media_type));
            break;
        }
    }
    let Some((candidate, bytes, media_type)) = chosen else {
        return if saw_candidate {
            CoverOutcome::Failed {
                reason: "cover.invalid",
            }
        } else {
            CoverOutcome::None
        };
    };
    let media_type = media_type.to_string();
    let prepared =
        match tokio::task::spawn_blocking(move || artwork::prepare(&bytes, &media_type)).await {
            Ok(Ok(prepared)) => prepared,
            Ok(Err(_)) => {
                return CoverOutcome::Failed {
                    reason: "cover.invalid",
                };
            }
            Err(_) => {
                return CoverOutcome::Failed {
                    reason: "cover.prepare",
                };
            }
        };
    let relative = std::iter::once(root)
        .chain(cover_roots.iter().map(PathBuf::as_path))
        .find_map(|base| candidate.strip_prefix(base).ok())
        .unwrap_or(candidate.as_path())
        .to_string_lossy()
        .into_owned();
    match artwork::import_classified(
        pool,
        volume,
        volume_id,
        OwnerKind::Artist,
        artist,
        &prepared,
        "auto_ingest",
        crate::artwork::ArtworkRole::Primary,
        crate::artwork::ArtworkPurpose::ArtistPortrait,
        crate::artwork::PublicationExpectation::Missing,
        None,
        None,
        now,
    )
    .await
    {
        Ok(crate::artwork::PublicationOutcome::Published(record)) => CoverOutcome::Attached {
            artwork_id: record.public_id.as_uuid().to_string(),
            revision: record.revision,
            origin: format!("file:{relative}"),
        },
        Ok(
            crate::artwork::PublicationOutcome::AlreadySatisfied
            | crate::artwork::PublicationOutcome::Stale { .. },
        ) => CoverOutcome::AlreadyPresent,
        Err(artwork::ArtworkError::NotFound) => CoverOutcome::Failed {
            reason: "artwork.owner_missing",
        },
        Err(_) => CoverOutcome::Failed {
            reason: "artwork.import",
        },
    }
}

/// Attach an automatic cover to one Release if it has none and one is found.
///
/// Best-effort by design: every failure path yields [`CoverOutcome::Failed`]
/// (or [`CoverOutcome::None`]) and the ingestion of audio proceeds. An
/// owner-set (uploaded or provider) current artwork is never replaced.
///
/// # Errors
/// Never fails; storage/database/processing failures are reported inside
/// [`CoverOutcome`] so the caller can audit them.
#[allow(clippy::too_many_arguments)] // explicit cover attachment inputs
pub async fn attach_release_cover(
    pool: &PgPool,
    volume: &Volume,
    volume_id: i64,
    release_public_id: Uuid,
    root: &Path,
    cover_roots: &[PathBuf],
    audio_files: &[PathBuf],
    now: Timestamp,
) -> CoverOutcome {
    match artwork::current(pool, OwnerKind::Release, release_public_id).await {
        Ok(Some(_)) => return CoverOutcome::AlreadyPresent,
        Ok(None) => {}
        Err(_) => {
            return CoverOutcome::Failed {
                reason: "artwork.read",
            };
        }
    }
    let root = root.to_path_buf();
    let cover_roots = cover_roots.to_vec();
    let audio = audio_files.to_vec();
    let detected =
        match tokio::task::spawn_blocking(move || detect(&root, &cover_roots, &audio)).await {
            Ok(Some(cover)) => cover,
            Ok(None) => return CoverOutcome::None,
            Err(_) => {
                return CoverOutcome::Failed {
                    reason: "cover.scan",
                };
            }
        };
    let prepared = match tokio::task::spawn_blocking(move || {
        artwork::prepare(&detected.bytes, detected.media_type).map(|prepared| (prepared, detected))
    })
    .await
    {
        Ok(Ok(pair)) => pair,
        Ok(Err(_)) => {
            return CoverOutcome::Failed {
                reason: "cover.invalid",
            };
        }
        Err(_) => {
            return CoverOutcome::Failed {
                reason: "cover.prepare",
            };
        }
    };
    let (prepared, detected) = prepared;
    let origin = match &detected.origin {
        CoverOrigin::File { relative_path } => format!("file:{relative_path}"),
        CoverOrigin::Embedded {
            audio_relative_path,
        } => format!("embedded:{audio_relative_path}"),
    };
    match artwork::import_classified(
        pool,
        volume,
        volume_id,
        OwnerKind::Release,
        release_public_id,
        &prepared,
        "auto_ingest",
        crate::artwork::ArtworkRole::Primary,
        crate::artwork::ArtworkPurpose::Front,
        crate::artwork::PublicationExpectation::Missing,
        None,
        None,
        now,
    )
    .await
    {
        Ok(crate::artwork::PublicationOutcome::Published(record)) => CoverOutcome::Attached {
            artwork_id: record.public_id.as_uuid().to_string(),
            revision: record.revision,
            origin,
        },
        Ok(
            crate::artwork::PublicationOutcome::AlreadySatisfied
            | crate::artwork::PublicationOutcome::Stale { .. },
        ) => CoverOutcome::AlreadyPresent,
        Err(artwork::ArtworkError::NotFound) => CoverOutcome::Failed {
            reason: "artwork.owner_missing",
        },
        Err(_) => CoverOutcome::Failed {
            reason: "artwork.import",
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legacy_gallery_owner_classification() {
        assert_eq!(legacy_gallery_owner("artist.jpg"), None);
        assert_eq!(legacy_gallery_owner("cover.jpg"), None);
        assert_eq!(
            legacy_gallery_owner("i-01-Artist.jpg"),
            Some(OwnerKind::Artist)
        );
        assert_eq!(legacy_gallery_owner("N-Band.jpg"), Some(OwnerKind::Artist));
        assert_eq!(
            legacy_gallery_owner("i-02-SecondaryFront.jpg"),
            Some(OwnerKind::Release)
        );
        assert_eq!(
            legacy_gallery_owner("i-03-Front.jpg"),
            Some(OwnerKind::Release)
        );
        assert_eq!(legacy_gallery_owner("notes.txt"), None);
        // Numbered band photographs are artist photographs too (ADR-0066).
        assert_eq!(legacy_gallery_owner("Band 01.jpg"), Some(OwnerKind::Artist));
        assert_eq!(legacy_gallery_owner("band02.jpeg"), Some(OwnerKind::Artist));
        assert_eq!(legacy_gallery_owner("bandicoot.jpg"), None);
        assert_eq!(legacy_gallery_owner("band live.jpg"), None);
        assert_eq!(legacy_gallery_owner("confront.jpg"), None);
        assert_eq!(legacy_gallery_owner("frontier.jpg"), None);
    }

    #[test]
    fn numbered_band_photo_stems_are_recognized() {
        assert!(is_band_photo_name("band.jpg"));
        assert!(is_band_photo_name("Band 01.jpg"));
        assert!(is_band_photo_name("band02.jpeg"));
        assert!(is_band_photo_name("band-03.png"));
        assert!(is_band_photo_name("BAND_04.webp"));
        assert!(!is_band_photo_name("bandicoot.jpg"));
        assert!(!is_band_photo_name("band live.jpg"));
        assert!(!is_band_photo_name("band 01 front.jpg"));
        assert!(!is_band_photo_name("myband.jpg"));
        assert!(!is_band_photo_name("band"));
        assert!(!is_band_photo_name("cover.jpg"));
    }

    #[test]
    fn artist_image_candidates_prefer_artist_jpg_then_band_photos_then_cover_roots() {
        let root = scratch_tree("artist-candidates");
        let cover_root = scratch_tree("artist-candidates-cover");
        std::fs::create_dir_all(cover_root.join("Nested")).unwrap();
        // The listing and pattern layer needs only file presence.
        for name in ["Band 02.jpg", "artist.jpg", "Band 01.jpg", "notes.txt"] {
            std::fs::write(root.join(name), b"x").unwrap();
        }
        std::fs::write(cover_root.join("Band 09.jpg"), b"x").unwrap();
        // A photograph nested inside a cover root's subdirectory is a sibling
        // or nested-collection image and stays unreachable (ADR-0066-C03).
        std::fs::write(cover_root.join("Nested/Band 99.jpg"), b"x").unwrap();
        let candidates = artist_image_candidates(&root, std::slice::from_ref(&cover_root));
        let names: Vec<String> = candidates
            .iter()
            .map(|path| {
                path.file_name()
                    .map_or(String::new(), |name| name.to_string_lossy().into_owned())
            })
            .collect();
        assert_eq!(
            names,
            vec!["artist.jpg", "Band 01.jpg", "Band 02.jpg", "Band 09.jpg"]
        );
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&cover_root);
    }

    fn scratch_tree(label: &str) -> PathBuf {
        let base = std::env::temp_dir().join(format!(
            "melodee-cover-test-{label}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |elapsed| elapsed.as_nanos())
        ));
        std::fs::create_dir_all(&base).expect("scratch tree");
        base
    }

    /// Generate one real image of the requested size with ffmpeg.
    fn synthetic_image(path: &Path, width: u32, height: u32, png: bool) {
        let mut command = std::process::Command::new("ffmpeg");
        command.args(["-v", "error", "-y", "-f", "lavfi", "-i"]);
        let color = if png { "red" } else { "blue" };
        command.arg(format!("color=c={color}:s={width}x{height}:d=1"));
        command.args(["-frames:v", "1"]);
        if !png {
            command.args(["-q:v", "3"]);
        }
        command.arg(path);
        let status = command
            .status()
            .expect("ffmpeg available in test environment");
        assert!(status.success(), "synthetic image generation failed");
    }

    #[test]
    fn nested_other_release_cover_is_not_discovered() {
        let root = scratch_tree("other-release");
        std::fs::create_dir_all(root.join("Other Release")).unwrap();
        std::fs::write(root.join("Cover.jpg"), b"x").unwrap();
        std::fs::write(root.join("Other Release/cover.jpg"), b"x").unwrap();
        let found = find_cover_files(&root);
        assert_eq!(
            found,
            vec![root.join("Cover.jpg")],
            "a sibling Release folder must not contribute this owner's cover"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn cover_files_are_ranked_by_name_preference_then_depth() {
        let root = scratch_tree("rank");
        std::fs::create_dir_all(root.join("disc1")).unwrap();
        for name in [
            "folder.jpg",
            "art.jpg",
            "album.png",
            "albumart.jpg",
            "front.jpeg",
            "cover.jpg",
        ] {
            let png = std::path::Path::new(name)
                .extension()
                .is_some_and(|extension| extension.eq_ignore_ascii_case("png"));
            synthetic_image(&root.join(name), 400, 400, png);
        }
        // A deep copy must never outrank the shallow preferred name.
        synthetic_image(&root.join("disc1/cover.jpg"), 500, 500, false);
        // Not a conventional cover name: ignored entirely.
        synthetic_image(&root.join("back.jpg"), 900, 900, false);
        let found = find_cover_files(&root);
        let names: Vec<String> = found
            .iter()
            .map(|path| {
                let relative = path.strip_prefix(&root).unwrap();
                relative.to_string_lossy().into_owned()
            })
            .collect();
        assert_eq!(names.first().map(String::as_str), Some("cover.jpg"));
        assert!(names.contains(&"front.jpeg".to_owned()));
        assert!(names.contains(&"disc1/cover.jpg".to_owned()));
        assert!(!names.iter().any(|name| name.contains("back.jpg")));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn cover_roots_contribute_direct_children_after_the_release_tree() {
        // A nested candidate's own tree holds no cover; the release root
        // (a cover root) does (ADR-0065).
        let root = scratch_tree("cover-root");
        let release_root = scratch_tree("cover-root-release");
        synthetic_image(&release_root.join("cover.jpg"), 500, 500, false);
        let detected =
            detect(&root, std::slice::from_ref(&release_root), &[]).expect("cover root cover");
        assert_eq!(
            detected.origin,
            CoverOrigin::File {
                relative_path: "cover.jpg".to_owned()
            }
        );
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&release_root);
    }

    #[test]
    fn cover_roots_only_reach_direct_children() {
        // A conventional cover nested inside a cover root's subdirectory
        // belongs to a nested collection or sibling release and must never be
        // selected through the cover root.
        let root = scratch_tree("cover-root-nested");
        let release_root = scratch_tree("cover-root-nested-release");
        std::fs::create_dir_all(release_root.join("SingleA")).unwrap();
        synthetic_image(&release_root.join("SingleA/cover.jpg"), 500, 500, false);
        assert_eq!(
            find_release_root_cover_files(&release_root),
            Vec::<PathBuf>::new()
        );
        assert!(detect(&root, std::slice::from_ref(&release_root), &[]).is_none());
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&release_root);
    }

    #[test]
    fn the_release_tree_cover_outranks_a_cover_root_cover() {
        let root = scratch_tree("cover-precedence");
        let release_root = scratch_tree("cover-precedence-release");
        synthetic_image(&root.join("front.jpg"), 400, 400, false);
        synthetic_image(&release_root.join("cover.jpg"), 600, 600, false);
        let detected = detect(&root, std::slice::from_ref(&release_root), &[]).expect("cover");
        assert_eq!(
            detected.origin,
            CoverOrigin::File {
                relative_path: "front.jpg".to_owned()
            },
            "the candidate's own tree wins over the release root"
        );
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&release_root);
    }

    #[cfg(unix)]
    #[test]
    fn symlinked_cover_files_are_ignored() {
        let root = scratch_tree("symlink");
        let outside = scratch_tree("symlink-outside");
        synthetic_image(&outside.join("cover.jpg"), 600, 600, false);
        std::os::unix::fs::symlink(outside.join("cover.jpg"), root.join("cover.jpg")).unwrap();
        let empty: [PathBuf; 0] = [];
        assert_eq!(find_cover_files(&root), empty);
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&outside);
    }

    #[test]
    fn detection_applies_the_resolution_floor_to_files() {
        let root = scratch_tree("floor");
        synthetic_image(&root.join("cover.jpg"), 120, 120, false);
        let too_small = verify_image_file(&root.join("cover.jpg"));
        assert!(too_small.is_none(), "a 120px cover must not verify");
        let big = root.join("front.jpg");
        synthetic_image(&big, 300, 300, false);
        let verified = verify_image_file(&big).expect("300px cover verifies");
        assert_eq!(verified.2, 300);
        assert_eq!(verified.3, 300);
        let detected = detect(&root, &[], &[]).expect("the 300px cover is detected");
        assert_eq!(
            detected.origin,
            CoverOrigin::File {
                relative_path: "front.jpg".to_owned()
            }
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn embedded_probe_rejects_files_without_attached_art() {
        let root = scratch_tree("embedded");
        let audio = root.join("01 - track.mp3");
        let status = std::process::Command::new("ffmpeg")
            .args([
                "-v",
                "error",
                "-y",
                "-f",
                "lavfi",
                "-i",
                "sine=frequency=440:duration=1",
            ])
            .arg(&audio)
            .status()
            .expect("ffmpeg available");
        assert!(status.success());
        assert!(!has_embedded_picture(&audio));
        let detected = detect(&root, &[], std::slice::from_ref(&audio));
        assert!(detected.is_none(), "an audio-only file yields no cover");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn embedded_cover_is_extracted_and_size_verified() {
        let root = scratch_tree("embedded-cover");
        let cover = root.join("tmp-cover-src.jpg");
        synthetic_image(&cover, 640, 640, false);
        let audio = root.join("01 - track.mp3");
        let status = std::process::Command::new("ffmpeg")
            .args(["-v", "error", "-y"])
            .args(["-f", "lavfi", "-i", "sine=frequency=440:duration=1"])
            .args(["-i"])
            .arg(&cover)
            .args([
                "-map",
                "0:a",
                "-map",
                "1:v:0",
                "-disposition:v:0",
                "attached_pic",
            ])
            .args(["-c:a", "libmp3lame", "-c:v", "copy"])
            .arg(&audio)
            .status()
            .expect("ffmpeg available");
        assert!(status.success(), "tagged mp3 build failed");
        assert!(has_embedded_picture(&audio));
        // A non-conventional name keeps the file lane empty, so the embedded
        // lane must win.
        std::fs::remove_file(&cover).unwrap();
        let detected = detect(&root, &[], &[audio]).expect("embedded cover detected");
        assert!(matches!(detected.origin, CoverOrigin::Embedded { .. }));
        assert!(detected.width >= MIN_COVER_PIXELS);
        assert!(detected.height >= MIN_COVER_PIXELS);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn tiny_embedded_covers_are_rejected() {
        let root = scratch_tree("embedded-tiny");
        let cover = root.join("tmp-cover-src.jpg");
        synthetic_image(&cover, 120, 120, false);
        let audio = root.join("01 - track.mp3");
        let status = std::process::Command::new("ffmpeg")
            .args(["-v", "error", "-y"])
            .args(["-f", "lavfi", "-i", "sine=frequency=440:duration=1"])
            .args(["-i"])
            .arg(&cover)
            .args([
                "-map",
                "0:a",
                "-map",
                "1:v:0",
                "-disposition:v:0",
                "attached_pic",
            ])
            .args(["-c:a", "libmp3lame", "-c:v", "copy"])
            .arg(&audio)
            .status()
            .expect("ffmpeg available");
        assert!(status.success());
        std::fs::remove_file(&cover).unwrap();
        let detected = detect(&root, &[], &[audio]);
        assert!(
            detected.is_none(),
            "a 120px embedded image must never become a canonical cover"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn replaced_cover_files_are_refused_by_identity() {
        let root = scratch_tree("replaced");
        let cover = root.join("cover.jpg");
        synthetic_image(&cover, 600, 600, false);
        let metadata = std::fs::metadata(&cover).unwrap();
        let identity = FileIdentity::of_metadata(&metadata);
        let verified =
            verify_identity_and_read(&root, Path::new("cover.jpg"), Some(identity)).unwrap();
        assert_eq!(verified.width, 600);
        assert_eq!(
            verified.origin,
            CoverOrigin::File {
                relative_path: "cover.jpg".to_owned()
            }
        );
        // Replace the file entirely: the recorded identity must refuse it.
        let replacement = root.join("staging.jpg");
        synthetic_image(&replacement, 800, 800, false);
        std::fs::rename(&replacement, &cover).unwrap();
        let refused = verify_identity_and_read(&root, Path::new("cover.jpg"), Some(identity));
        assert!(matches!(refused, Err("ingest.cover_changed")));
        let _ = std::fs::remove_dir_all(&root);
    }
}
