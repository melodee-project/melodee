//! Read paths for the secured native API (S1-05).
//!
//! Every query is bounded and parameterized, orders by a stable key with an
//! explicit tie-breaker, and returns public identifiers only. Internal integer
//! keys never leave this module. Account-scoped reads (favorites) always bind the
//! authenticated account, never a client-supplied one.

use melodee_domain::ids::TrackId;
use melodee_domain::public_id::{PublicId, kind};
use sqlx::PgPool;
use sqlx::types::Uuid;

use super::StoreError;

/// One Artist summary.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArtistRow {
    /// Public identifier.
    pub public_id: PublicId<kind::Artist>,
    /// Display name.
    pub display_name: String,
}

/// One Release summary.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleaseRow {
    /// Public identifier.
    pub public_id: PublicId<kind::Release>,
    /// Display title.
    pub title: String,
    /// `real` or `virtual`.
    pub kind: String,
    /// Studio/live/compilation/etc.
    pub classification: String,
    /// Canonical original year.
    pub original_year: i16,
    /// Main Artist public id.
    pub main_artist_id: PublicId<kind::Artist>,
    /// Main Artist display name.
    pub main_artist: String,
    /// Optimistic revision for conditional editorial updates.
    pub revision: i64,
}

/// One Track summary.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrackRow {
    /// Public identifier.
    pub public_id: PublicId<kind::Track>,
    /// Display title.
    pub title: String,
    /// Preferred asset duration, when a preferred asset exists.
    pub duration_ms: Option<i64>,
    /// Whether this Track is a favorite of the requesting account.
    pub favorite: bool,
}

/// One ordered membership in a Release detail response.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MembershipRow {
    /// Membership public id.
    pub public_id: PublicId<kind::Membership>,
    /// Disc number.
    pub disc_number: i16,
    /// Position.
    pub position: i16,
    /// Whether this membership is an accepted addition.
    pub is_addition: bool,
    /// Contextual display title override.
    pub display_title: Option<String>,
    /// Track public id.
    pub track_id: PublicId<kind::Track>,
    /// Track title.
    pub track_title: String,
}

/// Release detail with ordered memberships.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleaseDetailRow {
    /// Release summary.
    pub release: ReleaseRow,
    /// Ordered memberships.
    pub memberships: Vec<MembershipRow>,
}

/// Authenticated Track detail.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrackDetailRow {
    /// Summary.
    pub track: TrackRow,
    /// Public id of the preferred asset, when one is selected.
    pub preferred_asset_id: Option<PublicId<kind::MediaAsset>>,
    /// Preferred asset format.
    pub preferred_format: Option<String>,
    /// Preferred asset digest (content identity / strong `ETag`).
    pub preferred_digest: Option<String>,
    /// Whether at least one published/verified location exists.
    pub playable: bool,
}

/// A playable preferred asset location.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlayableLocation {
    /// Asset public id.
    pub asset_id: PublicId<kind::MediaAsset>,
    /// Digest of the immutable bytes.
    pub digest: String,
    /// Stored format.
    pub media_format: String,
    /// Asset byte size.
    pub byte_size: i64,
    /// Asset duration.
    pub duration_ms: Option<i64>,
    /// Database volume key (resolved against the configured handles).
    pub volume_id: i64,
    /// Safe volume-relative path.
    pub relative_path: String,
    /// Volume status.
    pub volume_status: String,
}

type RawMembership = (Uuid, i16, i16, bool, Option<String>, Uuid, String);
type RawRelease = (Uuid, String, String, String, i16, Uuid, String, i64);
type RawReleaseDetail = (Uuid, String, String, String, i16, Uuid, String, i64, i64);
type RawTrackDetail = (
    Uuid,
    String,
    Option<i64>,
    bool,
    Option<Uuid>,
    Option<String>,
    Option<String>,
    bool,
);
type RawLocation = (Uuid, String, String, i64, Option<i64>, i64, String, String);

/// Search rows for all three Catalog types.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchRows {
    /// Matching Artists.
    pub artists: Vec<ArtistRow>,
    /// Matching Releases.
    pub releases: Vec<ReleaseRow>,
    /// Matching Tracks.
    pub tracks: Vec<TrackRow>,
}

/// List Artists with keyset pagination by stable internal order.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn list_artists(
    pool: &PgPool,
    after: Option<Uuid>,
    limit: i64,
) -> Result<Vec<ArtistRow>, StoreError> {
    let rows: Vec<(Uuid, String)> = sqlx::query_as(
        "SELECT public_id, display_name FROM artist \
         WHERE retired_at IS NULL \
           AND ($1::uuid IS NULL OR id > (SELECT id FROM artist WHERE public_id = $1)) \
         ORDER BY id LIMIT $2",
    )
    .bind(after)
    .bind(limit)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(public_id, display_name)| ArtistRow {
            public_id: PublicId::from_uuid(public_id),
            display_name,
        })
        .collect())
}

/// List Releases with keyset pagination.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn list_releases(
    pool: &PgPool,
    after: Option<Uuid>,
    limit: i64,
) -> Result<Vec<ReleaseRow>, StoreError> {
    let rows: Vec<RawRelease> = sqlx::query_as(
        "SELECT r.public_id, r.title, r.release_kind, r.classification, r.original_year, \
                a.public_id, a.display_name, r.revision \
         FROM release r JOIN artist a ON a.id = r.main_artist_id \
         WHERE r.retired_at IS NULL \
           AND ($1::uuid IS NULL OR r.id > (SELECT id FROM release WHERE public_id = $1)) \
         ORDER BY r.id LIMIT $2",
    )
    .bind(after)
    .bind(limit)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(
            |(
                public_id,
                title,
                kind,
                classification,
                original_year,
                main_artist_id,
                main_artist,
                revision,
            )| ReleaseRow {
                public_id: PublicId::from_uuid(public_id),
                title,
                kind,
                classification,
                original_year,
                main_artist_id: PublicId::from_uuid(main_artist_id),
                main_artist,
                revision,
            },
        )
        .collect())
}

/// List Tracks with keyset pagination and account favorite state.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn list_tracks(
    pool: &PgPool,
    account: i64,
    after: Option<Uuid>,
    limit: i64,
) -> Result<Vec<TrackRow>, StoreError> {
    let rows: Vec<(Uuid, String, Option<i64>, bool)> = sqlx::query_as(
        "SELECT t.public_id, t.title, a.duration_ms, \
                EXISTS (SELECT 1 FROM track_favorite f \
                        WHERE f.track_id = t.id AND f.account_id = $3) AS favorite \
         FROM track t LEFT JOIN media_asset a ON a.id = t.preferred_asset_id \
         WHERE t.retired_at IS NULL \
           AND ($1::uuid IS NULL OR t.id > (SELECT id FROM track WHERE public_id = $1)) \
         ORDER BY t.id LIMIT $2",
    )
    .bind(after)
    .bind(limit)
    .bind(account)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(public_id, title, duration_ms, favorite)| TrackRow {
            public_id: PublicId::from_uuid(public_id),
            title,
            duration_ms,
            favorite,
        })
        .collect())
}

/// Read one Release and its ordered memberships.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn release_detail(
    pool: &PgPool,
    public_id: Uuid,
) -> Result<Option<ReleaseDetailRow>, StoreError> {
    let row: Option<RawReleaseDetail> = sqlx::query_as(
        "SELECT r.public_id, r.title, r.release_kind, r.classification, r.original_year, \
                a.public_id, a.display_name, r.id, r.revision \
         FROM release r JOIN artist a ON a.id = r.main_artist_id \
         WHERE r.public_id = $1 AND r.retired_at IS NULL",
    )
    .bind(public_id)
    .fetch_optional(pool)
    .await?;
    let Some((
        public_id,
        title,
        kind,
        classification,
        original_year,
        main_artist_id,
        main_artist,
        release_id,
        revision,
    )) = row
    else {
        return Ok(None);
    };
    let memberships: Vec<RawMembership> = sqlx::query_as(
        "SELECT m.public_id, m.disc_number, m.position, m.is_addition, m.display_title, \
                t.public_id, t.title \
         FROM release_membership m JOIN track t ON t.id = m.track_id \
         WHERE m.release_id = $1 ORDER BY m.disc_number, m.position, m.id",
    )
    .bind(release_id)
    .fetch_all(pool)
    .await?;
    Ok(Some(ReleaseDetailRow {
        release: ReleaseRow {
            public_id: PublicId::from_uuid(public_id),
            title,
            kind,
            classification,
            original_year,
            main_artist_id: PublicId::from_uuid(main_artist_id),
            main_artist,
            revision,
        },
        memberships: memberships
            .into_iter()
            .map(
                |(
                    public_id,
                    disc_number,
                    position,
                    is_addition,
                    display_title,
                    track_id,
                    track_title,
                )| MembershipRow {
                    public_id: PublicId::from_uuid(public_id),
                    disc_number,
                    position,
                    is_addition,
                    display_title,
                    track_id: PublicId::from_uuid(track_id),
                    track_title,
                },
            )
            .collect(),
    }))
}

/// Read one Track with preferred-asset visibility for the account.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn track_detail(
    pool: &PgPool,
    account: i64,
    public_id: Uuid,
) -> Result<Option<TrackDetailRow>, StoreError> {
    let row: Option<RawTrackDetail> = sqlx::query_as(
        "SELECT t.public_id, t.title, a.duration_ms, \
                EXISTS (SELECT 1 FROM track_favorite f \
                        WHERE f.track_id = t.id AND f.account_id = $2) AS favorite, \
                a.public_id, a.media_format, a.content_digest, \
                EXISTS (SELECT 1 FROM asset_location l \
                        WHERE l.asset_id = a.id AND l.state IN ('published', 'verified') \
                          AND a.lifecycle_state = 'available') \
         FROM track t \
         LEFT JOIN media_asset a ON a.id = t.preferred_asset_id \
         WHERE t.public_id = $1 AND t.retired_at IS NULL",
    )
    .bind(public_id)
    .bind(account)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(
        |(public_id, title, duration_ms, favorite, asset, format, digest, playable)| {
            TrackDetailRow {
                track: TrackRow {
                    public_id: PublicId::from_uuid(public_id),
                    title,
                    duration_ms,
                    favorite,
                },
                preferred_asset_id: asset.map(PublicId::from_uuid),
                preferred_format: format,
                preferred_digest: digest,
                playable,
            }
        },
    ))
}

/// The current playable preferred-asset location for a Track.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn playable_location(
    pool: &PgPool,
    public_id: Uuid,
) -> Result<Option<PlayableLocation>, StoreError> {
    let row: Option<RawLocation> = sqlx::query_as(
        "SELECT a.public_id, a.content_digest, a.media_format, a.byte_size, a.duration_ms, \
                    l.volume_id, l.relative_path, v.status \
             FROM track t \
             JOIN media_asset a ON a.id = t.preferred_asset_id \
             JOIN asset_location l ON l.asset_id = a.id AND l.state IN ('published', 'verified') \
             JOIN storage_volume v ON v.id = l.volume_id \
             WHERE t.public_id = $1 AND t.retired_at IS NULL \
               AND a.lifecycle_state = 'available' \
             ORDER BY l.generation DESC, l.id DESC LIMIT 1",
    )
    .bind(public_id)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(
        |(
            asset_id,
            digest,
            media_format,
            byte_size,
            duration_ms,
            volume_id,
            relative_path,
            status,
        )| {
            PlayableLocation {
                asset_id: PublicId::from_uuid(asset_id),
                digest,
                media_format,
                byte_size,
                duration_ms,
                volume_id,
                relative_path,
                volume_status: status,
            }
        },
    ))
}

/// Bounded search across Artist, Release and Track.
///
/// `key` must already be a normalized search key. Ordering prefers an exact key
/// match, then stable identity order.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
#[allow(clippy::too_many_lines)] // exact/prefix/substring search sequence is kept explicit
pub async fn search(
    pool: &PgPool,
    account: i64,
    key: &str,
    limit: i64,
) -> Result<SearchRows, StoreError> {
    let pattern = format!(
        "%{}%",
        key.replace('\\', "\\\\")
            .replace('%', "\\%")
            .replace('_', "\\_")
    );
    let prefix_pattern = format!(
        "{}%",
        key.replace('\\', "\\\\")
            .replace('%', "\\%")
            .replace('_', "\\_")
    );
    let allow_substring = key.split_whitespace().count() < 3;
    let prefix_upper = format!("{key}\u{10ffff}");
    let mut artists: Vec<(Uuid, String)> = sqlx::query_as(
        "SELECT public_id, display_name FROM artist \
         WHERE retired_at IS NULL AND name_key COLLATE \"C\" >= $1 AND name_key COLLATE \"C\" < $2 \
         ORDER BY name_key COLLATE \"C\", id LIMIT $3",
    )
    .bind(key)
    .bind(&prefix_upper)
    .bind(limit)
    .fetch_all(pool)
    .await?;
    if i64::try_from(artists.len()).unwrap_or(i64::MAX) < limit && allow_substring {
        let remaining = limit.saturating_sub(i64::try_from(artists.len()).unwrap_or(i64::MAX));
        let rows: Vec<(Uuid, String)> = sqlx::query_as(
            "SELECT public_id, display_name FROM artist \
             WHERE retired_at IS NULL AND name_key LIKE $1 ESCAPE '\\' \
               AND name_key NOT LIKE $2 ESCAPE '\\' \
             ORDER BY id LIMIT $3",
        )
        .bind(&pattern)
        .bind(&prefix_pattern)
        .bind(remaining)
        .fetch_all(pool)
        .await?;
        artists.extend(rows);
    }
    let mut releases: Vec<RawRelease> = sqlx::query_as(
        "SELECT r.public_id, r.title, r.release_kind, r.classification, r.original_year, \
                a.public_id, a.display_name, r.revision \
         FROM release r JOIN artist a ON a.id = r.main_artist_id \
         WHERE r.retired_at IS NULL AND r.title_key COLLATE \"C\" >= $1 \
           AND r.title_key COLLATE \"C\" < $2 \
         ORDER BY r.title_key COLLATE \"C\", r.id LIMIT $3",
    )
    .bind(key)
    .bind(&prefix_upper)
    .bind(limit)
    .fetch_all(pool)
    .await?;
    if i64::try_from(releases.len()).unwrap_or(i64::MAX) < limit && allow_substring {
        let remaining = limit.saturating_sub(i64::try_from(releases.len()).unwrap_or(i64::MAX));
        let rows: Vec<RawRelease> = sqlx::query_as(
            "SELECT r.public_id, r.title, r.release_kind, r.classification, r.original_year, \
                    a.public_id, a.display_name, r.revision \
             FROM release r JOIN artist a ON a.id = r.main_artist_id \
             WHERE r.retired_at IS NULL AND r.title_key LIKE $1 ESCAPE '\\' \
               AND r.title_key NOT LIKE $2 ESCAPE '\\' \
             ORDER BY r.id LIMIT $3",
        )
        .bind(&pattern)
        .bind(&prefix_pattern)
        .bind(remaining)
        .fetch_all(pool)
        .await?;
        releases.extend(rows);
    }
    let mut tracks: Vec<(Uuid, String, Option<i64>, bool)> = sqlx::query_as(
        "SELECT t.public_id, t.title, a.duration_ms, \
                EXISTS (SELECT 1 FROM track_favorite f \
                        WHERE f.track_id = t.id AND f.account_id = $3) \
         FROM track t LEFT JOIN media_asset a ON a.id = t.preferred_asset_id \
         WHERE t.retired_at IS NULL AND t.title_key = $2 \
         ORDER BY t.id LIMIT $4",
    )
    .bind(&pattern)
    .bind(key)
    .bind(account)
    .bind(limit)
    .fetch_all(pool)
    .await?;
    if i64::try_from(tracks.len()).unwrap_or(i64::MAX) < limit {
        // Prefix candidates can use the normalized B-tree and stop after the
        // remaining bound; exact matches are already first. Substring matching
        // is only attempted when the prefix page is still short.
        let prefix = format!(
            "{}%",
            key.replace('\\', "\\\\")
                .replace('%', "\\%")
                .replace('_', "\\_")
        );
        let remaining = limit.saturating_sub(i64::try_from(tracks.len()).unwrap_or(i64::MAX));
        let prefix_rows: Vec<(Uuid, String, Option<i64>, bool)> = sqlx::query_as(
            "SELECT t.public_id, t.title, a.duration_ms, \
                    EXISTS (SELECT 1 FROM track_favorite f \
                            WHERE f.track_id = t.id AND f.account_id = $3) \
             FROM track t LEFT JOIN media_asset a ON a.id = t.preferred_asset_id \
             WHERE t.retired_at IS NULL AND t.title_key COLLATE \"C\" >= $1 \
               AND t.title_key COLLATE \"C\" < $2 AND t.title_key <> $1 \
             ORDER BY t.title_key COLLATE \"C\", t.id LIMIT $4",
        )
        .bind(key)
        .bind(&prefix_upper)
        .bind(account)
        .bind(remaining)
        .fetch_all(pool)
        .await?;
        tracks.extend(prefix_rows);
        let remaining = limit.saturating_sub(i64::try_from(tracks.len()).unwrap_or(i64::MAX));
        if remaining > 0 && allow_substring {
            let substring_rows: Vec<(Uuid, String, Option<i64>, bool)> = sqlx::query_as(
                "SELECT t.public_id, t.title, a.duration_ms, \
                        EXISTS (SELECT 1 FROM track_favorite f \
                                WHERE f.track_id = t.id AND f.account_id = $3) \
                 FROM track t LEFT JOIN media_asset a ON a.id = t.preferred_asset_id \
                 WHERE t.retired_at IS NULL AND t.title_key LIKE $1 ESCAPE '\\' \
                   AND t.title_key NOT LIKE $2 ESCAPE '\\' \
                 ORDER BY t.id LIMIT $4",
            )
            .bind(&pattern)
            .bind(&prefix)
            .bind(account)
            .bind(remaining)
            .fetch_all(pool)
            .await?;
            tracks.extend(substring_rows);
        }
    }
    Ok(SearchRows {
        artists: artists
            .into_iter()
            .map(|(public_id, display_name)| ArtistRow {
                public_id: PublicId::from_uuid(public_id),
                display_name,
            })
            .collect(),
        releases: releases
            .into_iter()
            .map(
                |(
                    public_id,
                    title,
                    kind,
                    classification,
                    original_year,
                    main_artist_id,
                    main_artist,
                    revision,
                )| ReleaseRow {
                    public_id: PublicId::from_uuid(public_id),
                    title,
                    kind,
                    classification,
                    original_year,
                    main_artist_id: PublicId::from_uuid(main_artist_id),
                    main_artist,
                    revision,
                },
            )
            .collect(),
        tracks: tracks
            .into_iter()
            .map(|(public_id, title, duration_ms, favorite)| TrackRow {
                public_id: PublicId::from_uuid(public_id),
                title,
                duration_ms,
                favorite,
            })
            .collect(),
    })
}

/// List favorite Tracks for an account with keyset pagination.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn favorite_tracks_page(
    pool: &PgPool,
    account: i64,
    after: Option<Uuid>,
    limit: i64,
) -> Result<Vec<TrackRow>, StoreError> {
    let rows: Vec<(Uuid, String, Option<i64>)> = sqlx::query_as(
        "SELECT t.public_id, t.title, a.duration_ms \
         FROM track_favorite f JOIN track t ON t.id = f.track_id \
         LEFT JOIN media_asset a ON a.id = t.preferred_asset_id \
         WHERE f.account_id = $1 \
           AND ($2::uuid IS NULL OR (f.favorited_at, f.track_id) > ( \
                 SELECT f2.favorited_at, f2.track_id FROM track_favorite f2 \
                 JOIN track t2 ON t2.id = f2.track_id \
                 WHERE f2.account_id = $1 AND t2.public_id = $2)) \
         ORDER BY f.favorited_at, f.track_id LIMIT $3",
    )
    .bind(account)
    .bind(after)
    .bind(limit)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(public_id, title, duration_ms)| TrackRow {
            public_id: PublicId::from_uuid(public_id),
            title,
            duration_ms,
            favorite: true,
        })
        .collect())
}

/// Load Track summaries for an explicit bounded id list, preserving input order.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn tracks_for_ids(
    pool: &PgPool,
    account: i64,
    ids: &[Uuid],
) -> Result<Vec<TrackRow>, StoreError> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    if ids.len() > 200 {
        return Err(StoreError::InvalidInput(
            "at most 200 track ids per request".to_owned(),
        ));
    }
    let rows: Vec<(Uuid, String, Option<i64>, bool)> = sqlx::query_as(
        "SELECT t.public_id, t.title, a.duration_ms, \
                EXISTS (SELECT 1 FROM track_favorite f \
                        WHERE f.track_id = t.id AND f.account_id = $2) \
         FROM track t \
         LEFT JOIN media_asset a ON a.id = t.preferred_asset_id \
         WHERE t.public_id = ANY($1) AND t.retired_at IS NULL",
    )
    .bind(ids)
    .bind(account)
    .fetch_all(pool)
    .await?;
    let mut by_id: std::collections::HashMap<Uuid, TrackRow> = rows
        .into_iter()
        .map(|(public_id, title, duration_ms, favorite)| {
            (
                public_id,
                TrackRow {
                    public_id: PublicId::from_uuid(public_id),
                    title,
                    duration_ms,
                    favorite,
                },
            )
        })
        .collect();
    Ok(ids.iter().filter_map(|id| by_id.remove(id)).collect())
}

/// Resolve an account's internal key by public identifier.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn account_key(pool: &PgPool, public_id: Uuid) -> Result<Option<i64>, StoreError> {
    let row: Option<(i64,)> = sqlx::query_as("SELECT id FROM account WHERE public_id = $1")
        .bind(public_id)
        .fetch_optional(pool)
        .await?;
    Ok(row.map(|(id,)| id))
}

/// Track duration for playback qualification, preferring the selected asset.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn playback_duration(
    pool: &PgPool,
    track: TrackId,
) -> Result<Option<Option<i64>>, StoreError> {
    let row: Option<(Option<i64>,)> = sqlx::query_as(
        "SELECT a.duration_ms FROM track t \
         LEFT JOIN media_asset a ON a.id = t.preferred_asset_id \
         WHERE t.id = $1 AND t.retired_at IS NULL",
    )
    .bind(track.raw())
    .fetch_optional(pool)
    .await?;
    Ok(row.map(|(duration,)| duration))
}

/// Resolve a Track public id to its internal key for a mutation.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn track_key(pool: &PgPool, public_id: Uuid) -> Result<Option<TrackId>, StoreError> {
    let row: Option<(i64,)> =
        sqlx::query_as("SELECT id FROM track WHERE public_id = $1 AND retired_at IS NULL")
            .bind(public_id)
            .fetch_optional(pool)
            .await?;
    row.map(|(id,)| TrackId::new(id).map_err(|error| StoreError::InvalidInput(error.to_string())))
        .transpose()
}

/// The playable location for one explicit immutable asset owned by a Track.
///
/// This is how an active playback stays on the revision it started with: the
/// preferred asset may change, but an explicit asset id continues to resolve to
/// its own immutable bytes (or becomes unavailable), never to the new revision.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn playable_location_for_asset(
    pool: &PgPool,
    track_public: Uuid,
    asset_public: Uuid,
) -> Result<Option<PlayableLocation>, StoreError> {
    let row: Option<RawLocation> = sqlx::query_as(
        "SELECT a.public_id, a.content_digest, a.media_format, a.byte_size, a.duration_ms, \
                l.volume_id, l.relative_path, v.status \
         FROM track t \
         JOIN media_asset a ON a.id = t.preferred_asset_id \
         JOIN asset_location l ON l.asset_id = a.id AND l.state IN ('published', 'verified') \
         JOIN storage_volume v ON v.id = l.volume_id \
         WHERE t.public_id = $1 AND a.public_id = $2 AND t.retired_at IS NULL \
           AND a.lifecycle_state = 'available' \
         ORDER BY l.generation DESC, l.id DESC LIMIT 1",
    )
    .bind(track_public)
    .bind(asset_public)
    .fetch_optional(pool)
    .await?;
    // The query above only selects the preferred asset; an explicit non-preferred
    // revision is resolved by the same location shape below.
    if row.is_some() {
        return Ok(row.map(location_from_row));
    }
    let row: Option<RawLocation> = sqlx::query_as(
        "SELECT a.public_id, a.content_digest, a.media_format, a.byte_size, a.duration_ms, \
                l.volume_id, l.relative_path, v.status \
         FROM media_asset a \
         JOIN track t ON t.id = a.track_id \
         JOIN asset_location l ON l.asset_id = a.id AND l.state IN ('published', 'verified') \
         JOIN storage_volume v ON v.id = l.volume_id \
         WHERE t.public_id = $1 AND a.public_id = $2 AND t.retired_at IS NULL \
           AND a.lifecycle_state = 'available' \
         ORDER BY l.generation DESC, l.id DESC LIMIT 1",
    )
    .bind(track_public)
    .bind(asset_public)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(location_from_row))
}

fn location_from_row(
    (asset_id, digest, media_format, byte_size, duration_ms, volume_id, relative_path, status): RawLocation,
) -> PlayableLocation {
    PlayableLocation {
        asset_id: PublicId::from_uuid(asset_id),
        digest,
        media_format,
        byte_size,
        duration_ms,
        volume_id,
        relative_path,
        volume_status: status,
    }
}
