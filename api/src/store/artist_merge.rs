//! Administrative Artist merge (ADR-0074).
//!
//! One transaction moves a source Artist's Releases, Tracks, credits, aliases,
//! external identifiers, artwork, listener state and relationships into a target
//! Artist, records a bounded mapping report, and hard-deletes the source. The
//! merge is one-way: the report is evidence, not a split journal.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use melodee_domain::public_id::{PublicId, kind};
use melodee_domain::reporting::Timestamp;
use melodee_domain::text::search_key;
use serde::{Deserialize, Serialize};
use sqlx::types::Uuid;
use sqlx::{PgPool, Postgres, Transaction};

use super::ingest::TrackAssetQuality;
use super::{StoreError, correction, deletion, operations};

/// Maximum live Releases loaded for either side of one merge.
pub const MAX_MERGE_RELEASES: usize = 2_000;

/// One Artist identity in a merge preview or report.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArtistMergeArtist {
    /// Artist public id.
    pub id: String,
    /// Display name.
    pub name: String,
    /// Artist kind.
    pub kind: String,
    /// Live Release count.
    pub release_count: i64,
    /// Track credit count.
    pub track_credit_count: i64,
}

/// One Release available for mapping.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArtistMergeRelease {
    /// Release public id.
    pub id: String,
    /// Release title.
    pub title: String,
    /// Original year.
    pub year: i16,
    /// `real` or `virtual`.
    pub release_kind: String,
    /// Classification.
    pub classification: String,
    /// Number of memberships.
    pub track_count: i64,
}

/// Suggested source/target Release pairing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArtistMergeSuggestion {
    /// Source Release.
    pub source_release_id: String,
    /// Suggested target Release, when exactly one title/year match exists.
    pub target_release_id: Option<String>,
}

/// Non-mutating merge preview.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArtistMergePreview {
    /// Source Artist.
    pub source: ArtistMergeArtist,
    /// Target Artist.
    pub target: ArtistMergeArtist,
    /// Source Releases, ordered by year/title/id.
    pub source_releases: Vec<ArtistMergeRelease>,
    /// Target Releases, ordered by year/title/id.
    pub target_releases: Vec<ArtistMergeRelease>,
    /// Suggested pairings by canonical title key + original year.
    pub suggestions: Vec<ArtistMergeSuggestion>,
}

/// One explicit source Release mapping.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleaseMappingInput {
    /// Source Release.
    pub source_release_id: PublicId<kind::Release>,
    /// Target Release, or `None` to move the source Release under the target Artist.
    pub target_release_id: Option<PublicId<kind::Release>>,
}

/// Merge request.
#[derive(Debug, Clone)]
pub struct ArtistMergeRequest<'a> {
    /// Source Artist.
    pub source: PublicId<kind::Artist>,
    /// Target Artist.
    pub target: PublicId<kind::Artist>,
    /// Administrator actor.
    pub actor: &'a str,
    /// Audit reason.
    pub reason: &'a str,
    /// Explicit mapping for every live source Release.
    pub mappings: &'a [ReleaseMappingInput],
}

/// One Release mapping result.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReleaseMergeReport {
    /// Source Release public id.
    pub source_release_id: String,
    /// Source Release title snapshot.
    pub source_title: String,
    /// Target Release public id, when merged.
    pub target_release_id: Option<String>,
    /// Target Release title snapshot, when merged.
    pub target_title: Option<String>,
    /// `merge` or `move`.
    pub mode: String,
    /// Memberships moved into a free position.
    pub tracks_moved: i64,
    /// Same-title/same-position Tracks consolidated.
    pub tracks_merged: i64,
    /// Different-title conflicts appended as additions.
    pub tracks_appended: i64,
    /// Duplicate memberships of the same Track removed with the source Release.
    pub tracks_deduplicated: i64,
}

/// Aggregate merge counts.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArtistMergeCounts {
    /// Releases merged into a target Release.
    pub releases_merged: i64,
    /// Releases moved under the target Artist.
    pub releases_moved: i64,
    /// Memberships moved to a free position.
    pub tracks_moved: i64,
    /// Tracks consolidated by identity.
    pub tracks_merged: i64,
    /// Tracks appended as additions.
    pub tracks_appended: i64,
    /// Duplicate memberships removed.
    pub tracks_deduplicated: i64,
    /// Release credits moved.
    pub release_credits_moved: i64,
    /// Track credits rewritten.
    pub track_credits_rewritten: i64,
    /// Aliases moved.
    pub aliases_moved: i64,
    /// External identifiers moved.
    pub external_ids_moved: i64,
    /// Artist favorites moved.
    pub favorites_moved: i64,
    /// Artist ratings moved.
    pub ratings_moved: i64,
    /// Artist dislikes moved.
    pub dislikes_moved: i64,
    /// Artist pins moved.
    pub pins_moved: i64,
    /// Artist relationships moved or retargeted.
    pub relationships_moved: i64,
    /// Duplicate relationships removed in favor of the target.
    pub relationships_deduplicated: i64,
    /// Artwork revisions moved.
    pub artwork_moved: i64,
    /// Public shares retargeted.
    pub shares_moved: i64,
    /// Field locks moved.
    pub field_locks_moved: i64,
    /// Playlist concert Artist references retargeted.
    pub playlist_concerts_moved: i64,
    /// User-state references retargeted.
    pub user_state_references_moved: i64,
}

/// Saved merge report metadata.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArtistMergeReportMeta {
    /// Report public id.
    pub id: String,
    /// Source Artist public id snapshot.
    pub source_artist_id: String,
    /// Source display name snapshot.
    pub source_artist_name: String,
    /// Target Artist public id.
    pub target_artist_id: String,
    /// Target display name snapshot.
    pub target_artist_name: String,
    /// Administrator actor.
    pub actor: String,
    /// Reason.
    pub reason: String,
    /// Merge instant epoch milliseconds.
    pub merged_at_millis: i64,
    /// Aggregate counts.
    pub counts: ArtistMergeCounts,
}

/// Full saved merge report.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArtistMergeReport {
    #[serde(flatten)]
    /// Report metadata and counts.
    pub meta: ArtistMergeReportMeta,
    /// Release mappings.
    pub release_mappings: Vec<ReleaseMergeReport>,
}

/// Merge outcome including the report and storage cleanup work.
#[derive(Debug)]
pub struct ArtistMergeOutcome {
    /// Saved report.
    pub report: ArtistMergeReport,
    /// Storage objects that may be removed after commit.
    pub cleanup: deletion::DeletionOutcome,
}

/// Standalone request to merge one Release into another.
#[derive(Debug, Clone)]
pub struct ReleaseMergeRequest<'a> {
    /// Source Release.
    pub source: PublicId<kind::Release>,
    /// Surviving target Release.
    pub target: PublicId<kind::Release>,
    /// Administrator actor.
    pub actor: &'a str,
    /// Audit reason. Callers may supply a generated reason when none was entered.
    pub reason: &'a str,
    /// Fingerprint of the preview the operator confirmed.
    pub preview_fingerprint: &'a str,
}

/// Counts saved with a standalone Release merge report.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReleaseMergeCounts {
    /// Memberships moved at a free position.
    pub tracks_moved: i64,
    /// Same-title/same-position Tracks consolidated.
    pub tracks_merged: i64,
    /// Different-title conflicts appended.
    pub tracks_appended: i64,
    /// Duplicate memberships removed.
    pub tracks_deduplicated: i64,
}

/// One source membership snapshot saved with a Release merge report.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReleaseMergeTrackSnapshot {
    /// Source membership public id.
    pub membership_id: String,
    /// Disc number.
    pub disc_number: i16,
    /// Position.
    pub position: i16,
    /// Whether the membership was an addition.
    pub is_addition: bool,
    /// Contextual display title.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub display_title: Option<String>,
    /// Canonical Track public id.
    pub track_id: String,
    /// Canonical Track title.
    pub track_title: String,
}

/// Saved standalone Release merge report metadata.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReleaseMergeReportMeta {
    /// Report public id.
    pub id: String,
    /// Source Release public id.
    pub source_release_id: String,
    /// Source Release title snapshot.
    pub source_title: String,
    /// Target Release public id.
    pub target_release_id: String,
    /// Target Release title snapshot.
    pub target_title: String,
    /// Administrator actor.
    pub actor: String,
    /// Audit reason, including a generated reason when omitted.
    pub reason: String,
    /// Merge instant epoch milliseconds.
    pub merged_at_millis: i64,
    /// Aggregate counts.
    pub counts: ReleaseMergeCounts,
}

/// Full saved standalone Release merge report.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StandaloneReleaseMergeReport {
    #[serde(flatten)]
    /// Report metadata.
    pub meta: ReleaseMergeReportMeta,
    /// Source Track membership snapshot.
    pub source_tracks: Vec<ReleaseMergeTrackSnapshot>,
}

/// Outcome of a standalone Release merge.
#[derive(Debug)]
pub struct ReleaseMergeOutcome {
    /// What happened to the source memberships.
    pub report: ReleaseMergeReport,
    /// Target Release public id.
    pub target_release_id: String,
    /// Target Release title snapshot.
    pub target_release_title: String,
    /// Target Release revision after the merge.
    pub target_revision: i64,
    /// Saved report public id.
    pub report_id: String,
    /// Storage cleanup that may run after commit.
    pub cleanup: deletion::DeletionOutcome,
}

#[derive(Debug, Clone)]
struct ArtistRow {
    id: i64,
    public_id: Uuid,
    display_name: String,
    kind: String,
    system_key: bool,
    retired: bool,
    redirected: bool,
    release_count: i64,
    track_credit_count: i64,
}

#[derive(Debug, Clone)]
struct ReleaseRow {
    id: i64,
    public_id: Uuid,
    title: String,
    canonical_title_key: String,
    year: i16,
    release_kind: String,
    classification: String,
    track_count: i64,
}

#[derive(Debug, Clone)]
struct MembershipRow {
    id: i64,
    track_id: i64,
    track_public: Uuid,
    canonical_title_key: String,
    disc: i16,
    position: i16,
}

#[derive(Debug, Clone)]
struct PositionMember {
    track_id: i64,
    track_public: Uuid,
    canonical_title_key: String,
    quality: (u8, u32, u32),
}

fn millis(at: Timestamp) -> i64 {
    i64::try_from(at.as_millis()).unwrap_or(i64::MAX)
}

#[allow(clippy::type_complexity)]
async fn load_artist(
    pool: &PgPool,
    public_id: PublicId<kind::Artist>,
) -> Result<Option<ArtistRow>, StoreError> {
    let row: Option<(i64, Uuid, String, String, bool, bool, bool, i64, i64)> = sqlx::query_as(
        "SELECT a.id, a.public_id, a.display_name, a.kind, \
                    a.system_key IS NOT NULL, a.retired_at IS NOT NULL, \
                    EXISTS (SELECT 1 FROM artist_redirect r WHERE r.from_artist_id = a.id), \
                    (SELECT count(*)::bigint FROM release r \
                     WHERE r.main_artist_id = a.id AND r.retired_at IS NULL), \
                    (SELECT count(*)::bigint FROM track_artist_credit c WHERE c.artist_id = a.id) \
             FROM artist a WHERE a.public_id = $1",
    )
    .bind(public_id.as_uuid())
    .fetch_optional(pool)
    .await?;
    Ok(row.map(
        |(
            id,
            public_id,
            display_name,
            kind,
            system_key,
            retired,
            redirected,
            release_count,
            track_credit_count,
        )| ArtistRow {
            id,
            public_id,
            display_name,
            kind,
            system_key,
            retired,
            redirected,
            release_count,
            track_credit_count,
        },
    ))
}

#[allow(clippy::type_complexity)]
async fn load_releases(pool: &PgPool, artist_id: i64) -> Result<Vec<ReleaseRow>, StoreError> {
    let rows: Vec<(i64, Uuid, String, String, i16, String, String, i64)> = sqlx::query_as(
        "SELECT r.id, r.public_id, r.title, r.canonical_title_key, r.original_year, \
                r.release_kind, r.classification, \
                (SELECT count(*)::bigint FROM release_membership m WHERE m.release_id = r.id) \
         FROM release r \
         WHERE r.main_artist_id = $1 AND r.retired_at IS NULL \
         ORDER BY r.original_year, r.canonical_title_key, r.id",
    )
    .bind(artist_id)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(
            |(
                id,
                public_id,
                title,
                canonical_title_key,
                year,
                release_kind,
                classification,
                track_count,
            )| ReleaseRow {
                id,
                public_id,
                title,
                canonical_title_key,
                year,
                release_kind,
                classification,
                track_count,
            },
        )
        .collect())
}

#[allow(clippy::type_complexity)]
async fn load_artist_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    public_id: PublicId<kind::Artist>,
) -> Result<Option<ArtistRow>, StoreError> {
    let row: Option<(i64, Uuid, String, String, bool, bool, bool, i64, i64)> = sqlx::query_as(
        "SELECT a.id, a.public_id, a.display_name, a.kind, \
                    a.system_key IS NOT NULL, a.retired_at IS NOT NULL, \
                    EXISTS (SELECT 1 FROM artist_redirect r WHERE r.from_artist_id = a.id), \
                    (SELECT count(*)::bigint FROM release r \
                     WHERE r.main_artist_id = a.id AND r.retired_at IS NULL), \
                    (SELECT count(*)::bigint FROM track_artist_credit c WHERE c.artist_id = a.id) \
             FROM artist a WHERE a.public_id = $1 FOR UPDATE",
    )
    .bind(public_id.as_uuid())
    .fetch_optional(&mut **tx)
    .await?;
    Ok(row.map(
        |(
            id,
            public_id,
            display_name,
            kind,
            system_key,
            retired,
            redirected,
            release_count,
            track_credit_count,
        )| ArtistRow {
            id,
            public_id,
            display_name,
            kind,
            system_key,
            retired,
            redirected,
            release_count,
            track_credit_count,
        },
    ))
}

#[allow(clippy::type_complexity)]
async fn load_releases_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    artist_id: i64,
) -> Result<Vec<ReleaseRow>, StoreError> {
    let rows: Vec<(i64, Uuid, String, String, i16, String, String, i64)> = sqlx::query_as(
        "SELECT r.id, r.public_id, r.title, r.canonical_title_key, r.original_year, \
                r.release_kind, r.classification, \
                (SELECT count(*)::bigint FROM release_membership m WHERE m.release_id = r.id) \
         FROM release r \
         WHERE r.main_artist_id = $1 AND r.retired_at IS NULL \
         ORDER BY r.original_year, r.canonical_title_key, r.id FOR UPDATE",
    )
    .bind(artist_id)
    .fetch_all(&mut **tx)
    .await?;
    Ok(rows
        .into_iter()
        .map(
            |(
                id,
                public_id,
                title,
                canonical_title_key,
                year,
                release_kind,
                classification,
                track_count,
            )| ReleaseRow {
                id,
                public_id,
                title,
                canonical_title_key,
                year,
                release_kind,
                classification,
                track_count,
            },
        )
        .collect())
}

fn artist_dto(row: &ArtistRow) -> ArtistMergeArtist {
    ArtistMergeArtist {
        id: PublicId::<kind::Artist>::from_uuid(row.public_id).to_hyphenated(),
        name: row.display_name.clone(),
        kind: row.kind.clone(),
        release_count: row.release_count,
        track_credit_count: row.track_credit_count,
    }
}

fn release_dto(row: &ReleaseRow) -> ArtistMergeRelease {
    ArtistMergeRelease {
        id: PublicId::<kind::Release>::from_uuid(row.public_id).to_hyphenated(),
        title: row.title.clone(),
        year: row.year,
        release_kind: row.release_kind.clone(),
        classification: row.classification.clone(),
        track_count: row.track_count,
    }
}

fn validate_pair(source: &ArtistRow, target: &ArtistRow) -> Result<(), StoreError> {
    if source.id == target.id {
        return Err(StoreError::InvalidInput(
            "an Artist cannot be merged into itself".to_owned(),
        ));
    }
    for artist in [source, target] {
        if artist.system_key {
            return Err(StoreError::ReservedArtistProtected);
        }
        if artist.retired {
            return Err(StoreError::InvalidInput(
                "a retired Artist cannot participate in a merge".to_owned(),
            ));
        }
        if artist.redirected {
            return Err(StoreError::InvalidInput(
                "the Artist already redirects to another identity".to_owned(),
            ));
        }
    }
    Ok(())
}

/// Build a non-mutating preview for one source/target pair.
///
/// # Errors
/// Returns [`StoreError::NotFound`] for an unknown Artist and
/// [`StoreError::InvalidInput`] for an ineligible pair or an over-limit Artist.
pub async fn preview(
    pool: &PgPool,
    source: PublicId<kind::Artist>,
    target: PublicId<kind::Artist>,
) -> Result<ArtistMergePreview, StoreError> {
    let source_row = load_artist(pool, source)
        .await?
        .ok_or(StoreError::NotFound)?;
    let target_row = load_artist(pool, target)
        .await?
        .ok_or(StoreError::NotFound)?;
    validate_pair(&source_row, &target_row)?;
    let source_releases = load_releases(pool, source_row.id).await?;
    let target_releases = load_releases(pool, target_row.id).await?;
    if source_releases.len() > MAX_MERGE_RELEASES || target_releases.len() > MAX_MERGE_RELEASES {
        return Err(StoreError::InvalidInput(format!(
            "an Artist with more than {MAX_MERGE_RELEASES} live Releases cannot be merged here"
        )));
    }

    let mut target_by_key: HashMap<(String, i16), Vec<Uuid>> = HashMap::new();
    for release in &target_releases {
        target_by_key
            .entry((release.canonical_title_key.clone(), release.year))
            .or_default()
            .push(release.public_id);
    }
    let suggestions = source_releases
        .iter()
        .map(|release| {
            let matches = target_by_key
                .get(&(release.canonical_title_key.clone(), release.year))
                .map_or(&[][..], Vec::as_slice);
            ArtistMergeSuggestion {
                source_release_id: PublicId::<kind::Release>::from_uuid(release.public_id)
                    .to_hyphenated(),
                target_release_id: (matches.len() == 1)
                    .then(|| PublicId::<kind::Release>::from_uuid(matches[0]).to_hyphenated()),
            }
        })
        .collect();

    Ok(ArtistMergePreview {
        source: artist_dto(&source_row),
        target: artist_dto(&target_row),
        source_releases: source_releases.iter().map(release_dto).collect(),
        target_releases: target_releases.iter().map(release_dto).collect(),
        suggestions,
    })
}

#[allow(clippy::type_complexity)]
async fn track_quality_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    track_id: i64,
) -> Result<Option<TrackAssetQuality>, StoreError> {
    let row: Option<(
        i64,
        Option<String>,
        Option<String>,
        Option<i32>,
        Option<i32>,
    )> = sqlx::query_as(
        "SELECT a.id, a.media_format, a.source_lineage, a.bitrate_kbps, a.sample_rate_hz \
             FROM track t JOIN media_asset a ON a.id = t.preferred_asset_id \
             WHERE t.id = $1",
    )
    .bind(track_id)
    .fetch_optional(&mut **tx)
    .await?;
    row.map(|(asset_id, format, lineage, bitrate, rate)| {
        Ok(TrackAssetQuality {
            asset_id: melodee_domain::ids::MediaAssetId::new(asset_id)
                .map_err(|error| StoreError::InvalidInput(error.to_string()))?,
            media_format: format.unwrap_or_default(),
            source_lineage: lineage,
            bitrate_kbps: bitrate.unwrap_or(0),
            sample_rate_hz: rate.unwrap_or(0),
        })
    })
    .transpose()
}

async fn quality_of(tx: &mut Transaction<'_, Postgres>, track_id: i64) -> (u8, u32, u32) {
    match track_quality_in_tx(tx, track_id).await {
        Ok(Some(asset)) => crate::ingest::pipeline::incumbent_quality(&asset),
        _ => (0, 0, 0),
    }
}

#[allow(clippy::type_complexity)]
async fn load_memberships(
    tx: &mut Transaction<'_, Postgres>,
    release_id: i64,
) -> Result<Vec<MembershipRow>, StoreError> {
    let rows: Vec<(i64, i64, Uuid, String, i16, i16)> = sqlx::query_as(
        "SELECT m.id, m.track_id, t.public_id, \
                melodee_canonical_track_key(t.title_key), m.disc_number, m.position \
         FROM release_membership m JOIN track t ON t.id = m.track_id \
         WHERE m.release_id = $1 ORDER BY m.disc_number, m.position, m.id",
    )
    .bind(release_id)
    .fetch_all(&mut **tx)
    .await?;
    Ok(rows
        .into_iter()
        .map(
            |(id, track_id, track_public, canonical_title_key, disc, position)| MembershipRow {
                id,
                track_id,
                track_public,
                canonical_title_key,
                disc,
                position,
            },
        )
        .collect())
}

async fn load_position_map(
    tx: &mut Transaction<'_, Postgres>,
    release_id: i64,
) -> Result<BTreeMap<(i16, i16), PositionMember>, StoreError> {
    let members = load_memberships(tx, release_id).await?;
    let mut map = BTreeMap::new();
    for member in members {
        map.insert(
            (member.disc, member.position),
            PositionMember {
                track_id: member.track_id,
                track_public: member.track_public,
                canonical_title_key: member.canonical_title_key,
                quality: quality_of(tx, member.track_id).await,
            },
        );
    }
    Ok(map)
}

async fn next_position(
    tx: &mut Transaction<'_, Postgres>,
    release_id: i64,
    disc: i16,
) -> Result<i16, StoreError> {
    let max: Option<i16> = sqlx::query_scalar(
        "SELECT max(position) FROM release_membership WHERE release_id = $1 AND disc_number = $2",
    )
    .bind(release_id)
    .bind(disc)
    .fetch_one(&mut **tx)
    .await?;
    let next = max.unwrap_or(0).saturating_add(1);
    if next > 5000 {
        return Err(StoreError::InvalidInput(format!(
            "release disc {disc} is full; no addition position is available"
        )));
    }
    Ok(next)
}

async fn target_has_primary_artwork(
    tx: &mut Transaction<'_, Postgres>,
    owner_kind: &str,
    owner_public: Uuid,
) -> Result<bool, StoreError> {
    let exists: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM artwork \
         WHERE owner_kind = $1 AND owner_public_id = $2 \
           AND role = 'primary' AND retired_at IS NULL)",
    )
    .bind(owner_kind)
    .bind(owner_public)
    .fetch_one(&mut **tx)
    .await?;
    Ok(exists)
}

async fn move_artwork(
    tx: &mut Transaction<'_, Postgres>,
    owner_kind: &str,
    source_public: Uuid,
    target_public: Uuid,
    counts: &mut ArtistMergeCounts,
) -> Result<(), StoreError> {
    let rows: Vec<(i64, String)> = sqlx::query_as(
        "SELECT id, role FROM artwork \
         WHERE owner_kind = $1 AND owner_public_id = $2 AND retired_at IS NULL \
         ORDER BY (role = 'primary') DESC, id",
    )
    .bind(owner_kind)
    .bind(source_public)
    .fetch_all(&mut **tx)
    .await?;
    if rows.is_empty() {
        return Ok(());
    }
    let mut target_primary = target_has_primary_artwork(tx, owner_kind, target_public).await?;
    // Every owner/revision pair is unique, so moved artwork receives a fresh
    // revision on the target instead of colliding with the target's revision 1.
    let mut next_revision: i32 = sqlx::query_scalar(
        "SELECT COALESCE(max(revision), 0) + 1 FROM artwork \
         WHERE owner_kind = $1 AND owner_public_id = $2",
    )
    .bind(owner_kind)
    .bind(target_public)
    .fetch_one(&mut **tx)
    .await?;
    for (id, role) in rows {
        let keep_primary = role == "primary" && !target_primary;
        let statement = if keep_primary {
            "UPDATE artwork SET owner_public_id = $1, revision = $2 WHERE id = $3"
        } else {
            "UPDATE artwork SET owner_public_id = $1, revision = $2, role = 'additional' \
             WHERE id = $3"
        };
        sqlx::query(statement)
            .bind(target_public)
            .bind(next_revision)
            .bind(id)
            .execute(&mut **tx)
            .await?;
        if keep_primary {
            target_primary = true;
        }
        next_revision = next_revision.saturating_add(1);
        counts.artwork_moved = counts.artwork_moved.saturating_add(1);
    }
    Ok(())
}

async fn move_release_credits(
    tx: &mut Transaction<'_, Postgres>,
    source_release: i64,
    target_release: i64,
    source_artist: i64,
    target_artist: i64,
    counts: &mut ArtistMergeCounts,
) -> Result<(), StoreError> {
    let rows: Vec<(i64, i64, String, i16)> = sqlx::query_as(
        "SELECT id, artist_id, role, position FROM release_credit \
         WHERE release_id = $1 ORDER BY position, id",
    )
    .bind(source_release)
    .fetch_all(&mut **tx)
    .await?;
    for (id, artist_id, role, position) in rows {
        let new_artist = if artist_id == source_artist {
            target_artist
        } else {
            artist_id
        };
        let exists: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM release_credit \
             WHERE release_id = $1 AND role = $2 AND artist_id = $3)",
        )
        .bind(target_release)
        .bind(&role)
        .bind(new_artist)
        .fetch_one(&mut **tx)
        .await?;
        if exists {
            continue;
        }
        let occupied: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM release_credit \
             WHERE release_id = $1 AND role = $2 AND position = $3)",
        )
        .bind(target_release)
        .bind(&role)
        .bind(position)
        .fetch_one(&mut **tx)
        .await?;
        let new_position = if occupied {
            let max: Option<i16> = sqlx::query_scalar(
                "SELECT max(position) FROM release_credit WHERE release_id = $1 AND role = $2",
            )
            .bind(target_release)
            .bind(&role)
            .fetch_one(&mut **tx)
            .await?;
            let next = max.unwrap_or(0).saturating_add(1);
            if next > 1000 {
                return Err(StoreError::InvalidInput(
                    "release credit position space is full".to_owned(),
                ));
            }
            next
        } else {
            position
        };
        sqlx::query(
            "UPDATE release_credit SET release_id = $1, artist_id = $2, position = $3 WHERE id = $4",
        )
        .bind(target_release)
        .bind(new_artist)
        .bind(new_position)
        .bind(id)
        .execute(&mut **tx)
        .await?;
        counts.release_credits_moved = counts.release_credits_moved.saturating_add(1);
    }
    Ok(())
}

/// Move alternate names to the surviving Release; the target wins duplicates.
async fn move_release_aliases(
    tx: &mut Transaction<'_, Postgres>,
    source_release: i64,
    target_release: i64,
) -> Result<(), StoreError> {
    sqlx::query(
        "DELETE FROM release_alias source \
         WHERE source.release_id = $1 \
           AND EXISTS (SELECT 1 FROM release_alias target \
                       WHERE target.release_id = $2 \
                         AND target.name_key = source.name_key \
                         AND target.scope = source.scope)",
    )
    .bind(source_release)
    .bind(target_release)
    .execute(&mut **tx)
    .await?;
    sqlx::query("UPDATE release_alias SET release_id = $1 WHERE release_id = $2")
        .bind(target_release)
        .bind(source_release)
        .execute(&mut **tx)
        .await?;
    Ok(())
}

#[allow(clippy::too_many_lines)] // one state-transfer sequence for a merged Release
async fn move_release_state(
    tx: &mut Transaction<'_, Postgres>,
    source_release: i64,
    target_release: i64,
    source_public: Uuid,
    target_public: Uuid,
    counts: &mut ArtistMergeCounts,
) -> Result<(), StoreError> {
    move_release_aliases(tx, source_release, target_release).await?;

    // Release field locks: target wins an active lock on the same field.
    let locks: Vec<(i64, String)> =
        sqlx::query_as("SELECT id, field FROM release_field_lock WHERE release_id = $1")
            .bind(source_release)
            .fetch_all(&mut **tx)
            .await?;
    for (id, field) in locks {
        let active_target: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM release_field_lock \
             WHERE release_id = $1 AND field = $2 AND released_at IS NULL)",
        )
        .bind(target_release)
        .bind(&field)
        .fetch_one(&mut **tx)
        .await?;
        if active_target {
            continue;
        }
        sqlx::query("UPDATE release_field_lock SET release_id = $1 WHERE id = $2")
            .bind(target_release)
            .bind(id)
            .execute(&mut **tx)
            .await?;
        counts.field_locks_moved = counts.field_locks_moved.saturating_add(1);
    }

    // Listener state: target wins an existing target row.
    let moved = sqlx::query(
        "INSERT INTO release_favorite (account_id, release_id, favorited_at, source) \
         SELECT account_id, $1, favorited_at, source FROM release_favorite WHERE release_id = $2 \
         ON CONFLICT (account_id, release_id) DO NOTHING",
    )
    .bind(target_release)
    .bind(source_release)
    .execute(&mut **tx)
    .await?
    .rows_affected();
    counts.favorites_moved = counts.favorites_moved.saturating_add(moved.cast_signed());
    let moved = sqlx::query(
        "INSERT INTO release_rating (account_id, release_id, rating, rated_at, source) \
         SELECT account_id, $1, rating, rated_at, source FROM release_rating WHERE release_id = $2 \
         ON CONFLICT (account_id, release_id) DO NOTHING",
    )
    .bind(target_release)
    .bind(source_release)
    .execute(&mut **tx)
    .await?
    .rows_affected();
    counts.ratings_moved = counts.ratings_moved.saturating_add(moved.cast_signed());
    let moved = sqlx::query(
        "INSERT INTO release_dislike (account_id, release_id, disliked_at, source) \
         SELECT account_id, $1, disliked_at, source FROM release_dislike WHERE release_id = $2 \
         ON CONFLICT (account_id, release_id) DO NOTHING",
    )
    .bind(target_release)
    .bind(source_release)
    .execute(&mut **tx)
    .await?
    .rows_affected();
    counts.dislikes_moved = counts.dislikes_moved.saturating_add(moved.cast_signed());
    let moved = sqlx::query(
        "INSERT INTO release_pin (account_id, release_id, pinned_at, sort_order, source) \
         SELECT account_id, $1, pinned_at, sort_order, source FROM release_pin WHERE release_id = $2 \
         ON CONFLICT (account_id, release_id) DO NOTHING",
    )
    .bind(target_release)
    .bind(source_release)
    .execute(&mut **tx)
    .await?
    .rows_affected();
    counts.pins_moved = counts.pins_moved.saturating_add(moved.cast_signed());

    // Shares remain usable by pointing at the surviving Release.
    let shares = sqlx::query(
        "UPDATE public_share SET target_public_id = $1 \
         WHERE target_kind = 'release' AND target_public_id = $2",
    )
    .bind(target_public)
    .bind(source_public)
    .execute(&mut **tx)
    .await?
    .rows_affected();
    counts.shares_moved = counts.shares_moved.saturating_add(shares.cast_signed());

    // User-state references follow the surviving Release.
    let imports = sqlx::query(
        "UPDATE user_state_import_item SET target_release_id = $1 WHERE target_release_id = $2",
    )
    .bind(target_release)
    .bind(source_release)
    .execute(&mut **tx)
    .await?
    .rows_affected();
    let unresolved = sqlx::query(
        "UPDATE user_state_unresolved SET resolved_release_id = $1 WHERE resolved_release_id = $2",
    )
    .bind(target_release)
    .bind(source_release)
    .execute(&mut **tx)
    .await?
    .rows_affected();
    counts.user_state_references_moved = counts
        .user_state_references_moved
        .saturating_add((imports + unresolved).cast_signed());
    Ok(())
}

#[allow(clippy::too_many_lines)] // one Release merge boundary
async fn repoint_curation_release_links(
    tx: &mut Transaction<'_, Postgres>,
    source: &ReleaseRow,
    target: &ReleaseRow,
) -> Result<(), StoreError> {
    sqlx::query(
        "UPDATE curation_catalog_link          SET release_id = $1, last_release_public_id = $2, updated_at = now()          WHERE release_id = $3",
    )
    .bind(target.id)
    .bind(target.public_id)
    .bind(source.id)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

#[allow(clippy::too_many_lines)]
async fn merge_release_into(
    tx: &mut Transaction<'_, Postgres>,
    source: &ReleaseRow,
    target: &ReleaseRow,
    actor: &str,
    reason: &str,
    counts: &mut ArtistMergeCounts,
) -> Result<ReleaseMergeReport, StoreError> {
    let mut source_memberships = load_memberships(tx, source.id).await?;
    let mut by_position = load_position_map(tx, target.id).await?;

    let mut report = ReleaseMergeReport {
        source_release_id: PublicId::<kind::Release>::from_uuid(source.public_id).to_hyphenated(),
        source_title: source.title.clone(),
        target_release_id: Some(
            PublicId::<kind::Release>::from_uuid(target.public_id).to_hyphenated(),
        ),
        target_title: Some(target.title.clone()),
        mode: "merge".to_owned(),
        tracks_moved: 0,
        tracks_merged: 0,
        tracks_appended: 0,
        tracks_deduplicated: 0,
    };

    for index in 0..source_memberships.len() {
        let membership = source_memberships[index].clone();
        let key = (membership.disc, membership.position);
        if let Some(existing) = by_position.get(&key).cloned() {
            if existing.canonical_title_key == membership.canonical_title_key {
                if existing.track_id == membership.track_id {
                    // The same Track already occupies the target position; the
                    // duplicate source Release membership is removed.
                    sqlx::query("DELETE FROM release_membership WHERE id = $1")
                        .bind(membership.id)
                        .execute(&mut **tx)
                        .await?;
                    report.tracks_deduplicated = report.tracks_deduplicated.saturating_add(1);
                    continue;
                }
                let source_quality = quality_of(tx, membership.track_id).await;
                if source_quality > existing.quality {
                    // Source wins: merge the target Track into the source Track,
                    // which moves the target membership to the source Track.
                    correction::merge_tracks_in_tx(
                        tx,
                        PublicId::<kind::Track>::from_uuid(existing.track_public),
                        PublicId::<kind::Track>::from_uuid(membership.track_public),
                        actor,
                        reason,
                    )
                    .await?;
                    by_position = load_position_map(tx, target.id).await?;
                } else {
                    // Target wins on a tie and on better quality; merge the losing
                    // source Track into the target Track.
                    correction::merge_tracks_in_tx(
                        tx,
                        PublicId::<kind::Track>::from_uuid(membership.track_public),
                        PublicId::<kind::Track>::from_uuid(existing.track_public),
                        actor,
                        reason,
                    )
                    .await?;
                    for remaining in &mut source_memberships[index + 1..] {
                        if remaining.track_id == membership.track_id {
                            remaining.track_id = existing.track_id;
                            remaining.track_public = existing.track_public;
                        }
                    }
                    by_position = load_position_map(tx, target.id).await?;
                }
                // The source Release occurrence is removed; the surviving
                // target position (or the moved target membership when the source
                // Track wins) is the only one that remains.
                sqlx::query("DELETE FROM release_membership WHERE id = $1")
                    .bind(membership.id)
                    .execute(&mut **tx)
                    .await?;
                report.tracks_merged = report.tracks_merged.saturating_add(1);
                counts.tracks_merged = counts.tracks_merged.saturating_add(1);
                continue;
            }
            // Different title at the same position: append as an addition after
            // the highest position on that disc.
            let next = next_position(tx, target.id, membership.disc).await?;
            sqlx::query(
                "UPDATE release_membership SET release_id = $1, position = $2, is_addition = TRUE \
                 WHERE id = $3",
            )
            .bind(target.id)
            .bind(next)
            .bind(membership.id)
            .execute(&mut **tx)
            .await?;
            by_position.insert(
                (membership.disc, next),
                PositionMember {
                    track_id: membership.track_id,
                    track_public: membership.track_public,
                    canonical_title_key: membership.canonical_title_key.clone(),
                    quality: quality_of(tx, membership.track_id).await,
                },
            );
            report.tracks_appended = report.tracks_appended.saturating_add(1);
            counts.tracks_appended = counts.tracks_appended.saturating_add(1);
            continue;
        }
        // Free position: keep the source position.
        sqlx::query("UPDATE release_membership SET release_id = $1 WHERE id = $2")
            .bind(target.id)
            .bind(membership.id)
            .execute(&mut **tx)
            .await?;
        by_position.insert(
            key,
            PositionMember {
                track_id: membership.track_id,
                track_public: membership.track_public,
                canonical_title_key: membership.canonical_title_key.clone(),
                quality: quality_of(tx, membership.track_id).await,
            },
        );
        report.tracks_moved = report.tracks_moved.saturating_add(1);
        counts.tracks_moved = counts.tracks_moved.saturating_add(1);
    }
    // Reload is not required; the source Release must be empty before deletion.
    let remaining: i64 =
        sqlx::query_scalar("SELECT count(*)::bigint FROM release_membership WHERE release_id = $1")
            .bind(source.id)
            .fetch_one(&mut **tx)
            .await?;
    if remaining != 0 {
        return Err(StoreError::InvalidInput(
            "source Release still has memberships after mapping".to_owned(),
        ));
    }

    Ok(report)
}

async fn move_artist_listener_state(
    tx: &mut Transaction<'_, Postgres>,
    source: i64,
    target: i64,
    counts: &mut ArtistMergeCounts,
) -> Result<(), StoreError> {
    let moved = sqlx::query(
        "INSERT INTO artist_favorite (account_id, artist_id, favorited_at, source) \
         SELECT account_id, $1, favorited_at, source FROM artist_favorite WHERE artist_id = $2 \
         ON CONFLICT (account_id, artist_id) DO NOTHING",
    )
    .bind(target)
    .bind(source)
    .execute(&mut **tx)
    .await?
    .rows_affected();
    counts.favorites_moved = counts.favorites_moved.saturating_add(moved.cast_signed());
    let moved = sqlx::query(
        "INSERT INTO artist_rating (account_id, artist_id, rating, rated_at, source) \
         SELECT account_id, $1, rating, rated_at, source FROM artist_rating WHERE artist_id = $2 \
         ON CONFLICT (account_id, artist_id) DO NOTHING",
    )
    .bind(target)
    .bind(source)
    .execute(&mut **tx)
    .await?
    .rows_affected();
    counts.ratings_moved = counts.ratings_moved.saturating_add(moved.cast_signed());
    let moved = sqlx::query(
        "INSERT INTO artist_dislike (account_id, artist_id, disliked_at, source) \
         SELECT account_id, $1, disliked_at, source FROM artist_dislike WHERE artist_id = $2 \
         ON CONFLICT (account_id, artist_id) DO NOTHING",
    )
    .bind(target)
    .bind(source)
    .execute(&mut **tx)
    .await?
    .rows_affected();
    counts.dislikes_moved = counts.dislikes_moved.saturating_add(moved.cast_signed());
    let moved = sqlx::query(
        "INSERT INTO artist_pin (account_id, artist_id, pinned_at, sort_order, source) \
         SELECT account_id, $1, pinned_at, sort_order, source FROM artist_pin WHERE artist_id = $2 \
         ON CONFLICT (account_id, artist_id) DO NOTHING",
    )
    .bind(target)
    .bind(source)
    .execute(&mut **tx)
    .await?
    .rows_affected();
    counts.pins_moved = counts.pins_moved.saturating_add(moved.cast_signed());
    Ok(())
}

#[allow(clippy::type_complexity)]
async fn move_artist_relationships(
    tx: &mut Transaction<'_, Postgres>,
    source: i64,
    target: i64,
    counts: &mut ArtistMergeCounts,
) -> Result<(), StoreError> {
    let rows: Vec<(
        i64,
        i64,
        i64,
        String,
        Option<i16>,
        Option<i16>,
        Option<i16>,
        Option<i16>,
        Option<i16>,
        Option<i16>,
    )> = sqlx::query_as(
        "SELECT id, source_artist_id, target_artist_id, relationship_type, \
                start_year, start_month, start_day, end_year, end_month, end_day \
         FROM artist_relationship \
         WHERE source_artist_id = $1 OR target_artist_id = $1 \
         ORDER BY id",
    )
    .bind(source)
    .fetch_all(&mut **tx)
    .await?;
    for (id, source_artist, target_artist, relationship_type, sy, sm, sd, ey, em, ed) in rows {
        let mut new_source = if source_artist == source {
            target
        } else {
            source_artist
        };
        let mut new_target = if target_artist == source {
            target
        } else {
            target_artist
        };
        if new_source == new_target {
            sqlx::query("DELETE FROM artist_relationship WHERE id = $1")
                .bind(id)
                .execute(&mut **tx)
                .await?;
            counts.relationships_deduplicated = counts.relationships_deduplicated.saturating_add(1);
            continue;
        }
        if relationship_type == "collaborates_with" && new_source > new_target {
            std::mem::swap(&mut new_source, &mut new_target);
        }
        let duplicate: Option<(i64,)> = sqlx::query_as(
            "SELECT id FROM artist_relationship \
             WHERE id <> $1 AND source_artist_id = $2 AND target_artist_id = $3 \
               AND relationship_type = $4 \
               AND start_year IS NOT DISTINCT FROM $5 AND start_month IS NOT DISTINCT FROM $6 \
               AND start_day IS NOT DISTINCT FROM $7 AND end_year IS NOT DISTINCT FROM $8 \
               AND end_month IS NOT DISTINCT FROM $9 AND end_day IS NOT DISTINCT FROM $10 \
             LIMIT 1",
        )
        .bind(id)
        .bind(new_source)
        .bind(new_target)
        .bind(&relationship_type)
        .bind(sy)
        .bind(sm)
        .bind(sd)
        .bind(ey)
        .bind(em)
        .bind(ed)
        .fetch_optional(&mut **tx)
        .await?;
        if let Some((duplicate_id,)) = duplicate {
            sqlx::query(
                "UPDATE artist_relationship_evidence SET relationship_id = $1 \
                 WHERE relationship_id = $2",
            )
            .bind(duplicate_id)
            .bind(id)
            .execute(&mut **tx)
            .await?;
            sqlx::query("DELETE FROM artist_relationship WHERE id = $1")
                .bind(id)
                .execute(&mut **tx)
                .await?;
            counts.relationships_deduplicated = counts.relationships_deduplicated.saturating_add(1);
        } else {
            sqlx::query(
                "UPDATE artist_relationship SET source_artist_id = $1, target_artist_id = $2, \
                 updated_at = now() WHERE id = $3",
            )
            .bind(new_source)
            .bind(new_target)
            .bind(id)
            .execute(&mut **tx)
            .await?;
            counts.relationships_moved = counts.relationships_moved.saturating_add(1);
        }
    }
    Ok(())
}

#[allow(clippy::too_many_lines)] // one Artist reference transfer boundary
async fn move_artist_references(
    tx: &mut Transaction<'_, Postgres>,
    source: &ArtistRow,
    target: &ArtistRow,
    counts: &mut ArtistMergeCounts,
) -> Result<(), StoreError> {
    // Aliases: move every source alias; target wins an identical scoped alias.
    let aliases: Vec<(i64, String, String, String)> = sqlx::query_as(
        "SELECT id, name, name_key, scope FROM artist_alias WHERE artist_id = $1 ORDER BY id",
    )
    .bind(source.id)
    .fetch_all(&mut **tx)
    .await?;
    for (id, _name, name_key, scope) in aliases {
        let exists: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM artist_alias \
             WHERE artist_id = $1 AND name_key = $2 AND scope = $3)",
        )
        .bind(target.id)
        .bind(&name_key)
        .bind(&scope)
        .fetch_one(&mut **tx)
        .await?;
        if exists {
            continue;
        }
        sqlx::query("UPDATE artist_alias SET artist_id = $1 WHERE id = $2")
            .bind(target.id)
            .bind(id)
            .execute(&mut **tx)
            .await?;
        counts.aliases_moved = counts.aliases_moved.saturating_add(1);
    }
    // The source display name remains searchable under the historical scope.
    if let Some(key) = search_key(&source.display_name) {
        sqlx::query(
            "INSERT INTO artist_alias (artist_id, name, name_key, scope) \
             VALUES ($1, $2, $3, 'historical') ON CONFLICT (artist_id, name_key, scope) DO NOTHING",
        )
        .bind(target.id)
        .bind(&source.display_name)
        .bind(key.as_str())
        .execute(&mut **tx)
        .await?;
    }

    // External identifiers: move non-conflicting rows; target keeps accepted
    // identifiers for the same namespace/value.
    let identifiers: Vec<(i64, String, String, String)> = sqlx::query_as(
        "SELECT id, namespace, value, status FROM artist_external_identifier \
         WHERE artist_id = $1 ORDER BY id",
    )
    .bind(source.id)
    .fetch_all(&mut **tx)
    .await?;
    for (id, namespace, value, status) in identifiers {
        if status == "accepted" {
            let exists: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM artist_external_identifier \
                 WHERE artist_id = $1 AND namespace = $2 AND value = $3 AND status = 'accepted')",
            )
            .bind(target.id)
            .bind(&namespace)
            .bind(&value)
            .fetch_one(&mut **tx)
            .await?;
            if exists {
                continue;
            }
        }
        sqlx::query("UPDATE artist_external_identifier SET artist_id = $1 WHERE id = $2")
            .bind(target.id)
            .bind(id)
            .execute(&mut **tx)
            .await?;
        counts.external_ids_moved = counts.external_ids_moved.saturating_add(1);
    }

    // Artist field locks: target wins an active lock on the same field.
    let locks: Vec<(i64, String)> =
        sqlx::query_as("SELECT id, field FROM artist_field_lock WHERE artist_id = $1")
            .bind(source.id)
            .fetch_all(&mut **tx)
            .await?;
    for (id, field) in locks {
        let active_target: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM artist_field_lock \
             WHERE artist_id = $1 AND field = $2 AND released_at IS NULL)",
        )
        .bind(target.id)
        .bind(&field)
        .fetch_one(&mut **tx)
        .await?;
        if active_target {
            continue;
        }
        sqlx::query("UPDATE artist_field_lock SET artist_id = $1 WHERE id = $2")
            .bind(target.id)
            .bind(id)
            .execute(&mut **tx)
            .await?;
        counts.field_locks_moved = counts.field_locks_moved.saturating_add(1);
    }

    move_artist_listener_state(tx, source.id, target.id, counts).await?;
    move_artist_relationships(tx, source.id, target.id, counts).await?;
    move_artwork(tx, "artist", source.public_id, target.public_id, counts).await?;

    // Playlist concert Artist and user-state references follow the target.
    sqlx::query(
        "UPDATE curation_reference SET canonical_artist_id = $1 \
         WHERE canonical_artist_id = $2",
    )
    .bind(target.id)
    .bind(source.id)
    .execute(&mut **tx)
    .await?;
    let concerts =
        sqlx::query("UPDATE playlist SET concert_artist_id = $1 WHERE concert_artist_id = $2")
            .bind(target.id)
            .bind(source.id)
            .execute(&mut **tx)
            .await?
            .rows_affected();
    counts.playlist_concerts_moved = counts
        .playlist_concerts_moved
        .saturating_add(concerts.cast_signed());
    let imports = sqlx::query(
        "UPDATE user_state_import_item SET target_artist_id = $1 WHERE target_artist_id = $2",
    )
    .bind(target.id)
    .bind(source.id)
    .execute(&mut **tx)
    .await?
    .rows_affected();
    let unresolved = sqlx::query(
        "UPDATE user_state_unresolved SET resolved_artist_id = $1 WHERE resolved_artist_id = $2",
    )
    .bind(target.id)
    .bind(source.id)
    .execute(&mut **tx)
    .await?
    .rows_affected();
    counts.user_state_references_moved = counts
        .user_state_references_moved
        .saturating_add((imports + unresolved).cast_signed());

    // Existing redirects into the source follow the target; source redirects are
    // removed because the source is hard-deleted with no redirect.
    sqlx::query("DELETE FROM artist_redirect WHERE from_artist_id = $1")
        .bind(source.id)
        .execute(&mut **tx)
        .await?;
    let redirected =
        sqlx::query("UPDATE artist_redirect SET to_artist_id = $1 WHERE to_artist_id = $2")
            .bind(target.id)
            .bind(source.id)
            .execute(&mut **tx)
            .await?
            .rows_affected();
    counts.user_state_references_moved = counts
        .user_state_references_moved
        .saturating_add(redirected.cast_signed());
    Ok(())
}

async fn rewrite_track_credits(
    tx: &mut Transaction<'_, Postgres>,
    source: i64,
    target: i64,
    counts: &mut ArtistMergeCounts,
) -> Result<(), StoreError> {
    let rows: Vec<(i64, i64, String, i16)> = sqlx::query_as(
        "SELECT id, track_id, role, position FROM track_artist_credit \
         WHERE artist_id = $1 ORDER BY track_id, role, position, id",
    )
    .bind(source)
    .fetch_all(&mut **tx)
    .await?;
    for (id, track_id, role, position) in rows {
        let exists: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM track_artist_credit \
             WHERE track_id = $1 AND role = $2 AND artist_id = $3)",
        )
        .bind(track_id)
        .bind(&role)
        .bind(target)
        .fetch_one(&mut **tx)
        .await?;
        if exists {
            sqlx::query("DELETE FROM track_artist_credit WHERE id = $1")
                .bind(id)
                .execute(&mut **tx)
                .await?;
            continue;
        }
        let occupied: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM track_artist_credit \
             WHERE track_id = $1 AND role = $2 AND position = $3)",
        )
        .bind(track_id)
        .bind(&role)
        .bind(position)
        .fetch_one(&mut **tx)
        .await?;
        let new_position = if occupied {
            let max: Option<i16> = sqlx::query_scalar(
                "SELECT max(position) FROM track_artist_credit \
                 WHERE track_id = $1 AND role = $2",
            )
            .bind(track_id)
            .bind(&role)
            .fetch_one(&mut **tx)
            .await?;
            let next = max.unwrap_or(0).saturating_add(1);
            if next > 1000 {
                return Err(StoreError::InvalidInput(
                    "track credit position space is full".to_owned(),
                ));
            }
            next
        } else {
            position
        };
        sqlx::query("UPDATE track_artist_credit SET artist_id = $1, position = $2 WHERE id = $3")
            .bind(target)
            .bind(new_position)
            .bind(id)
            .execute(&mut **tx)
            .await?;
        counts.track_credits_rewritten = counts.track_credits_rewritten.saturating_add(1);
    }
    Ok(())
}

async fn rewrite_remaining_release_credits(
    tx: &mut Transaction<'_, Postgres>,
    source: i64,
    target: i64,
    counts: &mut ArtistMergeCounts,
) -> Result<(), StoreError> {
    let rows: Vec<(i64, i64, String, i16)> = sqlx::query_as(
        "SELECT id, release_id, role, position FROM release_credit \
         WHERE artist_id = $1 ORDER BY release_id, role, position, id",
    )
    .bind(source)
    .fetch_all(&mut **tx)
    .await?;
    for (id, release_id, role, position) in rows {
        let exists: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM release_credit \
             WHERE release_id = $1 AND role = $2 AND artist_id = $3)",
        )
        .bind(release_id)
        .bind(&role)
        .bind(target)
        .fetch_one(&mut **tx)
        .await?;
        if exists {
            sqlx::query("DELETE FROM release_credit WHERE id = $1")
                .bind(id)
                .execute(&mut **tx)
                .await?;
            continue;
        }
        let occupied: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM release_credit \
             WHERE release_id = $1 AND role = $2 AND position = $3)",
        )
        .bind(release_id)
        .bind(&role)
        .bind(position)
        .fetch_one(&mut **tx)
        .await?;
        let new_position = if occupied {
            let max: Option<i16> = sqlx::query_scalar(
                "SELECT max(position) FROM release_credit WHERE release_id = $1 AND role = $2",
            )
            .bind(release_id)
            .bind(&role)
            .fetch_one(&mut **tx)
            .await?;
            let next = max.unwrap_or(0).saturating_add(1);
            if next > 1000 {
                return Err(StoreError::InvalidInput(
                    "release credit position space is full".to_owned(),
                ));
            }
            next
        } else {
            position
        };
        sqlx::query("UPDATE release_credit SET artist_id = $1, position = $2 WHERE id = $3")
            .bind(target)
            .bind(new_position)
            .bind(id)
            .execute(&mut **tx)
            .await?;
        counts.release_credits_moved = counts.release_credits_moved.saturating_add(1);
    }
    Ok(())
}

/// Merge one Artist into another and persist the mapping report.
///
/// # Errors
/// Returns [`StoreError::NotFound`] for an unknown Artist/Release,
/// [`StoreError::InvalidInput`] for an ineligible request or an over-limit
/// Artist, and [`StoreError`] for database failure.
#[allow(clippy::too_many_lines)] // one transactional merge boundary
#[allow(clippy::type_complexity)]
pub async fn merge(
    pool: &PgPool,
    request: &ArtistMergeRequest<'_>,
) -> Result<ArtistMergeOutcome, StoreError> {
    if request.actor.trim().is_empty() {
        return Err(StoreError::InvalidInput(
            "actor must not be blank".to_owned(),
        ));
    }
    if request.reason.trim().len() < 3 || request.reason.trim().len() > 500 {
        return Err(StoreError::InvalidInput(
            "reason must be between 3 and 500 characters".to_owned(),
        ));
    }
    let mut tx = pool.begin().await?;
    let source_row = load_artist_in_tx(&mut tx, request.source)
        .await?
        .ok_or(StoreError::NotFound)?;
    let target_row = load_artist_in_tx(&mut tx, request.target)
        .await?
        .ok_or(StoreError::NotFound)?;
    validate_pair(&source_row, &target_row)?;

    // Lock both Artists and every live source Release in key order, so two
    // concurrent merges cannot deadlock or interleave a mapping.
    sqlx::query("SELECT id FROM artist WHERE id = ANY($1) ORDER BY id FOR UPDATE")
        .bind([source_row.id, target_row.id])
        .execute(&mut *tx)
        .await?;
    let source_releases = load_releases_in_tx(&mut tx, source_row.id).await?;
    if source_releases.len() > MAX_MERGE_RELEASES {
        return Err(StoreError::InvalidInput(format!(
            "an Artist with more than {MAX_MERGE_RELEASES} live Releases cannot be merged here"
        )));
    }
    let mut mapping_by_source: HashMap<Uuid, Option<Uuid>> = HashMap::new();
    for mapping in request.mappings {
        let key = mapping.source_release_id.as_uuid();
        if mapping_by_source
            .insert(key, mapping.target_release_id.map(PublicId::as_uuid))
            .is_some()
        {
            return Err(StoreError::InvalidInput(
                "each source Release may be mapped only once".to_owned(),
            ));
        }
    }
    let live_source_ids: BTreeSet<Uuid> = source_releases
        .iter()
        .map(|release| release.public_id)
        .collect();
    if mapping_by_source.keys().copied().collect::<BTreeSet<_>>() != live_source_ids {
        return Err(StoreError::InvalidInput(
            "every live source Release must be mapped exactly once".to_owned(),
        ));
    }
    let target_publics: Vec<Uuid> = mapping_by_source
        .values()
        .flatten()
        .copied()
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    let target_releases: Vec<ReleaseRow> = if target_publics.is_empty() {
        Vec::new()
    } else {
        let rows: Vec<(i64, Uuid, String, String, i16, String, String, i64)> = sqlx::query_as(
            "SELECT r.id, r.public_id, r.title, r.canonical_title_key, r.original_year, \
                    r.release_kind, r.classification, \
                    (SELECT count(*)::bigint FROM release_membership m WHERE m.release_id = r.id) \
             FROM release r WHERE r.public_id = ANY($1) AND r.retired_at IS NULL \
             ORDER BY r.id FOR UPDATE",
        )
        .bind(&target_publics)
        .fetch_all(&mut *tx)
        .await?;
        rows.into_iter()
            .map(
                |(
                    id,
                    public_id,
                    title,
                    canonical_title_key,
                    year,
                    release_kind,
                    classification,
                    track_count,
                )| ReleaseRow {
                    id,
                    public_id,
                    title,
                    canonical_title_key,
                    year,
                    release_kind,
                    classification,
                    track_count,
                },
            )
            .collect()
    };
    let target_by_public: HashMap<Uuid, &ReleaseRow> = target_releases
        .iter()
        .map(|release| (release.public_id, release))
        .collect();
    for (source_public, target_public) in &mapping_by_source {
        if let Some(target_public) = target_public {
            let Some(release) = target_by_public.get(target_public) else {
                return Err(StoreError::InvalidInput(
                    "a mapped target Release is unknown, retired or not live".to_owned(),
                ));
            };
            let main_artist: i64 =
                sqlx::query_scalar("SELECT main_artist_id FROM release WHERE id = $1")
                    .bind(release.id)
                    .fetch_one(&mut *tx)
                    .await?;
            if main_artist != target_row.id {
                return Err(StoreError::InvalidInput(
                    "a mapped target Release does not belong to the target Artist".to_owned(),
                ));
            }
            if *source_public == *target_public {
                return Err(StoreError::InvalidInput(
                    "a Release cannot be merged into itself".to_owned(),
                ));
            }
        }
    }

    let mut counts = ArtistMergeCounts::default();
    let mut release_reports = Vec::new();
    let mut cleanup = deletion::DeletionOutcome::default();
    // Source order is deterministic and is the conflict-resolution order for a
    // many-to-one mapping.
    for source_release in &source_releases {
        let mapping = mapping_by_source
            .get(&source_release.public_id)
            .expect("validated coverage");
        if let Some(target_public) = mapping {
            let target_release = target_by_public
                .get(target_public)
                .expect("validated target");
            let report = merge_release_into(
                &mut tx,
                source_release,
                target_release,
                request.actor,
                request.reason,
                &mut counts,
            )
            .await?;
            // Release-level state and the surviving Release relationship.
            move_release_state(
                &mut tx,
                source_release.id,
                target_release.id,
                source_release.public_id,
                target_release.public_id,
                &mut counts,
            )
            .await?;
            move_release_credits(
                &mut tx,
                source_release.id,
                target_release.id,
                source_row.id,
                target_row.id,
                &mut counts,
            )
            .await?;
            move_artwork(
                &mut tx,
                "release",
                source_release.public_id,
                target_release.public_id,
                &mut counts,
            )
            .await?;
            repoint_curation_release_links(&mut tx, source_release, target_release).await?;
            let deleted = deletion::delete_release_empty_in_tx(
                &mut tx,
                source_release.id,
                source_release.public_id,
            )
            .await?;
            cleanup.asset_paths.extend(deleted.asset_paths);
            cleanup.artwork_paths.extend(deleted.artwork_paths);
            cleanup.fingerprint_paths.extend(deleted.fingerprint_paths);
            release_reports.push(report);
            counts.releases_merged = counts.releases_merged.saturating_add(1);
        } else {
            release_reports.push(ReleaseMergeReport {
                source_release_id: PublicId::<kind::Release>::from_uuid(source_release.public_id)
                    .to_hyphenated(),
                source_title: source_release.title.clone(),
                target_release_id: None,
                target_title: None,
                mode: "move".to_owned(),
                tracks_moved: 0,
                tracks_merged: 0,
                tracks_appended: 0,
                tracks_deduplicated: 0,
            });
        }
    }

    // Any remaining Release named by the source (including retired rows and
    // unmapped live rows) moves under the target Artist.
    let moved = sqlx::query("UPDATE release SET main_artist_id = $1 WHERE main_artist_id = $2")
        .bind(target_row.id)
        .bind(source_row.id)
        .execute(&mut *tx)
        .await?
        .rows_affected();
    if moved > 0 {
        counts.releases_moved = counts.releases_moved.saturating_add(moved.cast_signed());
    }

    rewrite_track_credits(&mut tx, source_row.id, target_row.id, &mut counts).await?;
    rewrite_remaining_release_credits(&mut tx, source_row.id, target_row.id, &mut counts).await?;
    move_artist_references(&mut tx, &source_row, &target_row, &mut counts).await?;

    // Every reference moved; delete the source row and any deliberate leftovers.
    let source_cleanup =
        deletion::delete_artist_leftovers_in_tx(&mut tx, source_row.id, source_row.public_id)
            .await?;
    cleanup.asset_paths.extend(source_cleanup.asset_paths);
    cleanup.artwork_paths.extend(source_cleanup.artwork_paths);
    cleanup
        .fingerprint_paths
        .extend(source_cleanup.fingerprint_paths);

    let report_public = PublicId::<kind::Merge>::generate();
    let mapping_json = serde_json::to_string(&release_reports)
        .map_err(|error| StoreError::InvalidInput(error.to_string()))?;
    let counts_json = serde_json::to_string(&counts)
        .map_err(|error| StoreError::InvalidInput(error.to_string()))?;
    let merged_at = Timestamp::from_millis(
        u64::try_from(
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |duration| duration.as_millis()),
        )
        .unwrap_or(u64::MAX),
    );
    sqlx::query(
        "INSERT INTO artist_merge \
         (public_id, source_public_id, source_display_name, target_artist_id, \
          target_public_id, target_display_name, actor, reason, release_mappings, counts, merged_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9::jsonb, $10::jsonb, \
                 to_timestamp($11::bigint / 1000.0))",
    )
    .bind(report_public.as_uuid())
    .bind(source_row.public_id)
    .bind(&source_row.display_name)
    .bind(target_row.id)
    .bind(target_row.public_id)
    .bind(&target_row.display_name)
    .bind(request.actor)
    .bind(request.reason)
    .bind(mapping_json)
    .bind(counts_json)
    .bind(millis(merged_at))
    .execute(&mut *tx)
    .await?;
    operations::insert_audit_in_tx(
        &mut tx,
        request.actor,
        "artist.merge",
        &request.source.to_hyphenated(),
        &format!(
            "target={} releases_merged={} releases_moved={} tracks_merged={} tracks_appended={}",
            request.target.to_hyphenated(),
            counts.releases_merged,
            counts.releases_moved,
            counts.tracks_merged,
            counts.tracks_appended
        ),
    )
    .await?;
    tx.commit().await?;
    if let Err(error) =
        crate::store::curation_collection::enqueue_reconcile(pool, request.actor).await
    {
        tracing::warn!(
            code = error.reason_code(),
            "could not request Curation reconciliation after Artist merge"
        );
    }

    let report = ArtistMergeReport {
        meta: ArtistMergeReportMeta {
            id: report_public.to_hyphenated(),
            source_artist_id: PublicId::<kind::Artist>::from_uuid(source_row.public_id)
                .to_hyphenated(),
            source_artist_name: source_row.display_name,
            target_artist_id: PublicId::<kind::Artist>::from_uuid(target_row.public_id)
                .to_hyphenated(),
            target_artist_name: target_row.display_name,
            actor: request.actor.to_owned(),
            reason: request.reason.to_owned(),
            merged_at_millis: millis(merged_at),
            counts,
        },
        release_mappings: release_reports,
    };
    Ok(ArtistMergeOutcome { report, cleanup })
}

/// Read one saved report.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
#[allow(clippy::type_complexity)]
pub async fn report(
    pool: &PgPool,
    public_id: PublicId<kind::Merge>,
) -> Result<Option<ArtistMergeReport>, StoreError> {
    let row: Option<(
        Uuid,
        Uuid,
        String,
        Uuid,
        String,
        String,
        String,
        String,
        String,
        i64,
    )> = sqlx::query_as(
        "SELECT m.public_id, m.source_public_id, m.source_display_name, m.target_public_id, \
                    m.target_display_name, m.actor, m.reason, m.release_mappings::text, \
                    m.counts::text, (EXTRACT(EPOCH FROM m.merged_at) * 1000)::bigint \
             FROM artist_merge m WHERE m.public_id = $1",
    )
    .bind(public_id.as_uuid())
    .fetch_optional(pool)
    .await?;
    let Some((
        report_public,
        source_public,
        source_name,
        target_public,
        target_name,
        actor,
        reason,
        mapping_json,
        counts_json,
        merged_at,
    )) = row
    else {
        return Ok(None);
    };
    let counts: ArtistMergeCounts = serde_json::from_str(&counts_json)
        .map_err(|error| StoreError::InvalidInput(error.to_string()))?;
    let release_mappings: Vec<ReleaseMergeReport> = serde_json::from_str(&mapping_json)
        .map_err(|error| StoreError::InvalidInput(error.to_string()))?;
    Ok(Some(ArtistMergeReport {
        meta: ArtistMergeReportMeta {
            id: PublicId::<kind::Merge>::from_uuid(report_public).to_hyphenated(),
            source_artist_id: PublicId::<kind::Artist>::from_uuid(source_public).to_hyphenated(),
            source_artist_name: source_name,
            target_artist_id: PublicId::<kind::Artist>::from_uuid(target_public).to_hyphenated(),
            target_artist_name: target_name,
            actor,
            reason,
            merged_at_millis: merged_at,
            counts,
        },
        release_mappings,
    }))
}

/// List saved merge reports, newest first.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
#[allow(clippy::type_complexity)]
pub async fn list_reports(
    pool: &PgPool,
    limit: i64,
    after: Option<PublicId<kind::Merge>>,
) -> Result<Vec<ArtistMergeReportMeta>, StoreError> {
    let limit = limit.clamp(1, 100);
    let rows: Vec<(
        Uuid,
        Uuid,
        String,
        Uuid,
        String,
        String,
        String,
        String,
        i64,
    )> = sqlx::query_as(
        "SELECT m.public_id, m.source_public_id, m.source_display_name, m.target_public_id, \
                    m.target_display_name, m.actor, m.reason, m.counts::text, \
                    (EXTRACT(EPOCH FROM m.merged_at) * 1000)::bigint \
             FROM artist_merge m \
             WHERE ($1::uuid IS NULL OR m.id < (SELECT id FROM artist_merge WHERE public_id = $1)) \
             ORDER BY m.id DESC LIMIT $2",
    )
    .bind(after.map(PublicId::as_uuid))
    .bind(limit)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .filter_map(
            |(
                report_public,
                source_public,
                source_name,
                target_public,
                target_name,
                actor,
                reason,
                counts_json,
                merged_at,
            )| {
                let counts: ArtistMergeCounts = serde_json::from_str(&counts_json).ok()?;
                Some(ArtistMergeReportMeta {
                    id: PublicId::<kind::Merge>::from_uuid(report_public).to_hyphenated(),
                    source_artist_id: PublicId::<kind::Artist>::from_uuid(source_public)
                        .to_hyphenated(),
                    source_artist_name: source_name,
                    target_artist_id: PublicId::<kind::Artist>::from_uuid(target_public)
                        .to_hyphenated(),
                    target_artist_name: target_name,
                    actor,
                    reason,
                    merged_at_millis: merged_at,
                    counts,
                })
            },
        )
        .collect())
}

/// Merge one Release into another without changing any Artist identity.
///
/// Track memberships use the same quality-aware consolidation and append rules
/// as an ADR-0074 Release mapping, but Track credits remain with their existing
/// Artists. The target Release keeps its own metadata and main Artist.
///
/// # Errors
/// Returns [`StoreError::InvalidInput`] for an ineligible pair and database
/// errors for failed storage or catalogue work.
#[allow(clippy::too_many_lines)]
pub async fn merge_release_pair(
    pool: &PgPool,
    request: &ReleaseMergeRequest<'_>,
) -> Result<ReleaseMergeOutcome, StoreError> {
    if request.actor.trim().is_empty() || request.reason.trim().len() < 3 {
        return Err(StoreError::InvalidInput(
            "actor and a reason of at least three characters are required".to_owned(),
        ));
    }
    let mut tx = pool.begin().await?;
    let source = load_release_in_tx(&mut tx, request.source)
        .await?
        .ok_or(StoreError::NotFound)?;
    let target = load_release_in_tx(&mut tx, request.target)
        .await?
        .ok_or(StoreError::NotFound)?;
    if source.id == target.id {
        return Err(StoreError::InvalidInput(
            "a Release cannot be merged into itself".to_owned(),
        ));
    }
    sqlx::query("SELECT id FROM release WHERE id = ANY($1) ORDER BY id FOR UPDATE")
        .bind([source.id, target.id])
        .execute(&mut *tx)
        .await?;
    super::release_merge::require_current(
        &mut tx,
        request.source,
        request.target,
        request.preview_fingerprint,
    )
    .await?;

    let source_tracks = load_release_track_snapshots(&mut tx, source.id).await?;
    let source_main_artist_public: Uuid = sqlx::query_scalar(
        "SELECT a.public_id FROM release r JOIN artist a ON a.id = r.main_artist_id \
         WHERE r.id = $1",
    )
    .bind(source.id)
    .fetch_one(&mut *tx)
    .await?;

    let mut counts = ArtistMergeCounts::default();
    let report = merge_release_into(
        &mut tx,
        &source,
        &target,
        request.actor,
        request.reason,
        &mut counts,
    )
    .await?;
    move_release_state(
        &mut tx,
        source.id,
        target.id,
        source.public_id,
        target.public_id,
        &mut counts,
    )
    .await?;
    move_artwork(
        &mut tx,
        "release",
        source.public_id,
        target.public_id,
        &mut counts,
    )
    .await?;
    move_release_credits_unchanged(&mut tx, source.id, target.id, &mut counts).await?;

    repoint_curation_release_links(&mut tx, &source, &target).await?;
    let deleted =
        deletion::delete_release_empty_in_tx(&mut tx, source.id, source.public_id).await?;
    let (target_revision, target_title): (i64, String) = sqlx::query_as(
        "UPDATE release SET revision = revision + 1, updated_at = now() \
         WHERE id = $1 RETURNING revision, title",
    )
    .bind(target.id)
    .fetch_one(&mut *tx)
    .await?;
    let report_counts = ReleaseMergeCounts {
        tracks_moved: report.tracks_moved,
        tracks_merged: report.tracks_merged,
        tracks_appended: report.tracks_appended,
        tracks_deduplicated: report.tracks_deduplicated,
    };
    let counts_json = serde_json::to_string(&report_counts)
        .map_err(|error| StoreError::InvalidInput(format!("merge report counts: {error}")))?;
    let tracks_json = serde_json::to_string(&source_tracks)
        .map_err(|error| StoreError::InvalidInput(format!("merge report tracks: {error}")))?;
    let report_public = PublicId::<kind::Merge>::generate();
    sqlx::query(
        "INSERT INTO release_merge \
         (public_id, source_public_id, source_title, source_main_artist_public_id, \
          target_release_id, target_public_id, target_title, actor, reason, counts, source_tracks) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10::jsonb, $11::jsonb)",
    )
    .bind(report_public.as_uuid())
    .bind(source.public_id)
    .bind(&source.title)
    .bind(source_main_artist_public)
    .bind(target.id)
    .bind(target.public_id)
    .bind(&target_title)
    .bind(request.actor)
    .bind(request.reason)
    .bind(counts_json)
    .bind(tracks_json)
    .execute(&mut *tx)
    .await?;
    operations::insert_audit_in_tx(
        &mut tx,
        request.actor,
        "release.merge",
        &request.source.to_hyphenated(),
        &format!(
            "report={} target={} moved={} merged={} appended={} deduplicated={} reason={}",
            report_public.to_hyphenated(),
            request.target.to_hyphenated(),
            report.tracks_moved,
            report.tracks_merged,
            report.tracks_appended,
            report.tracks_deduplicated,
            request.reason
        ),
    )
    .await?;
    tx.commit().await?;
    if let Err(error) =
        crate::store::curation_collection::enqueue_reconcile(pool, request.actor).await
    {
        tracing::warn!(
            code = error.reason_code(),
            "could not request Curation reconciliation after Release merge"
        );
    }

    Ok(ReleaseMergeOutcome {
        report,
        target_release_id: PublicId::<kind::Release>::from_uuid(target.public_id).to_hyphenated(),
        target_release_title: target_title,
        target_revision,
        report_id: report_public.to_hyphenated(),
        cleanup: deleted,
    })
}

async fn load_release_track_snapshots(
    tx: &mut Transaction<'_, Postgres>,
    release_id: i64,
) -> Result<Vec<ReleaseMergeTrackSnapshot>, StoreError> {
    #[allow(clippy::type_complexity)]
    let rows: Vec<(Uuid, i16, i16, bool, Option<String>, Uuid, String)> = sqlx::query_as(
        "SELECT m.public_id, m.disc_number, m.position, m.is_addition, m.display_title, \
                t.public_id, t.title \
         FROM release_membership m JOIN track t ON t.id = m.track_id \
         WHERE m.release_id = $1 ORDER BY m.disc_number, m.position, m.id",
    )
    .bind(release_id)
    .fetch_all(&mut **tx)
    .await?;
    Ok(rows
        .into_iter()
        .map(
            |(
                membership_id,
                disc_number,
                position,
                is_addition,
                display_title,
                track_id,
                track_title,
            )| ReleaseMergeTrackSnapshot {
                membership_id: PublicId::<kind::Membership>::from_uuid(membership_id)
                    .to_hyphenated(),
                disc_number,
                position,
                is_addition,
                display_title,
                track_id: PublicId::<kind::Track>::from_uuid(track_id).to_hyphenated(),
                track_title,
            },
        )
        .collect())
}

/// List saved standalone Release merge reports, newest first.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
#[allow(clippy::type_complexity)]
pub async fn list_release_merge_reports(
    pool: &PgPool,
    limit: i64,
    after: Option<PublicId<kind::Merge>>,
) -> Result<Vec<ReleaseMergeReportMeta>, StoreError> {
    let rows: Vec<(
        Uuid,
        Uuid,
        String,
        Uuid,
        String,
        String,
        String,
        i64,
        String,
    )> = sqlx::query_as(
        "SELECT public_id, source_public_id, source_title, target_public_id, \
                    target_title, actor, reason, \
                    (extract(epoch FROM merged_at) * 1000)::bigint, counts::text \
             FROM release_merge \
             WHERE $2::uuid IS NULL OR (merged_at, id) < \
                 (SELECT merged_at, id FROM release_merge WHERE public_id = $2) \
             ORDER BY merged_at DESC, id DESC LIMIT $1",
    )
    .bind(limit)
    .bind(after.map(PublicId::as_uuid))
    .fetch_all(pool)
    .await?;
    rows.into_iter()
        .map(
            |(
                id,
                source_public,
                source_title,
                target_public,
                target_title,
                actor,
                reason,
                merged_at_millis,
                counts_json,
            )| {
                let counts: ReleaseMergeCounts = serde_json::from_str(&counts_json)
                    .map_err(|error| StoreError::InvalidInput(format!("merge report: {error}")))?;
                Ok(ReleaseMergeReportMeta {
                    id: PublicId::<kind::Merge>::from_uuid(id).to_hyphenated(),
                    source_release_id: PublicId::<kind::Release>::from_uuid(source_public)
                        .to_hyphenated(),
                    source_title,
                    target_release_id: PublicId::<kind::Release>::from_uuid(target_public)
                        .to_hyphenated(),
                    target_title,
                    actor,
                    reason,
                    merged_at_millis,
                    counts,
                })
            },
        )
        .collect()
}

/// Read one saved standalone Release merge report.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
#[allow(clippy::type_complexity)]
pub async fn release_merge_report(
    pool: &PgPool,
    id: PublicId<kind::Merge>,
) -> Result<Option<StandaloneReleaseMergeReport>, StoreError> {
    let row: Option<(
        Uuid,
        Uuid,
        String,
        Uuid,
        String,
        String,
        String,
        i64,
        String,
        String,
    )> = sqlx::query_as(
        "SELECT public_id, source_public_id, source_title, target_public_id, \
                    target_title, actor, reason, \
                    (extract(epoch FROM merged_at) * 1000)::bigint, counts::text, \
                    source_tracks::text \
             FROM release_merge WHERE public_id = $1",
    )
    .bind(id.as_uuid())
    .fetch_optional(pool)
    .await?;
    let Some((
        report_public,
        source_public,
        source_title,
        target_public,
        target_title,
        actor,
        reason,
        merged_at_millis,
        counts_json,
        tracks_json,
    )) = row
    else {
        return Ok(None);
    };
    let counts: ReleaseMergeCounts = serde_json::from_str(&counts_json)
        .map_err(|error| StoreError::InvalidInput(format!("merge report counts: {error}")))?;
    let source_tracks: Vec<ReleaseMergeTrackSnapshot> = serde_json::from_str(&tracks_json)
        .map_err(|error| StoreError::InvalidInput(format!("merge report tracks: {error}")))?;
    Ok(Some(StandaloneReleaseMergeReport {
        meta: ReleaseMergeReportMeta {
            id: PublicId::<kind::Merge>::from_uuid(report_public).to_hyphenated(),
            source_release_id: PublicId::<kind::Release>::from_uuid(source_public).to_hyphenated(),
            source_title,
            target_release_id: PublicId::<kind::Release>::from_uuid(target_public).to_hyphenated(),
            target_title,
            actor,
            reason,
            merged_at_millis,
            counts,
        },
        source_tracks,
    }))
}

async fn load_release_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    public_id: PublicId<kind::Release>,
) -> Result<Option<ReleaseRow>, StoreError> {
    #[allow(clippy::type_complexity)]
    let row: Option<(i64, Uuid, String, String, i16, String, String, i64)> = sqlx::query_as(
        "SELECT r.id, r.public_id, r.title, r.canonical_title_key, r.original_year, \
                r.release_kind, r.classification, \
                (SELECT count(*)::bigint FROM release_membership m WHERE m.release_id = r.id) \
         FROM release r WHERE r.public_id = $1 AND r.retired_at IS NULL \
         FOR UPDATE OF r",
    )
    .bind(public_id.as_uuid())
    .fetch_optional(&mut **tx)
    .await?;
    Ok(row.map(
        |(
            id,
            public_id,
            title,
            canonical_title_key,
            year,
            release_kind,
            classification,
            track_count,
        )| ReleaseRow {
            id,
            public_id,
            title,
            canonical_title_key,
            year,
            release_kind,
            classification,
            track_count,
        },
    ))
}

async fn move_release_credits_unchanged(
    tx: &mut Transaction<'_, Postgres>,
    source_release: i64,
    target_release: i64,
    counts: &mut ArtistMergeCounts,
) -> Result<(), StoreError> {
    let rows: Vec<(i64, i64, String, i16)> = sqlx::query_as(
        "SELECT id, artist_id, role, position FROM release_credit \
         WHERE release_id = $1 ORDER BY position, id",
    )
    .bind(source_release)
    .fetch_all(&mut **tx)
    .await?;
    for (id, artist_id, role, position) in rows {
        let exists: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM release_credit \
             WHERE release_id = $1 AND role = $2 AND artist_id = $3)",
        )
        .bind(target_release)
        .bind(&role)
        .bind(artist_id)
        .fetch_one(&mut **tx)
        .await?;
        if exists {
            continue;
        }
        let occupied: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM release_credit \
             WHERE release_id = $1 AND role = $2 AND position = $3)",
        )
        .bind(target_release)
        .bind(&role)
        .bind(position)
        .fetch_one(&mut **tx)
        .await?;
        let new_position = if occupied {
            let max: Option<i16> = sqlx::query_scalar(
                "SELECT max(position) FROM release_credit WHERE release_id = $1 AND role = $2",
            )
            .bind(target_release)
            .bind(&role)
            .fetch_one(&mut **tx)
            .await?;
            let next = max.unwrap_or(0).saturating_add(1);
            if next > 1000 {
                return Err(StoreError::InvalidInput(
                    "release credit position space is full".to_owned(),
                ));
            }
            next
        } else {
            position
        };
        sqlx::query("UPDATE release_credit SET release_id = $1, position = $2 WHERE id = $3")
            .bind(target_release)
            .bind(new_position)
            .bind(id)
            .execute(&mut **tx)
            .await?;
        counts.release_credits_moved = counts.release_credits_moved.saturating_add(1);
    }
    Ok(())
}
