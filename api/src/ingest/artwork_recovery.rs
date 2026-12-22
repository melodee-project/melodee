//! ART-09: recover valid local artwork independently of audio acceptance.
//!
//! This pass runs after the inbound source has been safely described and before
//! the audio pipeline can return an early rejection, quarantine source, or
//! commit an effect. When source description itself rejects a recoverable
//! malformed/incomplete source, a bounded directory/tag fallback runs before the
//! rejection is reported; the audio outcome remains unchanged. It only attaches to active owners that already exist in the
//! catalog, resolved read-only from trusted source evidence; it never creates a
//! Release or Artist, never changes audio state and never grants source cleanup.
//!
//! All candidates are verified through the shared artwork decode/derivative
//! pipeline and published with conditional expectations, so retries are
//! idempotent and a manual upload always wins.

use std::fmt::Write as _;
use std::io::Read;
use std::path::{Path, PathBuf};

use melodee_domain::jobs::{JobId, JobKind, ResourceClass};
use melodee_domain::release::ReleaseClassification;
use melodee_domain::reporting::Timestamp;
use melodee_domain::text::search_key;
use sqlx::PgPool;
use sqlx::types::Uuid;

use crate::artwork::{
    self, ArtworkPurpose, ArtworkRole, OwnerKind, PublicationExpectation, PublicationOutcome,
};
use crate::artwork_classification::{self, LocalImageClassification};
use crate::ingest::metadata::directory::{DirectoryNameParser, is_various_marker};
use crate::ingest::source::{
    FileIdentity, MAX_SOURCE_DEPTH, MAX_SOURCE_FILES, VerifiedSource, audio_extensions,
};
use crate::storage::Volume;
use crate::store::StoreError;
use crate::store::artwork_search::{self, NewTarget, SearchIntent};

/// Bounded work for primary candidates and other images independently, so
/// dozens of scans or technical files cannot crowd out a conventional front.
const MAX_PRIMARY_IMAGES: usize = 64;
const MAX_OTHER_IMAGES: usize = 64;
const MAX_SCANNED_IMAGES: usize = 2_000;
/// Maximum directory depth.
const MAX_DEPTH: usize = 4;
/// Maximum candidate bytes read into memory.
const MAX_IMAGE_BYTES: u64 = 20 * 1024 * 1024;

/// Summary of the independent artwork recovery pass.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RecoveryReport {
    /// Artist primary filled.
    pub artist_primary: usize,
    /// Release primary filled.
    pub release_primary: usize,
    /// Additional images preserved.
    pub additional: usize,
    /// Valid images skipped because the owner already had an equivalent.
    pub duplicates: usize,
    /// Candidates rejected by decode/dimension validation.
    pub invalid: usize,
    /// Candidates that changed or vanished between discovery and read; the
    /// normal stabilization/provider path retries them.
    pub transient: usize,
    /// Images excluded as technical/provenance or unsupported file types.
    pub excluded: usize,
    /// Owner resolution was ambiguous or absent.
    pub unresolved: bool,
}

impl RecoveryReport {
    /// Stable compact audit detail.
    #[must_use]
    pub fn audit_detail(&self) -> String {
        format!(
            "artist_primary={} release_primary={} additional={} duplicate={} invalid={} transient={} excluded={} unresolved={}",
            self.artist_primary,
            self.release_primary,
            self.additional,
            self.duplicates,
            self.invalid,
            self.transient,
            self.excluded,
            self.unresolved
        )
    }
}

/// A read-only resolved owner.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ResolvedOwner {
    public_id: Uuid,
    system: bool,
}

async fn accepted_artist_id(pool: &PgPool, public_id: Uuid) -> Result<Option<String>, sqlx::Error> {
    let row: Option<(String,)> = sqlx::query_as(
        "SELECT e.value FROM artist_external_identifier e \
         JOIN artist a ON a.id = e.artist_id \
         WHERE a.public_id = $1 AND e.namespace = 'musicbrainz' AND e.status = 'accepted' \
         ORDER BY e.id LIMIT 1",
    )
    .bind(public_id)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(|(value,)| value))
}

async fn accepted_release_id(
    pool: &PgPool,
    public_id: Uuid,
) -> Result<Option<String>, sqlx::Error> {
    let row: Option<(String,)> = sqlx::query_as(
        "SELECT e.value FROM release_external_identifier e \
         JOIN release r ON r.id = e.release_id \
         WHERE r.public_id = $1 AND e.namespace = 'musicbrainz' AND e.status = 'accepted' \
         ORDER BY e.id LIMIT 1",
    )
    .bind(public_id)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(|(value,)| value))
}

fn conflicts_with_accepted(source: Option<&str>, accepted: Option<&str>) -> bool {
    source.is_some_and(|source| accepted.is_some_and(|accepted| accepted != source))
}

async fn identity_rejected(
    pool: &PgPool,
    namespace: &str,
    value: &str,
    subject_kind: &str,
    owner_public: Uuid,
) -> Result<bool, sqlx::Error> {
    let decision: Option<String> = sqlx::query_scalar(
        "SELECT decision FROM match_decision \
         WHERE scope_namespace = $1 AND scope_value = $2 AND subject_kind = $3 \
           AND subject_public_id = $4",
    )
    .bind(namespace)
    .bind(value)
    .bind(subject_kind)
    .bind(owner_public)
    .fetch_optional(pool)
    .await?;
    Ok(decision.as_deref() == Some("reject"))
}

async fn resolve_artist(
    pool: &PgPool,
    name: Option<&str>,
    allow_system: bool,
    musicbrainz_id: Option<&str>,
) -> Result<Option<ResolvedOwner>, sqlx::Error> {
    let mut musicbrainz_id = musicbrainz_id;
    if let Some(mbid) = musicbrainz_id {
        let rows: Vec<(Uuid, String)> = sqlx::query_as(
            "SELECT a.public_id, a.kind FROM artist_external_identifier e \
             JOIN artist a ON a.id = e.artist_id \
             WHERE e.namespace = 'musicbrainz' AND e.value = $1 AND e.status = 'accepted' \
               AND a.retired_at IS NULL AND ($2 OR a.kind <> 'system') ORDER BY a.id LIMIT 2",
        )
        .bind(mbid)
        .bind(allow_system)
        .fetch_all(pool)
        .await?;
        if rows.len() == 1 {
            if identity_rejected(pool, "musicbrainz", mbid, "artist", rows[0].0).await? {
                musicbrainz_id = None;
            } else {
                return Ok(Some(ResolvedOwner {
                    public_id: rows[0].0,
                    system: rows[0].1 == "system",
                }));
            }
        } else {
            let accepted_elsewhere: Option<(i32,)> = sqlx::query_as(
                "SELECT 1 FROM artist_external_identifier e JOIN artist a ON a.id = e.artist_id \
                 WHERE e.namespace = 'musicbrainz' AND e.value = $1 AND e.status = 'accepted' \
                   AND a.retired_at IS NULL LIMIT 1",
            )
            .bind(mbid)
            .fetch_optional(pool)
            .await?;
            if accepted_elsewhere.is_some() {
                return Ok(None);
            }
        }
    }
    let Some(name) = name else {
        return Ok(None);
    };
    let Some(key) = search_key(name) else {
        return Ok(None);
    };
    let rows: Vec<(Uuid, String)> = sqlx::query_as(
        "SELECT public_id, kind FROM artist WHERE name_key = $1 AND retired_at IS NULL \
           AND ($2 OR kind <> 'system') ORDER BY id LIMIT 2",
    )
    .bind(key.as_str())
    .bind(allow_system)
    .fetch_all(pool)
    .await?;
    if !rows.is_empty() {
        if rows.len() != 1 {
            return Ok(None);
        }
        let owner = ResolvedOwner {
            public_id: rows[0].0,
            system: rows[0].1 == "system",
        };
        if conflicts_with_accepted(
            musicbrainz_id,
            accepted_artist_id(pool, owner.public_id).await?.as_deref(),
        ) {
            return Ok(None);
        }
        return Ok(Some(owner));
    }
    let rows: Vec<(Uuid, String)> = sqlx::query_as(
        "SELECT a.public_id, a.kind FROM artist_alias al JOIN artist a ON a.id = al.artist_id \
         WHERE al.name_key = $1 AND a.retired_at IS NULL AND ($2 OR a.kind <> 'system') \
         ORDER BY a.id LIMIT 2",
    )
    .bind(key.as_str())
    .bind(allow_system)
    .fetch_all(pool)
    .await?;
    if rows.len() != 1 {
        return Ok(None);
    }
    let owner = ResolvedOwner {
        public_id: rows[0].0,
        system: rows[0].1 == "system",
    };
    if conflicts_with_accepted(
        musicbrainz_id,
        accepted_artist_id(pool, owner.public_id).await?.as_deref(),
    ) {
        return Ok(None);
    }
    Ok(Some(owner))
}

async fn release_supports_source_tracks(
    pool: &PgPool,
    release_public_id: Uuid,
    source_tracks: &[String],
) -> Result<bool, sqlx::Error> {
    if source_tracks.is_empty() {
        return Ok(true);
    }
    let local: Vec<(String,)> = sqlx::query_as(
        "SELECT t.title FROM release r JOIN release_membership rm ON rm.release_id = r.id \
         JOIN track t ON t.id = rm.track_id WHERE r.public_id = $1 \
           AND rm.is_addition = FALSE AND t.retired_at IS NULL \
         ORDER BY rm.disc_number, rm.position",
    )
    .bind(release_public_id)
    .fetch_all(pool)
    .await?;
    if local.is_empty() {
        return Ok(true);
    }
    let source_keys: Vec<_> = source_tracks
        .iter()
        .filter_map(|title| search_key(title))
        .collect();
    let local_keys: Vec<_> = local
        .iter()
        .filter_map(|(title,)| search_key(title))
        .collect();
    if source_keys.is_empty() || local_keys.is_empty() {
        return Ok(true);
    }
    if source_keys.len() == 1 {
        return Ok(local_keys.iter().any(|key| key == &source_keys[0]));
    }
    let mut cursor = 0_usize;
    for key in &source_keys {
        let Some(offset) = local_keys[cursor..].iter().position(|local| local == key) else {
            return Ok(false);
        };
        cursor += offset + 1;
    }
    Ok(true)
}

#[allow(clippy::too_many_lines)] // explicit accepted-ID, text and track fallback order
async fn resolve_release(
    pool: &PgPool,
    title: Option<&str>,
    artist: Option<ResolvedOwner>,
    year: Option<u16>,
    musicbrainz_id: Option<&str>,
    source_tracks: &[String],
    classification: Option<ReleaseClassification>,
) -> Result<Option<ResolvedOwner>, sqlx::Error> {
    let mut musicbrainz_id = musicbrainz_id;
    if let Some(mbid) = musicbrainz_id {
        let rows: Vec<(Uuid, String)> = sqlx::query_as(
            "SELECT r.public_id, a.kind FROM release_external_identifier e \
             JOIN release r ON r.id = e.release_id \
             JOIN artist a ON a.id = r.main_artist_id \
             WHERE e.namespace = 'musicbrainz' AND e.value = $1 AND e.status = 'accepted' \
               AND r.retired_at IS NULL \
               AND ($2::uuid IS NULL OR r.main_artist_id = \
                    (SELECT id FROM artist WHERE public_id = $2 AND retired_at IS NULL)) \
             ORDER BY r.id LIMIT 2",
        )
        .bind(mbid)
        .bind(artist.map(|owner| owner.public_id))
        .fetch_all(pool)
        .await?;
        if rows.len() == 1 {
            if identity_rejected(pool, "musicbrainz", mbid, "release", rows[0].0).await? {
                musicbrainz_id = None;
            } else {
                return Ok(Some(ResolvedOwner {
                    public_id: rows[0].0,
                    system: rows[0].1 == "system",
                }));
            }
        } else {
            let accepted_elsewhere: Option<(i32,)> = sqlx::query_as(
                "SELECT 1 FROM release_external_identifier e JOIN release r ON r.id = e.release_id \
                 WHERE e.namespace = 'musicbrainz' AND e.value = $1 AND e.status = 'accepted' \
                   AND r.retired_at IS NULL LIMIT 1",
            )
            .bind(mbid)
            .fetch_optional(pool)
            .await?;
            if accepted_elsewhere.is_some() {
                return Ok(None);
            }
        }
    }
    let (Some(title), Some(artist)) = (title, artist) else {
        return Ok(None);
    };
    let Some(key) = search_key(title) else {
        return Ok(None);
    };
    let rows: Vec<(Uuid,)> = sqlx::query_as(
        "SELECT public_id FROM release WHERE title_key = $1 AND main_artist_id = \
             (SELECT id FROM artist WHERE public_id = $2 AND retired_at IS NULL) \
           AND retired_at IS NULL \
           AND ($3::int IS NULL OR original_year = $3) \
           AND ($4::text IS NULL OR classification = $4) \
         ORDER BY id LIMIT 2",
    )
    .bind(key.as_str())
    .bind(artist.public_id)
    .bind(year.map(i32::from))
    .bind(classification.map(ReleaseClassification::as_str))
    .fetch_all(pool)
    .await?;
    // A reissue year alone cannot invalidate an otherwise track-corroborated
    // original; retry without the year filter only when track evidence exists.
    let rows = if rows.is_empty() && year.is_some() && !source_tracks.is_empty() {
        sqlx::query_as(
            "SELECT public_id FROM release WHERE title_key = $1 AND main_artist_id = \
                 (SELECT id FROM artist WHERE public_id = $2 AND retired_at IS NULL) \
               AND retired_at IS NULL \
               AND ($3::text IS NULL OR classification = $3) ORDER BY id LIMIT 2",
        )
        .bind(key.as_str())
        .bind(artist.public_id)
        .bind(classification.map(ReleaseClassification::as_str))
        .fetch_all(pool)
        .await?
    } else {
        rows
    };
    if !rows.is_empty() {
        if rows.len() != 1 {
            return Ok(None);
        }
        let owner = ResolvedOwner {
            public_id: rows[0].0,
            system: artist.system,
        };
        if conflicts_with_accepted(
            musicbrainz_id,
            accepted_release_id(pool, owner.public_id).await?.as_deref(),
        ) || !release_supports_source_tracks(pool, owner.public_id, source_tracks).await?
        {
            return Ok(None);
        }
        return Ok(Some(owner));
    }
    let rows: Vec<(Uuid,)> = sqlx::query_as(
        "SELECT r.public_id FROM release_alias al JOIN release r ON r.id = al.release_id \
         WHERE al.name_key = $1 AND r.main_artist_id = \
             (SELECT id FROM artist WHERE public_id = $2 AND retired_at IS NULL) \
           AND r.retired_at IS NULL \
           AND ($3::int IS NULL OR r.original_year = $3) \
           AND ($4::text IS NULL OR r.classification = $4) \
         ORDER BY r.id LIMIT 2",
    )
    .bind(key.as_str())
    .bind(artist.public_id)
    .bind(year.map(i32::from))
    .bind(classification.map(ReleaseClassification::as_str))
    .fetch_all(pool)
    .await?;
    let rows = if rows.is_empty() && year.is_some() && !source_tracks.is_empty() {
        sqlx::query_as(
            "SELECT r.public_id FROM release_alias al JOIN release r ON r.id = al.release_id \
             WHERE al.name_key = $1 AND r.main_artist_id = \
                 (SELECT id FROM artist WHERE public_id = $2 AND retired_at IS NULL) \
               AND r.retired_at IS NULL \
               AND ($3::text IS NULL OR r.classification = $3) ORDER BY r.id LIMIT 2",
        )
        .bind(key.as_str())
        .bind(artist.public_id)
        .bind(classification.map(ReleaseClassification::as_str))
        .fetch_all(pool)
        .await?
    } else {
        rows
    };
    if rows.len() != 1 {
        return Ok(None);
    }
    let owner = ResolvedOwner {
        public_id: rows[0].0,
        system: artist.system,
    };
    if conflicts_with_accepted(
        musicbrainz_id,
        accepted_release_id(pool, owner.public_id).await?.as_deref(),
    ) || !release_supports_source_tracks(pool, owner.public_id, source_tracks).await?
    {
        return Ok(None);
    }
    Ok(Some(owner))
}

async fn current_owner_digests(
    pool: &PgPool,
    kind: OwnerKind,
    owner: Uuid,
) -> Result<Vec<String>, sqlx::Error> {
    let rows: Vec<(String,)> = sqlx::query_as(
        "SELECT content_digest FROM artwork WHERE owner_kind = $1 \
           AND owner_public_id = $2 AND retired_at IS NULL",
    )
    .bind(kind.as_str())
    .bind(owner)
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(|(digest,)| digest).collect())
}

enum Scanned {
    Valid {
        classification: LocalImageClassification,
        prepared: artwork::PreparedImage,
    },
    Transient,
    Invalid,
    Excluded,
}

fn has_image_extension(name: &str) -> bool {
    std::path::Path::new(name)
        .extension()
        .and_then(|value| value.to_str())
        .is_some_and(|extension| {
            matches!(
                extension.to_ascii_lowercase().as_str(),
                "jpg" | "jpeg" | "png"
            )
        })
}

pub(crate) fn is_approved_artwork_directory(relative: &Path) -> bool {
    const MARKERS: [&str; 30] = [
        "cover",
        "covers",
        "booklet",
        "booklets",
        "scan",
        "scans",
        "band",
        "artist",
        "logo",
        "inlay",
        "insert",
        "inside",
        "digipack",
        "digipak",
        "packaging",
        "sleeve",
        "artwork",
        "art",
        "albumart",
        "coverart",
        "folderart",
        "photo",
        "photos",
        "portrait",
        "disc",
        "disk",
        "cd",
        "media",
        "label",
        "matrix",
    ];
    relative.components().any(|component| {
        let std::path::Component::Normal(part) = component else {
            return false;
        };
        let lower = part.to_string_lossy().to_ascii_lowercase();
        MARKERS.iter().any(|marker| {
            lower
                .split(|character: char| !character.is_ascii_alphanumeric())
                .any(|token| {
                    token == *marker
                        || token.strip_prefix(marker).is_some_and(|rest| {
                            !rest.is_empty() && rest.chars().all(|c| c.is_ascii_digit())
                        })
                })
        })
    })
}

/// Bounded, no-follow scan for candidate image files only. Only conventional
/// artwork directories are entered; a nested directory such as `Other Release`
/// is outside this Release's artwork boundary and must not contribute imagery.
fn scan_images(
    root: &Path,
    artist_name: Option<&str>,
    release_title: Option<&str>,
) -> Vec<(PathBuf, FileIdentity)> {
    #[allow(clippy::too_many_arguments)] // explicit branch order and input breadth
    fn visit(
        root: &Path,
        directory: &Path,
        depth: usize,
        seen: &mut usize,
        primaries: &mut Vec<(PathBuf, FileIdentity)>,
        others: &mut Vec<(PathBuf, FileIdentity)>,
        artist_name: Option<&str>,
        release_title: Option<&str>,
    ) {
        if depth > MAX_DEPTH || *seen >= MAX_SCANNED_IMAGES {
            return;
        }
        let Ok(entries) = std::fs::read_dir(directory) else {
            return;
        };
        let mut entries: Vec<_> = entries.filter_map(Result::ok).collect();
        entries.sort_by_key(std::fs::DirEntry::file_name);
        for entry in entries {
            if *seen >= MAX_SCANNED_IMAGES {
                break;
            }
            let name = entry.file_name();
            let Some(name_text) = name.to_str() else {
                continue;
            };
            if name_text.starts_with('.') {
                continue;
            }
            let Ok(metadata) = std::fs::symlink_metadata(entry.path()) else {
                continue;
            };
            if metadata.file_type().is_symlink() {
                continue;
            }
            if metadata.is_dir() {
                let directory = entry.path();
                let Ok(relative) = directory.strip_prefix(root) else {
                    continue;
                };
                if !is_approved_artwork_directory(relative) {
                    continue;
                }
                visit(
                    root,
                    &entry.path(),
                    depth + 1,
                    seen,
                    primaries,
                    others,
                    artist_name,
                    release_title,
                );
                continue;
            }
            if !metadata.is_file() {
                continue;
            }
            if has_image_extension(name_text)
                && let Ok(relative) = entry.path().strip_prefix(root)
            {
                *seen = seen.saturating_add(1);
                let candidate = (relative.to_path_buf(), FileIdentity::of_metadata(&metadata));
                let classification =
                    artwork_classification::classify(relative, artist_name, release_title);
                if classification.primary_candidate {
                    if primaries.len() < MAX_PRIMARY_IMAGES {
                        primaries.push(candidate);
                    }
                } else if others.len() < MAX_OTHER_IMAGES {
                    others.push(candidate);
                }
            }
        }
    }
    let mut primaries = Vec::new();
    let mut others = Vec::new();
    let mut seen = 0usize;
    visit(
        root,
        root,
        0,
        &mut seen,
        &mut primaries,
        &mut others,
        artist_name,
        release_title,
    );
    primaries.extend(others);
    primaries.sort_by(|(left, _), (right, _)| left.cmp(right));
    primaries
}

fn natural_sort_key(name: &str) -> String {
    let mut output = String::new();
    let mut digits = String::new();
    for character in name.to_ascii_lowercase().chars() {
        if character.is_ascii_digit() {
            digits.push(character);
        } else {
            if !digits.is_empty() {
                let value = digits.parse::<u64>().unwrap_or(u64::MAX);
                let _ = write!(output, "{value:08}");
                digits.clear();
            }
            output.push(character);
        }
    }
    if !digits.is_empty() {
        let value = digits.parse::<u64>().unwrap_or(u64::MAX);
        let _ = write!(output, "{value:08}");
    }
    output
}

fn conventional_front_rank(classification: &LocalImageClassification, relative: &Path) -> u16 {
    let stem = relative
        .file_stem()
        .and_then(|value| value.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    let names: &[&str] = match classification.purpose {
        ArtworkPurpose::Front => &["cover", "front", "albumart", "album", "art", "folder"],
        ArtworkPurpose::ArtistPortrait => &["artist", "band"],
        _ => return 99,
    };
    names
        .iter()
        .position(|name| {
            stem == *name
                || stem
                    .strip_prefix(name)
                    .is_some_and(|rest| rest.starts_with([' ', '-', '_', '.']) || rest.is_empty())
        })
        .map_or(99, |rank| u16::try_from(rank).unwrap_or(99))
}

/// Build the bounded candidate list from the discovered Release root and the
/// expressly approved cover roots. Approved cover roots contribute only their
/// direct image children, matching the existing cover-root boundary.
fn scan_artwork_sources(
    root: &Path,
    cover_roots: &[PathBuf],
    artist_name: Option<&str>,
    release_title: Option<&str>,
) -> Vec<(PathBuf, PathBuf, FileIdentity)> {
    let mut output: Vec<(PathBuf, PathBuf, FileIdentity)> =
        scan_images(root, artist_name, release_title)
            .into_iter()
            .map(|(relative, identity)| (root.to_path_buf(), relative, identity))
            .collect();
    for cover_root in cover_roots {
        let Ok(entries) = std::fs::read_dir(cover_root) else {
            continue;
        };
        let mut entries: Vec<_> = entries.filter_map(Result::ok).collect();
        entries.sort_by_key(std::fs::DirEntry::file_name);
        for entry in entries {
            if output.len() >= MAX_PRIMARY_IMAGES + MAX_OTHER_IMAGES {
                break;
            }
            let name = entry.file_name();
            let Some(name_text) = name.to_str() else {
                continue;
            };
            if name_text.starts_with('.') || !has_image_extension(name_text) {
                continue;
            }
            let Ok(metadata) = std::fs::symlink_metadata(entry.path()) else {
                continue;
            };
            if metadata.is_file() && !metadata.file_type().is_symlink() {
                output.push((
                    cover_root.clone(),
                    PathBuf::from(name_text),
                    FileIdentity::of_metadata(&metadata),
                ));
            }
        }
    }
    output
}

enum PreparedCandidate {
    Valid(artwork::PreparedImage),
    Transient,
    Invalid,
}

async fn prepare_candidate(
    root: &Path,
    relative: &Path,
    classification: &LocalImageClassification,
    identity: FileIdentity,
    min_width: u32,
    min_height: u32,
) -> Scanned {
    if classification.excluded {
        return Scanned::Excluded;
    }
    let path = root.join(relative);
    let metadata = match std::fs::symlink_metadata(&path) {
        Ok(metadata) if metadata.is_file() && !metadata.file_type().is_symlink() => metadata,
        Ok(_) => return Scanned::Invalid,
        Err(_) => return Scanned::Transient,
    };
    if metadata.len() == 0 || metadata.len() > MAX_IMAGE_BYTES {
        return Scanned::Invalid;
    }
    let root_owned = root.to_path_buf();
    let relative_owned = relative.to_path_buf();
    let prepared = tokio::task::spawn_blocking(move || {
        let mut source = match VerifiedSource::open(
            &root_owned,
            &root_owned.join(&relative_owned),
            Some(identity),
        ) {
            Ok(source) => source,
            Err(error)
                if error.kind() == std::io::ErrorKind::NotFound
                    || error.to_string().contains("changed after discovery") =>
            {
                return PreparedCandidate::Transient;
            }
            Err(_) => return PreparedCandidate::Invalid,
        };
        let mut bytes = Vec::new();
        let mut limited = source.file().take(MAX_IMAGE_BYTES.saturating_add(1));
        if limited.read_to_end(&mut bytes).is_err() {
            return PreparedCandidate::Transient;
        }
        if bytes.is_empty() || u64::try_from(bytes.len()).unwrap_or(u64::MAX) > MAX_IMAGE_BYTES {
            return PreparedCandidate::Invalid;
        }
        let _ = &mut source;
        let Some(media_type) = artwork::sniff_image_media_type(&bytes) else {
            return PreparedCandidate::Invalid;
        };
        match artwork::prepare_catalog_upload(&bytes, media_type) {
            Ok(prepared) => PreparedCandidate::Valid(prepared),
            Err(_) => PreparedCandidate::Invalid,
        }
    })
    .await;
    match prepared {
        Ok(PreparedCandidate::Valid(prepared))
            if prepared.width >= min_width && prepared.height >= min_height =>
        {
            Scanned::Valid {
                classification: classification.clone(),
                prepared,
            }
        }
        Ok(PreparedCandidate::Transient) => Scanned::Transient,
        _ => Scanned::Invalid,
    }
}

#[allow(clippy::too_many_arguments)] // explicit branch order and input breadth
async fn try_embedded_front(
    pool: &PgPool,
    volume: &crate::storage::Volume,
    volume_id: i64,
    root: &Path,
    audio_files: &[PathBuf],
    owner: Uuid,
    local_min_width: u32,
    local_min_height: u32,
    now: Timestamp,
) -> bool {
    let Some(cover) = crate::ingest::cover::detect_embedded(root, audio_files) else {
        return false;
    };
    if cover.width < local_min_width || cover.height < local_min_height {
        return false;
    }
    let prepared =
        tokio::task::spawn_blocking(move || artwork::prepare(&cover.bytes, cover.media_type)).await;
    let Ok(Ok(prepared)) = prepared else {
        return false;
    };
    matches!(
        artwork::import_classified(
            pool,
            volume,
            volume_id,
            OwnerKind::Release,
            owner,
            &prepared,
            "auto_ingest",
            ArtworkRole::Primary,
            ArtworkPurpose::Front,
            PublicationExpectation::Missing,
            Some(crate::artwork::PublicationProvenance {
                provider: "local",
                entity_kind: Some("release"),
                external_id: None,
                provider_image_id: None,
                source_reference: Some("embedded"),
                attribution: None,
                decision_evidence: Some("embedded-front"),
                policy_version: "artwork-policy-v1",
                match_confidence: Some("local"),
            }),
            None,
            now,
        )
        .await,
        Ok(PublicationOutcome::Published(_))
    )
}

/// Best-effort metadata used only when source description rejects the directory
/// before the normal ART-09 pass. It never creates catalog entities.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FallbackSource {
    /// Embedded-tag Artist fallback, then a directory clue when tags are absent.
    pub artist: Option<String>,
    /// Embedded-tag Release title fallback, then a directory clue when tags are absent.
    pub title: Option<String>,
    /// Embedded-tag year fallback, then a directory clue when tags are absent.
    pub year: Option<u16>,
    /// Sidecar release-type hint, such as Live or Soundtrack.
    pub release_type: Option<String>,
    /// Whether the fallback identifies Various Artists.
    pub various_artists: bool,
    /// Bounded audio paths for embedded-cover recovery.
    pub audio_files: Vec<PathBuf>,
}

impl FallbackSource {
    /// Derive bounded recovery metadata from readable audio tags first, then
    /// any missing fields from the directory name and audio-file paths. This is
    /// read-only and never publishing on its own.
    #[must_use]
    pub fn resolve(root: &Path) -> Self {
        let audio_files = bounded_audio_files(root);
        let sidecar_path = root.join("melodee-metadata.json");
        let sidecar = std::fs::symlink_metadata(&sidecar_path)
            .ok()
            .filter(|metadata| {
                metadata.is_file()
                    && !metadata.file_type().is_symlink()
                    && metadata.len() <= crate::ingest::source::MAX_SIDECAR_BYTES
            })
            .and_then(|_| std::fs::read_to_string(&sidecar_path).ok())
            .map(|text| crate::ingest::source::parse_json_metadata(&text));
        let mut artist = sidecar
            .as_ref()
            .and_then(|metadata| metadata.main_artist.clone());
        let mut title = sidecar.as_ref().and_then(|metadata| metadata.title.clone());
        let mut year = sidecar.as_ref().and_then(|metadata| metadata.year);
        let release_type = sidecar
            .as_ref()
            .and_then(|metadata| metadata.release_type.clone());
        for path in audio_files.iter().take(2) {
            let Ok(tags) = crate::media::tags::probe(path) else {
                continue;
            };
            if artist.is_none() {
                artist = tags.album_artist.or(tags.artist);
            }
            if title.is_none() {
                title = tags.album;
            }
            if year.is_none() {
                year = tags.year;
            }
            if artist.is_some() && title.is_some() && year.is_some() {
                break;
            }
        }
        let directory = DirectoryNameParser::resolve_path(root).0;
        let artist = artist.or(directory.artist);
        let title = title.or(directory.title);
        let year = year.or(directory.year);
        let various_artists = artist.as_deref().is_some_and(is_various_marker);
        Self {
            artist,
            title,
            year,
            release_type,
            various_artists,
            audio_files,
        }
    }
}

fn source_track_titles(audio_files: &[PathBuf]) -> Vec<String> {
    audio_files
        .iter()
        .take(3)
        .filter_map(|path| {
            crate::media::tags::probe(path)
                .ok()
                .and_then(|tags| tags.title)
        })
        .collect()
}

/// Bounded audio-file scan used by source identity and fallback recovery.
#[must_use]
pub fn bounded_audio_files(root: &Path) -> Vec<PathBuf> {
    let mut audio = Vec::new();
    scan_fallback_audio_at(root, 0, &mut audio);
    audio
}

fn scan_fallback_audio_at(directory: &Path, depth: usize, audio: &mut Vec<PathBuf>) {
    if depth > MAX_SOURCE_DEPTH || audio.len() >= MAX_SOURCE_FILES {
        return;
    }
    let Ok(entries) = std::fs::read_dir(directory) else {
        return;
    };
    let mut entries: Vec<_> = entries.flatten().collect();
    entries.sort_by_key(std::fs::DirEntry::file_name);
    for entry in entries {
        if audio.len() >= MAX_SOURCE_FILES {
            break;
        }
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
        if file_type.is_dir() {
            scan_fallback_audio_at(&entry.path(), depth.saturating_add(1), audio);
            continue;
        }
        let extension = entry
            .path()
            .extension()
            .and_then(|extension| extension.to_str())
            .map(str::to_ascii_lowercase);
        if extension
            .as_deref()
            .is_some_and(|extension| audio_extensions().contains(&extension))
        {
            audio.push(entry.path());
        }
    }
}

/// Recover valid local artwork for existing owners independently of the audio
/// pipeline. Bounded and best-effort; each owner is evaluated separately.
///
/// # Errors
/// Never fails the caller: database/storage failures are reflected in the
/// report's `unresolved` flag and audit detail, while audio ingestion proceeds.
#[allow(clippy::too_many_arguments)] // explicit branch order and input breadth
pub async fn recover_local_artwork(
    pool: &PgPool,
    volume: &Volume,
    volume_id: i64,
    root: &Path,
    artist_name: Option<&str>,
    release_title: Option<&str>,
    year: Option<u16>,
    various_artists: bool,
    cover_roots: &[PathBuf],
    audio_files: &[PathBuf],
    local_min_width: u32,
    local_min_height: u32,
    now: Timestamp,
    cancelled: &crate::cancel::CancellationToken,
) -> RecoveryReport {
    recover_local_artwork_inner(
        pool,
        volume,
        volume_id,
        root,
        artist_name,
        release_title,
        year,
        various_artists,
        cover_roots,
        audio_files,
        local_min_width,
        local_min_height,
        now,
        cancelled,
        None,
        None,
        None,
    )
    .await
}

/// Recover local artwork using bounded source-provided accepted-id lookups in
/// addition to names and aliases.
///
/// # Errors
/// Never fails the caller; recovery is best-effort as described for
/// [`recover_local_artwork`].
#[allow(clippy::too_many_arguments)] // explicit branch order and input breadth
pub async fn recover_local_artwork_with_identity(
    pool: &PgPool,
    volume: &Volume,
    volume_id: i64,
    root: &Path,
    artist_name: Option<&str>,
    release_title: Option<&str>,
    year: Option<u16>,
    various_artists: bool,
    cover_roots: &[PathBuf],
    audio_files: &[PathBuf],
    local_min_width: u32,
    local_min_height: u32,
    now: Timestamp,
    cancelled: &crate::cancel::CancellationToken,
    artist_mbid: Option<&str>,
    release_mbid: Option<&str>,
) -> RecoveryReport {
    recover_local_artwork_inner(
        pool,
        volume,
        volume_id,
        root,
        artist_name,
        release_title,
        year,
        various_artists,
        cover_roots,
        audio_files,
        local_min_width,
        local_min_height,
        now,
        cancelled,
        artist_mbid,
        release_mbid,
        None,
    )
    .await
}

/// Recover local artwork using accepted identifiers and the source Release
/// classification when available.
///
/// # Errors
/// Never fails the caller; recovery is best-effort as described for
/// [`recover_local_artwork`].
#[allow(clippy::too_many_arguments)] // explicit branch order and input breadth
pub async fn recover_local_artwork_with_identity_and_classification(
    pool: &PgPool,
    volume: &Volume,
    volume_id: i64,
    root: &Path,
    artist_name: Option<&str>,
    release_title: Option<&str>,
    year: Option<u16>,
    various_artists: bool,
    cover_roots: &[PathBuf],
    audio_files: &[PathBuf],
    local_min_width: u32,
    local_min_height: u32,
    now: Timestamp,
    cancelled: &crate::cancel::CancellationToken,
    artist_mbid: Option<&str>,
    release_mbid: Option<&str>,
    classification: Option<ReleaseClassification>,
) -> RecoveryReport {
    recover_local_artwork_inner(
        pool,
        volume,
        volume_id,
        root,
        artist_name,
        release_title,
        year,
        various_artists,
        cover_roots,
        audio_files,
        local_min_width,
        local_min_height,
        now,
        cancelled,
        artist_mbid,
        release_mbid,
        classification,
    )
    .await
}

#[allow(clippy::too_many_arguments)] // explicit branch order and input breadth
#[allow(clippy::too_many_lines)] // explicit branch order and input breadth
async fn recover_local_artwork_inner(
    pool: &PgPool,
    volume: &Volume,
    volume_id: i64,
    root: &Path,
    artist_name: Option<&str>,
    release_title: Option<&str>,
    year: Option<u16>,
    various_artists: bool,
    cover_roots: &[PathBuf],
    audio_files: &[PathBuf],
    local_min_width: u32,
    local_min_height: u32,
    now: Timestamp,
    cancelled: &crate::cancel::CancellationToken,
    artist_mbid: Option<&str>,
    release_mbid: Option<&str>,
    classification: Option<ReleaseClassification>,
) -> RecoveryReport {
    let mut report = RecoveryReport::default();
    let audio_for_tracks: Vec<PathBuf> = audio_files.iter().take(3).cloned().collect();
    let source_tracks = tokio::task::spawn_blocking(move || source_track_titles(&audio_for_tracks))
        .await
        .unwrap_or_default();
    let artist =
        if let Ok(artist) = resolve_artist(pool, artist_name, various_artists, artist_mbid).await {
            artist
        } else {
            report.unresolved = true;
            None
        };
    let release = if let Ok(release) = resolve_release(
        pool,
        release_title,
        artist,
        year,
        release_mbid,
        &source_tracks,
        classification,
    )
    .await
    {
        release
    } else {
        report.unresolved = true;
        None
    };
    // A system Artist can identify a confirmed compilation Release, but its own
    // portrait/logo must never be attached from an unidentified local file.
    let artist = artist.filter(|owner| !owner.system);
    if artist.is_none() && release.is_none() {
        report.unresolved = true;
        return report;
    }
    let mut candidates = Vec::new();
    for (base, relative, identity) in
        scan_artwork_sources(root, cover_roots, artist_name, release_title)
    {
        if cancelled.is_cancelled() {
            return report;
        }
        let classification =
            artwork_classification::classify(&relative, artist_name, release_title);
        let scanned = prepare_candidate(
            &base,
            &relative,
            &classification,
            identity,
            local_min_width,
            local_min_height,
        )
        .await;
        match scanned {
            Scanned::Valid {
                classification,
                prepared,
                ..
            } => candidates.push((classification, prepared, relative, base == root)),
            Scanned::Invalid => report.invalid += 1,
            Scanned::Transient => report.transient += 1,
            Scanned::Excluded => report.excluded += 1,
        }
    }
    // Primary candidates first (fronts/portraits), then non-thumbnail additional
    // packaging, then thumbnail last-resort candidates. Primary candidates use
    // the established conventional name order and natural numeric order.
    candidates.sort_by_key(|(classification, _, relative, from_release_root)| {
        let group = match (classification.primary_candidate, classification.thumbnail) {
            (true, _) => 0_u8,
            (false, false) => 1_u8,
            (false, true) => 2_u8,
        };
        let rank = if group == 0 {
            conventional_front_rank(classification, relative)
        } else {
            99
        };
        let name = relative
            .file_name()
            .and_then(|value| value.to_str())
            .unwrap_or_default()
            .to_ascii_lowercase();
        (group, !*from_release_root, rank, natural_sort_key(&name))
    });

    let mut artist_primary_filled = false;
    let mut release_primary_filled = false;
    let mut artist_digests = match artist {
        Some(owner) => current_owner_digests(pool, OwnerKind::Artist, owner.public_id)
            .await
            .unwrap_or_default(),
        None => Vec::new(),
    };
    let mut release_digests = match release {
        Some(owner) => current_owner_digests(pool, OwnerKind::Release, owner.public_id)
            .await
            .unwrap_or_default(),
        None => Vec::new(),
    };
    let artist_has_primary = match artist {
        Some(owner) => artist_digests_has_primary(pool, owner.public_id)
            .await
            .unwrap_or(false),
        None => false,
    };
    let release_has_primary = match release {
        Some(owner) => release_digests_has_primary(pool, owner.public_id)
            .await
            .unwrap_or(false),
        None => false,
    };

    let mut embedded_attempted = false;
    for (classification, prepared, _relative, _from_release_root) in candidates {
        if cancelled.is_cancelled() {
            return report;
        }
        let is_artist = classification.owner == OwnerKind::Artist;
        let owner = if is_artist { artist } else { release };
        let Some(owner) = owner else {
            report.unresolved = true;
            continue;
        };
        if is_artist
            && !matches!(
                classification.purpose,
                ArtworkPurpose::ArtistPortrait
                    | ArtworkPurpose::ArtistLogo
                    | ArtworkPurpose::Unknown
            )
        {
            continue;
        }
        if !is_artist
            && matches!(
                classification.purpose,
                ArtworkPurpose::ArtistPortrait | ArtworkPurpose::ArtistLogo
            )
        {
            continue;
        }
        let digests = if is_artist {
            &mut artist_digests
        } else {
            &mut release_digests
        };
        if digests.iter().any(|digest| digest == &prepared.digest) {
            report.duplicates += 1;
            continue;
        }
        let wants_primary = if classification.owner == OwnerKind::Artist {
            matches!(classification.purpose, ArtworkPurpose::ArtistPortrait)
                && classification.primary_candidate
                && !artist_primary_filled
                && !artist_has_primary
        } else {
            matches!(classification.purpose, ArtworkPurpose::Front)
                && classification.primary_candidate
                && !release_primary_filled
                && !release_has_primary
        };
        // A thumbnail becomes primary only as the last candidate for an owner
        // with no full-resolution option.
        let wants_thumbnail_primary = if wants_primary {
            false
        } else if classification.thumbnail
            && matches!(
                classification.purpose,
                ArtworkPurpose::Front | ArtworkPurpose::ArtistPortrait
            )
        {
            let owner_primary = if is_artist {
                artist_has_primary
            } else {
                release_has_primary
            };
            let filled = if is_artist {
                artist_primary_filled
            } else {
                release_primary_filled
            };
            !owner_primary && !filled
        } else {
            false
        };
        if wants_thumbnail_primary
            && !is_artist
            && !embedded_attempted
            && !release_has_primary
            && !release_primary_filled
            && let Some(owner) = release
        {
            embedded_attempted = true;
            if try_embedded_front(
                pool,
                volume,
                volume_id,
                root,
                audio_files,
                owner.public_id,
                local_min_width,
                local_min_height,
                now,
            )
            .await
            {
                if cancelled.is_cancelled() {
                    return report;
                }
                report.release_primary += 1;
                release_primary_filled = true;
                continue;
            }
        }
        if classification.thumbnail && !wants_primary && !wants_thumbnail_primary {
            continue;
        }
        let filled_in_this_pass = if is_artist {
            artist_primary_filled
        } else {
            release_primary_filled
        };
        if classification.primary_candidate
            && classification.purpose == ArtworkPurpose::Front
            && filled_in_this_pass
        {
            report.duplicates += 1;
            continue;
        }
        let (role, expectation) = if wants_primary || wants_thumbnail_primary {
            (ArtworkRole::Primary, PublicationExpectation::Missing)
        } else {
            (
                ArtworkRole::Additional,
                PublicationExpectation::Unconditional,
            )
        };
        let origin = if wants_primary || wants_thumbnail_primary {
            if is_artist { "artist" } else { "release" }
        } else {
            "additional"
        };
        let publication = artwork::import_classified(
            pool,
            volume,
            volume_id,
            classification.owner,
            owner.public_id,
            &prepared,
            "auto_ingest",
            role,
            classification.purpose,
            expectation,
            Some(artwork::PublicationProvenance {
                provider: "local",
                entity_kind: Some(if is_artist { "artist" } else { "release" }),
                external_id: None,
                provider_image_id: None,
                source_reference: Some(origin),
                attribution: None,
                decision_evidence: Some(classification.reason),
                policy_version: "artwork-policy-v1",
                match_confidence: Some("local"),
            }),
            None,
            now,
        )
        .await;
        match publication {
            Ok(PublicationOutcome::Published(_)) => {
                digests.push(prepared.digest.clone());
                match role {
                    ArtworkRole::Primary => {
                        if is_artist {
                            report.artist_primary += 1;
                            artist_primary_filled = true;
                        } else {
                            report.release_primary += 1;
                            release_primary_filled = true;
                        }
                    }
                    ArtworkRole::Additional => report.additional += 1,
                }
            }
            Ok(PublicationOutcome::AlreadySatisfied | PublicationOutcome::Stale { .. }) => {
                report.duplicates += 1;
            }
            Err(artwork::ArtworkError::Invalid(_) | artwork::ArtworkError::Process(_)) => {
                report.invalid += 1;
            }
            Err(_) => report.unresolved = true,
        }
    }
    if !embedded_attempted
        && !cancelled.is_cancelled()
        && let Some(owner) = release
        && !has_primary(
            pool,
            OwnerKind::Release,
            owner.public_id,
            ArtworkPurpose::Front,
        )
        .await
        .unwrap_or(false)
        && try_embedded_front(
            pool,
            volume,
            volume_id,
            root,
            audio_files,
            owner.public_id,
            local_min_width,
            local_min_height,
            now,
        )
        .await
    {
        report.release_primary += 1;
    }
    report
}

/// Attach classified additional artwork for the newly resolved Release and its
/// main Artist after a successful audio commit. The conventional cover/artist
/// checks run first; this pass preserves logos and other purpose-classified
/// imagery without changing the primary. It is bounded, best-effort and
/// idempotent by current owner digest.
#[allow(clippy::too_many_arguments)] // explicit branch order and input breadth
#[allow(clippy::too_many_lines)] // explicit branch order and input breadth
pub async fn attach_classified_additional(
    pool: &PgPool,
    volume: &Volume,
    volume_id: i64,
    release_public_id: Uuid,
    root: &Path,
    cover_roots: &[PathBuf],
    artist_name: Option<&str>,
    release_title: Option<&str>,
    local_min_width: u32,
    local_min_height: u32,
    now: Timestamp,
    cancelled: &crate::cancel::CancellationToken,
) -> usize {
    let Ok(artist): Result<Option<Uuid>, _> = sqlx::query_scalar(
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
    let mut artist_digests = match artist {
        Some(id) => current_owner_digests(pool, OwnerKind::Artist, id)
            .await
            .unwrap_or_default(),
        None => Vec::new(),
    };
    let mut release_digests = current_owner_digests(pool, OwnerKind::Release, release_public_id)
        .await
        .unwrap_or_default();
    let candidates = scan_artwork_sources(root, cover_roots, artist_name, release_title);
    let mut attached = 0usize;
    for (base, relative, identity) in candidates {
        if cancelled.is_cancelled() {
            break;
        }
        let classification =
            artwork_classification::classify(&relative, artist_name, release_title);
        let Scanned::Valid {
            classification,
            prepared,
        } = prepare_candidate(
            &base,
            &relative,
            &classification,
            identity,
            local_min_width,
            local_min_height,
        )
        .await
        else {
            continue;
        };
        if classification.thumbnail {
            continue;
        }
        let owner = if classification.owner == OwnerKind::Artist {
            let Some(artist) = artist else {
                continue;
            };
            (OwnerKind::Artist, artist)
        } else {
            (OwnerKind::Release, release_public_id)
        };
        let digests = if owner.0 == OwnerKind::Artist {
            &mut artist_digests
        } else {
            &mut release_digests
        };
        if digests.iter().any(|digest| digest == &prepared.digest) {
            continue;
        }
        let origin = if owner.0 == OwnerKind::Artist {
            "artist"
        } else {
            "release"
        };
        match artwork::import_classified(
            pool,
            volume,
            volume_id,
            owner.0,
            owner.1,
            &prepared,
            "auto_ingest",
            ArtworkRole::Additional,
            classification.purpose,
            PublicationExpectation::Unconditional,
            Some(artwork::PublicationProvenance {
                provider: "local",
                entity_kind: Some(origin),
                external_id: None,
                provider_image_id: None,
                source_reference: Some("additional"),
                attribution: None,
                decision_evidence: Some(classification.reason),
                policy_version: "artwork-policy-v1",
                match_confidence: Some("local"),
            }),
            None,
            now,
        )
        .await
        {
            Ok(PublicationOutcome::Published(_)) => {
                digests.push(prepared.digest.clone());
                attached += 1;
            }
            Ok(PublicationOutcome::AlreadySatisfied) => {
                digests.push(prepared.digest.clone());
            }
            _ => {}
        }
    }
    attached
}

async fn artist_digests_has_primary(pool: &PgPool, owner: Uuid) -> Result<bool, sqlx::Error> {
    has_primary(
        pool,
        OwnerKind::Artist,
        owner,
        ArtworkPurpose::ArtistPortrait,
    )
    .await
}

async fn release_digests_has_primary(pool: &PgPool, owner: Uuid) -> Result<bool, sqlx::Error> {
    has_primary(pool, OwnerKind::Release, owner, ArtworkPurpose::Front).await
}

async fn has_primary(
    pool: &PgPool,
    kind: OwnerKind,
    owner: Uuid,
    purpose: ArtworkPurpose,
) -> Result<bool, sqlx::Error> {
    let row: Option<(i32,)> = sqlx::query_as(
        "SELECT 1 FROM artwork WHERE owner_kind = $1 AND owner_public_id = $2 \
           AND role = 'primary' AND purpose = $3 AND retired_at IS NULL",
    )
    .bind(kind.as_str())
    .bind(owner)
    .bind(purpose.as_str())
    .fetch_optional(pool)
    .await?;
    Ok(row.is_some())
}

/// Enqueue bounded provider work for missing primaries after local discovery.
///
/// This performs only database work. It never waits on a provider and is
/// coalesced against an existing pending/running fill target for the same owner
/// and purpose. The caller decides whether at least one automatic image provider
/// is ready.
///
/// # Errors
/// Returns [`StoreError`] when the durable batch/job cannot be created.
#[allow(clippy::too_many_lines)] // explicit branch order and input breadth
pub async fn queue_missing_artwork_for_owners(
    pool: &PgPool,
    release_public_id: Option<Uuid>,
    artist_public_id: Option<Uuid>,
    now: Timestamp,
    artist_delay_secs: u64,
) -> Result<Option<Uuid>, StoreError> {
    let mut targets = Vec::new();
    if let Some(release) = release_public_id {
        let missing = !has_primary(pool, OwnerKind::Release, release, ArtworkPurpose::Front)
            .await
            .map_err(StoreError::Database)?;
        let active = artwork_search::active_fill_target(
            pool,
            OwnerKind::Release,
            release,
            ArtworkPurpose::Front,
        )
        .await?;
        if missing && active.is_none() {
            targets.push(NewTarget {
                owner_kind: OwnerKind::Release,
                owner_public_id: release,
                purpose: ArtworkPurpose::Front,
                intent: SearchIntent::Fill,
                expected_primary: None,
                expected_additional: None,
                reason: None,
            });
        }
    }
    if let Some(artist) = artist_public_id {
        let missing = !has_primary(
            pool,
            OwnerKind::Artist,
            artist,
            ArtworkPurpose::ArtistPortrait,
        )
        .await
        .map_err(StoreError::Database)?;
        let active = artwork_search::active_fill_target(
            pool,
            OwnerKind::Artist,
            artist,
            ArtworkPurpose::ArtistPortrait,
        )
        .await?;
        if missing && active.is_none() {
            targets.push(NewTarget {
                owner_kind: OwnerKind::Artist,
                owner_public_id: artist,
                purpose: ArtworkPurpose::ArtistPortrait,
                intent: SearchIntent::Fill,
                expected_primary: None,
                expected_additional: None,
                reason: None,
            });
        }
    }
    if targets.is_empty() {
        return Ok(None);
    }
    let purpose = if targets
        .iter()
        .any(|target| target.owner_kind == OwnerKind::Release)
    {
        ArtworkPurpose::Front
    } else {
        ArtworkPurpose::ArtistPortrait
    };
    let now_ms = i64::try_from(now.as_millis()).unwrap_or(i64::MAX);
    let has_artist = targets
        .iter()
        .any(|target| target.owner_kind == OwnerKind::Artist);
    let has_release = targets
        .iter()
        .any(|target| target.owner_kind == OwnerKind::Release);
    let delay_ms = i64::try_from(artist_delay_secs.saturating_mul(1_000)).unwrap_or(i64::MAX);
    let batch = artwork_search::create_batch(
        pool,
        "ingest-worker",
        "ingest",
        "targets",
        None,
        purpose,
        None,
        &targets,
        None,
        false,
        now_ms,
    )
    .await?;
    if delay_ms > 0 && has_artist {
        let next_attempt_ms = now_ms.saturating_add(delay_ms);
        sqlx::query(
            "UPDATE artwork_search_target SET next_attempt_at = to_timestamp($2::bigint / 1000.0), \
                    updated_at = now() \
             WHERE batch_id = (SELECT id FROM artwork_search_batch WHERE public_id = $1) \
               AND owner_kind = 'artist' AND purpose = 'artist_portrait' AND state = 'pending'",
        )
        .bind(batch.public_id)
        .bind(next_attempt_ms)
        .execute(pool)
        .await?;
    }
    let run_after = if has_artist && !has_release && delay_ms > 0 {
        Timestamp::from_millis(u64::try_from(now_ms.saturating_add(delay_ms)).unwrap_or(u64::MAX))
    } else {
        now
    };
    let job = JobId::generate();
    let payload = serde_json::json!({"batchId": batch.public_id.hyphenated().to_string()});
    if let Err(error) = crate::store::jobs::enqueue_with_argument(
        pool,
        job,
        JobKind::ArtworkSearch,
        0,
        &[ResourceClass::Network],
        run_after,
        &payload.to_string(),
    )
    .await
    {
        let _ = artwork_search::cancel_batch(pool, batch.public_id, "ingest-worker").await;
        return Err(error);
    }
    Ok(Some(batch.public_id))
}

/// Resolve existing owners from trusted source metadata and queue missing work.
///
/// # Errors
/// Returns [`StoreError`] when owner lookup or batch creation fails.
pub async fn queue_missing_artwork_for_source(
    pool: &PgPool,
    artist_name: Option<&str>,
    release_title: Option<&str>,
    year: Option<u16>,
    various_artists: bool,
    now: Timestamp,
) -> Result<Option<Uuid>, StoreError> {
    queue_missing_artwork_for_source_with_identity(
        pool,
        artist_name,
        release_title,
        year,
        various_artists,
        now,
        None,
        None,
        &[],
        0,
        None,
    )
    .await
}

/// Queue missing artwork after resolving owners by accepted identifiers and
/// aliases in addition to names.
///
/// # Errors
/// Returns [`StoreError`] when owner lookup or batch creation fails.
#[allow(clippy::too_many_arguments)] // explicit branch order and input breadth
pub async fn queue_missing_artwork_for_source_with_identity(
    pool: &PgPool,
    artist_name: Option<&str>,
    release_title: Option<&str>,
    year: Option<u16>,
    various_artists: bool,
    now: Timestamp,
    artist_mbid: Option<&str>,
    release_mbid: Option<&str>,
    audio_files: &[PathBuf],
    artist_delay_secs: u64,
    classification: Option<ReleaseClassification>,
) -> Result<Option<Uuid>, StoreError> {
    let audio_for_tracks: Vec<PathBuf> = audio_files.iter().take(3).cloned().collect();
    let source_tracks = tokio::task::spawn_blocking(move || source_track_titles(&audio_for_tracks))
        .await
        .unwrap_or_default();
    let artist = resolve_artist(pool, artist_name, various_artists, artist_mbid)
        .await
        .map_err(StoreError::Database)?;
    let release = resolve_release(
        pool,
        release_title,
        artist,
        year,
        release_mbid,
        &source_tracks,
        classification,
    )
    .await
    .map_err(StoreError::Database)?;
    let artist_public_id = artist
        .filter(|owner| !owner.system)
        .map(|owner| owner.public_id);
    queue_missing_artwork_for_owners(
        pool,
        release.map(|owner| owner.public_id),
        artist_public_id,
        now,
        artist_delay_secs,
    )
    .await
}

/// Queue missing work for a Release committed by the audio pipeline.
///
/// # Errors
/// Returns [`StoreError`] when owner lookup or batch creation fails.
pub async fn queue_missing_artwork_for_committed_release(
    pool: &PgPool,
    release_public_id: Uuid,
    now: Timestamp,
    artist_delay_secs: u64,
) -> Result<Option<Uuid>, StoreError> {
    let row: Option<(Uuid, String)> = sqlx::query_as(
        "SELECT a.public_id, a.kind FROM release r JOIN artist a ON a.id = r.main_artist_id \
         WHERE r.public_id = $1 AND r.retired_at IS NULL AND a.retired_at IS NULL",
    )
    .bind(release_public_id)
    .fetch_optional(pool)
    .await
    .map_err(StoreError::Database)?;
    let Some((artist_public, artist_kind)) = row else {
        return Ok(None);
    };
    let artist = (artist_kind != "system").then_some(artist_public);
    queue_missing_artwork_for_owners(
        pool,
        Some(release_public_id),
        artist,
        now,
        artist_delay_secs,
    )
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write_pattern_image(path: &Path, marker: &str) {
        let mut bytes = include_bytes!("../../assets/artwork/release.jpg").to_vec();
        bytes.push(marker.as_bytes().first().copied().unwrap_or(0));
        std::fs::write(path, bytes).expect("write test image");
    }

    #[test]
    fn artwork_directory_markers_do_not_match_inside_words() {
        assert!(is_approved_artwork_directory(Path::new("Band")));
        assert!(is_approved_artwork_directory(Path::new("Kinks Scans")));
        assert!(is_approved_artwork_directory(Path::new("Cover")));
        assert!(!is_approved_artwork_directory(Path::new("Bandwidth")));
        assert!(!is_approved_artwork_directory(Path::new("Artists")));
        assert!(!is_approved_artwork_directory(Path::new("Other Release")));
    }

    #[test]
    fn primary_candidates_are_not_crowded_out_by_other_images() {
        let root = std::env::temp_dir().join(format!(
            "melodee-primary-budget-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |duration| duration.as_nanos())
        ));
        std::fs::create_dir_all(&root).expect("root");
        for index in 0..70 {
            std::fs::write(root.join(format!("00 scan {index:02}.jpg")), b"x").expect("scan file");
        }
        std::fs::write(root.join("Cover.jpg"), b"x").expect("cover");
        std::fs::write(root.join("Band.jpg"), b"x").expect("band");
        let scanned = scan_images(&root, None, None);
        assert!(
            scanned
                .iter()
                .any(|(relative, _)| relative.file_name().is_some_and(|name| name == "Cover.jpg")),
            "the primary budget must still reach Cover.jpg after many scans"
        );
        assert!(
            scanned
                .iter()
                .any(|(relative, _)| relative.file_name().is_some_and(|name| name == "Band.jpg")),
            "the primary budget must still reach Band.jpg after many scans"
        );
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn named_release_front_is_primary_before_the_scan_budget() {
        let root = std::env::temp_dir().join(format!(
            "melodee-named-front-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |duration| duration.as_nanos())
        ));
        std::fs::create_dir_all(&root).expect("root");
        for index in 0..70 {
            std::fs::write(root.join(format!("00 scan {index:02}.jpg")), b"x").expect("scan");
        }
        std::fs::write(root.join("Winger - Pull.jpg"), b"x").expect("named front");
        let scanned = scan_images(&root, Some("Winger"), Some("Pull"));
        assert!(
            scanned.iter().any(|(relative, _)| relative
                .file_name()
                .is_some_and(|name| name == "Winger - Pull.jpg")),
            "a named Release front must be classified before the primary budget"
        );
        let _ = std::fs::remove_dir_all(root);
    }

    #[tokio::test]
    async fn changing_file_between_scan_and_read_is_rejected() {
        let root = std::env::temp_dir().join(format!(
            "melodee-changing-s13-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |duration| duration.as_nanos())
        ));
        std::fs::create_dir_all(&root).expect("root");
        let cover = root.join("Cover.jpg");
        let band = root.join("Band.jpg");
        write_pattern_image(&cover, "orange");
        write_pattern_image(&band, "green");
        let scanned = scan_artwork_sources(&root, &[], None, None);
        let cover_entry = scanned
            .iter()
            .find(|(_, relative, _)| relative.file_name().is_some_and(|name| name == "Cover.jpg"))
            .cloned()
            .expect("cover entry");
        let band_entry = scanned
            .iter()
            .find(|(_, relative, _)| relative.file_name().is_some_and(|name| name == "Band.jpg"))
            .cloned()
            .expect("band entry");
        let old_handle = std::fs::File::open(&cover).expect("hold old inode");
        std::fs::remove_file(&cover).expect("remove cover");
        write_pattern_image(&cover, "blue");
        let classification = artwork_classification::classify(
            Path::new("Cover.jpg"),
            Some("Artist"),
            Some("Release"),
        );
        let changed = prepare_candidate(
            &cover_entry.0,
            &cover_entry.1,
            &classification,
            cover_entry.2,
            1,
            1,
        )
        .await;
        assert!(
            matches!(changed, Scanned::Transient),
            "a replaced file must be a transient local outcome, not published"
        );
        let band_classification = artwork_classification::classify(
            Path::new("Band.jpg"),
            Some("Artist"),
            Some("Release"),
        );
        let stable = prepare_candidate(
            &band_entry.0,
            &band_entry.1,
            &band_classification,
            band_entry.2,
            1,
            1,
        )
        .await;
        assert!(matches!(stable, Scanned::Valid { .. }));
        drop(old_handle);
        let _ = std::fs::remove_dir_all(root);
    }

    #[tokio::test]
    async fn vanished_file_between_scan_and_read_is_transient() {
        let root = std::env::temp_dir().join(format!(
            "melodee-vanished-l132-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |duration| duration.as_nanos())
        ));
        std::fs::create_dir_all(&root).expect("root");
        let cover = root.join("Cover.jpg");
        write_pattern_image(&cover, "blue");
        let scanned = scan_artwork_sources(&root, &[], None, None);
        let entry = scanned
            .iter()
            .find(|(_, relative, _)| relative.file_name().is_some_and(|name| name == "Cover.jpg"))
            .cloned()
            .expect("cover entry");
        std::fs::remove_file(&cover).expect("remove cover");
        let classification = artwork_classification::classify(
            Path::new("Cover.jpg"),
            Some("Artist"),
            Some("Release"),
        );
        let vanished = prepare_candidate(&entry.0, &entry.1, &classification, entry.2, 1, 1).await;
        assert!(
            matches!(vanished, Scanned::Transient),
            "a vanished file must be a transient local outcome"
        );
        let _ = std::fs::remove_dir_all(root);
    }
}
