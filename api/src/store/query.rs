//! Read paths for the secured native API (S1-05).
//!
//! Every query is bounded and parameterized, orders by a stable key with an
//! explicit tie-breaker, and returns public identifiers only. Internal integer
//! keys never leave this module. Account-scoped reads (favorites) always bind the
//! authenticated account, never a client-supplied one.

use melodee_domain::ids::{ArtistId, ReleaseId, TrackId};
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
    /// Whether a current primary artwork exists for the Release.
    pub has_primary_artwork: bool,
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
    /// Display context filled by [`fill_track_context`], when requested.
    pub context: Option<TrackContextRow>,
}

/// Representative display context for one canonical Track.
///
/// The performing Artist is the `primary_artist` credit (then credit position),
/// matching the catalog sort projection. The Release is the first non-addition
/// membership in the same stable order `TrackDetail.memberships` uses, falling
/// back to an addition when the Track has no non-addition membership.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TrackContextRow {
    /// Performing Artist public id, when the Track has a credit.
    pub artist_id: Option<PublicId<kind::Artist>>,
    /// Performing Artist display name.
    pub artist_name: Option<String>,
    /// Representative Release public id, when the Track has a membership.
    pub release_id: Option<PublicId<kind::Release>>,
    /// Representative Release title.
    pub release_title: Option<String>,
    /// Representative Release canonical original year.
    pub release_year: Option<i16>,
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
    /// Preferred playback duration, when one is available.
    pub duration_ms: Option<i64>,
}

/// One alias shown with a Release detail.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleaseAliasSummary {
    /// Stable public alias id.
    pub public_id: Uuid,
    /// Alias display text.
    pub name: String,
    /// Alias scope.
    pub scope: String,
}

/// Release detail with ordered memberships.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleaseDetailRow {
    /// Release summary.
    pub release: ReleaseRow,
    /// Ordered memberships.
    pub memberships: Vec<MembershipRow>,
    /// Bounded aliases for this Release.
    pub aliases: Vec<ReleaseAliasSummary>,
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
    /// Optimistic revision for conditional editorial updates.
    pub revision: i64,
    /// Optional editorial sort title.
    pub sort_title: Option<String>,
    /// Optional editorial comment.
    pub comment: Option<String>,
    /// Optional editorial BPM.
    pub bpm: Option<i16>,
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

type RawMembership = (
    Uuid,
    i16,
    i16,
    bool,
    Option<String>,
    Uuid,
    String,
    Option<i64>,
);
type RawRelease = (Uuid, String, String, String, i16, Uuid, String, i64, bool);
type RawReleaseDetail = (
    Uuid,
    String,
    String,
    String,
    i16,
    Uuid,
    String,
    i64,
    i64,
    bool,
);
type RawTrackDetail = (
    Uuid,
    String,
    Option<i64>,
    bool,
    Option<Uuid>,
    Option<String>,
    Option<String>,
    bool,
    i64,
    Option<String>,
    Option<String>,
    Option<i16>,
);
type RawLocation = (Uuid, String, String, i64, Option<i64>, i64, String, String);
type RawArtistDetail = (Uuid, String, String, Option<String>, i64, i64, i64);
type RawTrackMembership = (
    Uuid,
    Uuid,
    String,
    String,
    i16,
    i16,
    bool,
    Option<String>,
    i16,
    i64,
    Uuid,
    String,
);

type RawTrackContext = (
    Uuid,
    Option<Uuid>,
    Option<String>,
    Option<Uuid>,
    Option<String>,
    Option<i16>,
);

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
                a.public_id, a.display_name, r.revision, \
                EXISTS (SELECT 1 FROM artwork w \
                        WHERE w.owner_kind = 'release' \
                          AND w.owner_public_id = r.public_id \
                          AND w.role = 'primary' AND w.retired_at IS NULL) \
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
                has_primary_artwork,
            )| ReleaseRow {
                public_id: PublicId::from_uuid(public_id),
                title,
                kind,
                classification,
                original_year,
                main_artist_id: PublicId::from_uuid(main_artist_id),
                main_artist,
                revision,
                has_primary_artwork,
            },
        )
        .collect())
}

/// Supported Artist browse sort keys.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArtistSort {
    /// Normalized Artist name key.
    Artist,
    /// Record creation time.
    Created,
}

impl ArtistSort {
    /// Parse a published sort token.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "artist" => Some(Self::Artist),
            "created" => Some(Self::Created),
            _ => None,
        }
    }

    /// Stable token used by the cursor and the contract.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Artist => "artist",
            Self::Created => "created",
        }
    }
}

/// Supported Release browse sort keys.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReleaseSort {
    /// Main Artist normalized name key.
    MainArtist,
    /// Release normalized title key.
    Release,
    /// Canonical original year.
    OriginalYear,
    /// Record creation time.
    Created,
    /// Record update time.
    Updated,
}

impl ReleaseSort {
    /// Parse a published sort token.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "mainArtist" => Some(Self::MainArtist),
            "release" => Some(Self::Release),
            "originalYear" => Some(Self::OriginalYear),
            "created" => Some(Self::Created),
            "updated" => Some(Self::Updated),
            _ => None,
        }
    }

    /// Stable token used by the cursor and the contract.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::MainArtist => "mainArtist",
            Self::Release => "release",
            Self::OriginalYear => "originalYear",
            Self::Created => "created",
            Self::Updated => "updated",
        }
    }
}

/// One Artist browse row plus its sort key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArtistListRow {
    /// Summary fields.
    pub artist: ArtistRow,
    /// Epoch milliseconds of record creation.
    pub created_at_ms: i64,
    /// Epoch milliseconds of the last record update.
    pub updated_at_ms: i64,
    /// Value of the selected sort expression.
    pub sort_key: String,
}

/// One Release browse row plus its sort key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleaseListRow {
    /// Summary fields.
    pub release: ReleaseRow,
    /// Epoch milliseconds of record creation.
    pub created_at_ms: i64,
    /// Epoch milliseconds of the last record update.
    pub updated_at_ms: i64,
    /// Value of the selected sort expression.
    pub sort_key: String,
}

type RawArtistList = (Uuid, String, i64, i64, String);
type RawReleaseList = (
    Uuid,
    String,
    String,
    String,
    i16,
    Uuid,
    String,
    i64,
    bool,
    i64,
    i64,
    String,
);

fn artist_sort_expression(sort: ArtistSort) -> &'static str {
    match sort {
        ArtistSort::Artist => "a.name_key",
        ArtistSort::Created => {
            "to_char(a.created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD HH24:MI:SS.US')"
        }
    }
}

fn release_sort_expression(sort: ReleaseSort) -> &'static str {
    match sort {
        ReleaseSort::MainArtist => "a.name_key",
        ReleaseSort::Release => "r.title_key",
        ReleaseSort::OriginalYear => "r.original_year::text",
        ReleaseSort::Created => {
            "to_char(r.created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD HH24:MI:SS.US')"
        }
        ReleaseSort::Updated => {
            "to_char(r.updated_at AT TIME ZONE 'UTC', 'YYYY-MM-DD HH24:MI:SS.US')"
        }
    }
}

/// Resolve an Artist public id to its internal key and current sort key.
///
/// Used to upgrade a legacy UUID-only cursor into the keyset tuple without
/// changing the page the caller asked for.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn artist_cursor(
    pool: &PgPool,
    public_id: Uuid,
    sort: ArtistSort,
) -> Result<Option<(ArtistId, String)>, StoreError> {
    let expression = artist_sort_expression(sort);
    let statement = format!(
        "SELECT a.id, ({expression})::text FROM artist a \
         WHERE a.public_id = $1 AND a.retired_at IS NULL"
    );
    let row: Option<(i64, String)> = sqlx::query_as(sqlx::AssertSqlSafe(statement))
        .bind(public_id)
        .fetch_optional(pool)
        .await?;
    row.map(|(id, key)| {
        let id = ArtistId::new(id).map_err(|error| StoreError::InvalidInput(error.to_string()))?;
        Ok((id, key))
    })
    .transpose()
}

/// Resolve a Release public id to its internal key and current sort key.
///
/// Used to upgrade a legacy UUID-only cursor into the keyset tuple without
/// changing the page the caller asked for.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn release_cursor(
    pool: &PgPool,
    public_id: Uuid,
    sort: ReleaseSort,
) -> Result<Option<(ReleaseId, String)>, StoreError> {
    let expression = release_sort_expression(sort);
    let statement = format!(
        "SELECT r.id, ({expression})::text FROM release r \
         JOIN artist a ON a.id = r.main_artist_id \
         WHERE r.public_id = $1 AND r.retired_at IS NULL"
    );
    let row: Option<(i64, String)> = sqlx::query_as(sqlx::AssertSqlSafe(statement))
        .bind(public_id)
        .fetch_optional(pool)
        .await?;
    row.map(|(id, key)| {
        let id = ReleaseId::new(id).map_err(|error| StoreError::InvalidInput(error.to_string()))?;
        Ok((id, key))
    })
    .transpose()
}

/// List Artists with a stable sort and keyset pagination.
///
/// Every supported sort has the internal Artist key as a deterministic
/// tie-breaker, so equal names or creation times cannot duplicate or omit a row
/// across pages.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn list_artists_sorted(
    pool: &PgPool,
    sort: ArtistSort,
    descending: bool,
    after: Option<(&str, i64)>,
    limit: i64,
) -> Result<Vec<ArtistListRow>, StoreError> {
    let expression = artist_sort_expression(sort);
    let mut qb = sqlx::QueryBuilder::<sqlx::Postgres>::new(
        "SELECT a.public_id, a.display_name, \
                (EXTRACT(EPOCH FROM a.created_at) * 1000)::bigint, \
                (EXTRACT(EPOCH FROM a.updated_at) * 1000)::bigint, (",
    );
    qb.push(expression);
    qb.push(") AS sort_key FROM artist a WHERE a.retired_at IS NULL");
    if let Some((key, id)) = after {
        let comparator = if descending { "<" } else { ">" };
        qb.push(" AND ((");
        qb.push(expression);
        qb.push(") COLLATE \"C\", a.id) ");
        qb.push(comparator);
        qb.push(" (");
        qb.push_bind(key.to_owned());
        qb.push("::text COLLATE \"C\", ");
        qb.push_bind(id);
        qb.push("::bigint)");
    }
    let direction = if descending { "DESC" } else { "ASC" };
    qb.push(" ORDER BY (");
    qb.push(expression);
    qb.push(") COLLATE \"C\" ");
    qb.push(direction);
    qb.push(", a.id ");
    qb.push(direction);
    qb.push(" LIMIT ");
    qb.push_bind(limit);
    let rows: Vec<RawArtistList> = qb.build_query_as().fetch_all(pool).await?;
    Ok(rows
        .into_iter()
        .map(
            |(public_id, display_name, created_at_ms, updated_at_ms, sort_key)| ArtistListRow {
                artist: ArtistRow {
                    public_id: PublicId::from_uuid(public_id),
                    display_name,
                },
                created_at_ms,
                updated_at_ms,
                sort_key,
            },
        )
        .collect())
}

/// List Releases with a stable sort and keyset pagination.
///
/// Every supported sort has the internal Release key as a deterministic
/// tie-breaker, so equal titles, Artists, years or timestamps cannot duplicate
/// or omit a row across pages.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
#[allow(clippy::too_many_lines)] // one bounded projection and sort expression
pub async fn list_releases_sorted(
    pool: &PgPool,
    sort: ReleaseSort,
    descending: bool,
    after: Option<(&str, i64)>,
    limit: i64,
) -> Result<Vec<ReleaseListRow>, StoreError> {
    let expression = release_sort_expression(sort);
    let mut qb = sqlx::QueryBuilder::<sqlx::Postgres>::new(
        "SELECT r.public_id, r.title, r.release_kind, r.classification, r.original_year, \
                a.public_id, a.display_name, r.revision, \
                EXISTS (SELECT 1 FROM artwork w \
                        WHERE w.owner_kind = 'release' \
                          AND w.owner_public_id = r.public_id \
                          AND w.role = 'primary' AND w.retired_at IS NULL), \
                (EXTRACT(EPOCH FROM r.created_at) * 1000)::bigint, \
                (EXTRACT(EPOCH FROM r.updated_at) * 1000)::bigint, (",
    );
    qb.push(expression);
    qb.push(
        ") AS sort_key FROM release r JOIN artist a ON a.id = r.main_artist_id \
         WHERE r.retired_at IS NULL",
    );
    if let Some((key, id)) = after {
        let comparator = if descending { "<" } else { ">" };
        qb.push(" AND ((");
        qb.push(expression);
        qb.push(") COLLATE \"C\", r.id) ");
        qb.push(comparator);
        qb.push(" (");
        qb.push_bind(key.to_owned());
        qb.push("::text COLLATE \"C\", ");
        qb.push_bind(id);
        qb.push("::bigint)");
    }
    let direction = if descending { "DESC" } else { "ASC" };
    qb.push(" ORDER BY (");
    qb.push(expression);
    qb.push(") COLLATE \"C\" ");
    qb.push(direction);
    qb.push(", r.id ");
    qb.push(direction);
    qb.push(" LIMIT ");
    qb.push_bind(limit);
    let rows: Vec<RawReleaseList> = qb.build_query_as().fetch_all(pool).await?;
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
                has_primary_artwork,
                created_at_ms,
                updated_at_ms,
                sort_key,
            )| ReleaseListRow {
                release: ReleaseRow {
                    public_id: PublicId::from_uuid(public_id),
                    title,
                    kind,
                    classification,
                    original_year,
                    main_artist_id: PublicId::from_uuid(main_artist_id),
                    main_artist,
                    revision,
                    has_primary_artwork,
                },
                created_at_ms,
                updated_at_ms,
                sort_key,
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
            context: None,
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
                a.public_id, a.display_name, r.id, r.revision, \
                EXISTS (SELECT 1 FROM artwork w \
                        WHERE w.owner_kind = 'release' \
                          AND w.owner_public_id = r.public_id \
                          AND w.role = 'primary' AND w.retired_at IS NULL) \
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
        has_primary_artwork,
    )) = row
    else {
        return Ok(None);
    };
    let memberships: Vec<RawMembership> = sqlx::query_as(
        "SELECT m.public_id, m.disc_number, m.position, m.is_addition, m.display_title, \
                t.public_id, t.title, a.duration_ms \
         FROM release_membership m JOIN track t ON t.id = m.track_id \
         LEFT JOIN media_asset a ON a.id = t.preferred_asset_id \
         WHERE m.release_id = $1 ORDER BY m.disc_number, m.position, m.id",
    )
    .bind(release_id)
    .fetch_all(pool)
    .await?;
    let aliases: Vec<(Uuid, String, String)> = sqlx::query_as(
        "SELECT public_id, name, scope FROM release_alias WHERE release_id = $1 \
         ORDER BY scope, name_key, id LIMIT 100",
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
            has_primary_artwork,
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
                    duration_ms,
                )| MembershipRow {
                    public_id: PublicId::from_uuid(public_id),
                    disc_number,
                    position,
                    is_addition,
                    display_title,
                    track_id: PublicId::from_uuid(track_id),
                    track_title,
                    duration_ms,
                },
            )
            .collect(),
        aliases: aliases
            .into_iter()
            .map(|(public_id, name, scope)| ReleaseAliasSummary {
                public_id,
                name,
                scope,
            })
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
                          AND a.lifecycle_state = 'available'), \
                t.revision, t.sort_title, t.comment, t.bpm \
         FROM track t \
         LEFT JOIN media_asset a ON a.id = t.preferred_asset_id \
         WHERE t.public_id = $1 AND t.retired_at IS NULL",
    )
    .bind(public_id)
    .bind(account)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(
        |(
            public_id,
            title,
            duration_ms,
            favorite,
            asset,
            format,
            digest,
            playable,
            revision,
            sort_title,
            comment,
            bpm,
        )| {
            TrackDetailRow {
                track: TrackRow {
                    public_id: PublicId::from_uuid(public_id),
                    title,
                    duration_ms,
                    favorite,
                    context: None,
                },
                preferred_asset_id: asset.map(PublicId::from_uuid),
                preferred_format: format,
                preferred_digest: digest,
                playable,
                revision,
                sort_title,
                comment,
                bpm,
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
                a.public_id, a.display_name, r.revision, \
                EXISTS (SELECT 1 FROM artwork w \
                        WHERE w.owner_kind = 'release' \
                          AND w.owner_public_id = r.public_id \
                          AND w.role = 'primary' AND w.retired_at IS NULL) \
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
                    a.public_id, a.display_name, r.revision, \
                    EXISTS (SELECT 1 FROM artwork w \
                            WHERE w.owner_kind = 'release' \
                              AND w.owner_public_id = r.public_id \
                              AND w.role = 'primary' AND w.retired_at IS NULL) \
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
                    has_primary_artwork,
                )| ReleaseRow {
                    public_id: PublicId::from_uuid(public_id),
                    title,
                    kind,
                    classification,
                    original_year,
                    main_artist_id: PublicId::from_uuid(main_artist_id),
                    main_artist,
                    revision,
                    has_primary_artwork,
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
                context: None,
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
            context: None,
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
                    context: None,
                },
            )
        })
        .collect();
    Ok(ids.iter().filter_map(|id| by_id.remove(id)).collect())
}

/// Representative display context for a bounded list of Track public ids.
///
/// This is one bounded query for the whole page (never one query per Track). The
/// Artist projection prefers a `primary_artist` credit and then credit position;
/// the Release projection prefers a non-addition membership and then the same
/// stable Release order used by [`track_memberships`].
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn track_context(
    pool: &PgPool,
    track_ids: &[Uuid],
) -> Result<std::collections::HashMap<Uuid, TrackContextRow>, StoreError> {
    if track_ids.is_empty() {
        return Ok(std::collections::HashMap::new());
    }
    let rows: Vec<RawTrackContext> = sqlx::query_as(
        "SELECT t.public_id, artist.public_id, artist.display_name, \
                release.public_id, release.title, release.original_year \
         FROM track t \
         LEFT JOIN LATERAL ( \
             SELECT ar.public_id, ar.display_name \
             FROM track_artist_credit c JOIN artist ar ON ar.id = c.artist_id \
             WHERE c.track_id = t.id AND ar.retired_at IS NULL \
             ORDER BY (c.role = 'primary_artist') DESC, c.position, c.id LIMIT 1 \
         ) artist ON TRUE \
         LEFT JOIN LATERAL ( \
             SELECT r.public_id, r.title, r.original_year \
             FROM release_membership m JOIN release r ON r.id = m.release_id \
             WHERE m.track_id = t.id AND r.retired_at IS NULL \
             ORDER BY m.is_addition, r.id, m.disc_number, m.position, m.id LIMIT 1 \
         ) release ON TRUE \
         WHERE t.public_id = ANY($1) AND t.retired_at IS NULL",
    )
    .bind(track_ids)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(
            |(track, artist_id, artist_name, release_id, release_title, release_year)| {
                (
                    track,
                    TrackContextRow {
                        artist_id: artist_id.map(PublicId::from_uuid),
                        artist_name,
                        release_id: release_id.map(PublicId::from_uuid),
                        release_title,
                        release_year,
                    },
                )
            },
        )
        .collect())
}

/// Fill [`TrackRow::context`] for a whole page with one extra query.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn fill_track_context(pool: &PgPool, rows: &mut [TrackRow]) -> Result<(), StoreError> {
    let ids: Vec<Uuid> = rows.iter().map(|row| row.public_id.as_uuid()).collect();
    let mut context = track_context(pool, &ids).await?;
    for row in rows {
        row.context = context.remove(&row.public_id.as_uuid());
    }
    Ok(())
}

/// Representative Release that has current primary artwork for a Track.
///
/// The representative non-addition membership wins; an addition is the bounded
/// fallback. Returns `None` when no containing Release has artwork.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn representative_release_with_artwork(
    pool: &PgPool,
    track_public: Uuid,
) -> Result<Option<PublicId<kind::Release>>, StoreError> {
    let row: Option<(Uuid,)> = sqlx::query_as(
        "SELECT r.public_id \
         FROM release_membership m \
         JOIN release r ON r.id = m.release_id \
         JOIN track t ON t.id = m.track_id \
         WHERE t.public_id = $1 AND t.retired_at IS NULL AND r.retired_at IS NULL \
           AND EXISTS (SELECT 1 FROM artwork a \
                       WHERE a.owner_kind = 'release' \
                         AND a.owner_public_id = r.public_id \
                         AND a.role = 'primary' AND a.retired_at IS NULL) \
         ORDER BY m.is_addition, r.id, m.disc_number, m.position, m.id LIMIT 1",
    )
    .bind(track_public)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(|(release,)| PublicId::from_uuid(release)))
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

// ------------------------------------------------------------------------- //
// PROD-03 — self-contained Artist and Track relationship read models
// ------------------------------------------------------------------------- //

/// One Artist alias projection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArtistAliasRow {
    /// Alias display text.
    pub name: String,
    /// Scope namespace.
    pub scope: String,
}

/// Self-contained Artist detail.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArtistDetailRow {
    /// Public identifier.
    pub public_id: PublicId<kind::Artist>,
    /// Display name.
    pub display_name: String,
    /// Artist kind.
    pub kind: String,
    /// Optional sort name.
    pub sort_name: Option<String>,
    /// Optimistic revision for conditional editorial updates.
    pub revision: i64,
    /// Active aliases, bounded.
    pub aliases: Vec<ArtistAliasRow>,
    /// Number of Releases where the Artist is main or credited.
    pub release_count: i64,
    /// Number of Track credit rows for the Artist.
    pub track_credit_count: i64,
}

/// Read one Artist with bounded relationship inventory.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn artist_detail(
    pool: &PgPool,
    public_id: Uuid,
) -> Result<Option<ArtistDetailRow>, StoreError> {
    let row: Option<RawArtistDetail> = sqlx::query_as(
        "SELECT a.public_id, a.display_name, a.kind, a.sort_name, a.revision, \
                (SELECT count(*) FROM release r \
                   WHERE r.retired_at IS NULL AND (r.main_artist_id = a.id \
                     OR EXISTS (SELECT 1 FROM release_credit c WHERE c.release_id = r.id \
                                  AND c.artist_id = a.id)))::bigint, \
                (SELECT count(*) FROM track_artist_credit c JOIN track t ON t.id = c.track_id \
                   WHERE c.artist_id = a.id AND t.retired_at IS NULL)::bigint \
         FROM artist a WHERE a.public_id = $1 AND a.retired_at IS NULL",
    )
    .bind(public_id)
    .fetch_optional(pool)
    .await?;
    let Some((public_id, display_name, kind, sort_name, revision, release_count, track_count)) =
        row
    else {
        return Ok(None);
    };
    let artist_key: (i64,) = sqlx::query_as("SELECT id FROM artist WHERE public_id = $1")
        .bind(public_id)
        .fetch_one(pool)
        .await?;
    let aliases: Vec<(String, String)> = sqlx::query_as(
        "SELECT name, scope FROM artist_alias WHERE artist_id = $1 \
         ORDER BY scope, name_key, id LIMIT 100",
    )
    .bind(artist_key.0)
    .fetch_all(pool)
    .await?;
    Ok(Some(ArtistDetailRow {
        public_id: PublicId::from_uuid(public_id),
        display_name,
        kind,
        sort_name,
        revision,
        aliases: aliases
            .into_iter()
            .map(|(name, scope)| ArtistAliasRow { name, scope })
            .collect(),
        release_count,
        track_credit_count: track_count,
    }))
}

/// Releases where an Artist is the main Artist or an additional credit.
///
/// Ordering is stable identity order with a public-id cursor so a cold Artist
/// link can page large discographies without relying on earlier navigation.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn artist_releases(
    pool: &PgPool,
    artist_public: Uuid,
    after: Option<Uuid>,
    limit: i64,
) -> Result<Vec<ReleaseRow>, StoreError> {
    artist_releases_filtered(pool, artist_public, after, limit, false).await
}

/// Releases where an Artist is the main Artist or an explicit credit, with an
/// optional server-side missing-front filter. The missing predicate is applied
/// before the page bound so pagination covers the whole subset rather than the
/// visible page.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn artist_releases_filtered(
    pool: &PgPool,
    artist_public: Uuid,
    after: Option<Uuid>,
    limit: i64,
    missing_only: bool,
) -> Result<Vec<ReleaseRow>, StoreError> {
    let rows: Vec<RawRelease> = sqlx::query_as(
        "SELECT r.public_id, r.title, r.release_kind, r.classification, r.original_year, \
                a.public_id, a.display_name, r.revision, \
                EXISTS (SELECT 1 FROM artwork w \
                        WHERE w.owner_kind = 'release' \
                          AND w.owner_public_id = r.public_id \
                          AND w.role = 'primary' AND w.purpose = 'front' \
                          AND w.retired_at IS NULL) \
         FROM release r JOIN artist a ON a.id = r.main_artist_id \
         WHERE r.retired_at IS NULL AND (r.main_artist_id = (SELECT id FROM artist \
                WHERE public_id = $1) \
           OR EXISTS (SELECT 1 FROM release_credit c WHERE c.release_id = r.id \
                        AND c.artist_id = (SELECT id FROM artist WHERE public_id = $1))) \
           AND ($2::uuid IS NULL OR EXISTS ( \
                SELECT 1 FROM release cur \
                 WHERE cur.public_id = $2 \
                   AND (r.original_year < cur.original_year \
                        OR (r.original_year = cur.original_year AND r.title_key > cur.title_key) \
                        OR (r.original_year = cur.original_year AND r.title_key = cur.title_key AND r.id > cur.id)) \
               )) \
           AND (NOT $4::bool OR NOT EXISTS (SELECT 1 FROM artwork w \
                WHERE w.owner_kind = 'release' AND w.owner_public_id = r.public_id \
                  AND w.role = 'primary' AND w.purpose = 'front' AND w.retired_at IS NULL)) \
         ORDER BY r.original_year DESC, r.title_key ASC, r.id ASC LIMIT $3",
    )
    .bind(artist_public)
    .bind(after)
    .bind(limit)
    .bind(missing_only)
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(release_row_from).collect())
}

fn release_row_from(
    (
        public_id,
        title,
        kind,
        classification,
        original_year,
        main_artist_id,
        main_artist,
        revision,
        has_primary_artwork,
    ): RawRelease,
) -> ReleaseRow {
    ReleaseRow {
        public_id: PublicId::from_uuid(public_id),
        title,
        kind,
        classification,
        original_year,
        main_artist_id: PublicId::from_uuid(main_artist_id),
        main_artist,
        revision,
        has_primary_artwork,
    }
}

/// One Track credit projection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrackCreditRow {
    /// Credited Artist public id.
    pub artist_id: PublicId<kind::Artist>,
    /// Credited Artist display name.
    pub artist_name: String,
    /// Credit role.
    pub role: String,
    /// Position within the role.
    pub position: i16,
    /// Retained source billing text.
    pub billing_text: Option<String>,
}

/// One Release membership projection for a Track.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrackMembershipRow {
    /// Membership public id.
    pub public_id: PublicId<kind::Membership>,
    /// Owning Release public id.
    pub release_id: PublicId<kind::Release>,
    /// Owning Release title.
    pub release_title: String,
    /// Release kind.
    pub release_kind: String,
    /// Disc number.
    pub disc_number: i16,
    /// Position.
    pub position: i16,
    /// Whether this is an accepted addition.
    pub is_addition: bool,
    /// Contextual display-title override.
    pub display_title: Option<String>,
    /// Owning Release canonical original year.
    pub release_year: i16,
    /// Owning Release optimistic revision.
    pub release_revision: i64,
    /// Owning Release main Artist public id.
    pub release_main_artist_id: PublicId<kind::Artist>,
    /// Owning Release main Artist display name.
    pub release_main_artist_name: String,
}

/// Credits for one Track, ordered by role then position.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn track_credits(
    pool: &PgPool,
    track_public: Uuid,
    limit: i64,
) -> Result<Vec<TrackCreditRow>, StoreError> {
    let rows: Vec<(Uuid, String, String, i16, Option<String>)> = sqlx::query_as(
        "SELECT a.public_id, a.display_name, c.role, c.position, c.billing_text \
         FROM track_artist_credit c JOIN artist a ON a.id = c.artist_id \
         JOIN track t ON t.id = c.track_id \
         WHERE t.public_id = $1 AND t.retired_at IS NULL \
         ORDER BY c.role, c.position, c.id LIMIT $2",
    )
    .bind(track_public)
    .bind(limit)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(
            |(artist_id, artist_name, role, position, billing_text)| TrackCreditRow {
                artist_id: PublicId::from_uuid(artist_id),
                artist_name,
                role,
                position,
                billing_text,
            },
        )
        .collect())
}

/// Release memberships for one Track, ordered by Release then position.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn track_memberships(
    pool: &PgPool,
    track_public: Uuid,
    limit: i64,
) -> Result<Vec<TrackMembershipRow>, StoreError> {
    let rows: Vec<RawTrackMembership> = sqlx::query_as(
        "SELECT m.public_id, r.public_id, r.title, r.release_kind, m.disc_number, m.position, \
                m.is_addition, m.display_title, r.original_year, r.revision, \
                ar.public_id, ar.display_name \
         FROM release_membership m JOIN release r ON r.id = m.release_id \
         JOIN artist ar ON ar.id = r.main_artist_id \
         JOIN track t ON t.id = m.track_id \
         WHERE t.public_id = $1 AND t.retired_at IS NULL AND r.retired_at IS NULL \
         ORDER BY r.id, m.disc_number, m.position, m.id LIMIT $2",
    )
    .bind(track_public)
    .bind(limit)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(
            |(
                public_id,
                release_id,
                release_title,
                release_kind,
                disc_number,
                position,
                is_addition,
                display_title,
                release_year,
                release_revision,
                release_main_artist_id,
                release_main_artist_name,
            )| TrackMembershipRow {
                public_id: PublicId::from_uuid(public_id),
                release_id: PublicId::from_uuid(release_id),
                release_title,
                release_kind,
                disc_number,
                position,
                is_addition,
                display_title,
                release_year,
                release_revision,
                release_main_artist_id: PublicId::from_uuid(release_main_artist_id),
                release_main_artist_name,
            },
        )
        .collect())
}

/// Total Release memberships for a Track (bounded detail is a separate page).
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn track_membership_count(pool: &PgPool, track_public: Uuid) -> Result<i64, StoreError> {
    let (count,): (i64,) = sqlx::query_as(
        "SELECT count(*)::bigint FROM release_membership m JOIN track t ON t.id = m.track_id \
         WHERE t.public_id = $1 AND t.retired_at IS NULL",
    )
    .bind(track_public)
    .fetch_one(pool)
    .await?;
    Ok(count)
}

// ------------------------------------------------------------------------- //
// PROD-04 — bounded server-side Track filtering and stable sorting
// ------------------------------------------------------------------------- //

/// Supported Track browse sort keys.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrackSort {
    /// Canonical title key.
    Title,
    /// First credited performance Artist name key.
    Artist,
    /// First Release title key.
    Release,
    /// First Release original year.
    Year,
}

impl TrackSort {
    /// Parse a published sort token.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "title" => Some(Self::Title),
            "artist" => Some(Self::Artist),
            "release" => Some(Self::Release),
            "year" => Some(Self::Year),
            _ => None,
        }
    }

    /// Stable token used by the cursor and the contract.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Title => "title",
            Self::Artist => "artist",
            Self::Release => "release",
            Self::Year => "year",
        }
    }
}

/// One validated Track browse query.
#[derive(Debug, Clone)]
pub struct TrackBrowse<'a> {
    /// Title substring.
    pub title: Option<&'a str>,
    /// Credited Artist substring.
    pub artist: Option<&'a str>,
    /// Release title substring.
    pub release: Option<&'a str>,
    /// Canonical genre substring.
    pub genre: Option<&'a str>,
    /// Release original year.
    pub year: Option<i16>,
    /// Sort key.
    pub sort: TrackSort,
    /// Descending order.
    pub descending: bool,
    /// Cursor sort key from the previous page.
    pub after_key: Option<String>,
    /// Internal cursor Track key from the previous page.
    pub after_id: Option<i64>,
    /// Page size (1..=100).
    pub limit: i64,
}

/// One Track browse row plus its sort key for the next cursor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrackBrowseRow {
    /// Summary fields.
    pub track: TrackRow,
    /// Value of the selected sort expression.
    pub sort_key: String,
}

fn like_pattern(value: &str) -> Result<String, StoreError> {
    let key = melodee_domain::text::search_key(value).ok_or_else(|| {
        StoreError::InvalidInput("a filter value has no usable search key".to_owned())
    })?;
    Ok(format!(
        "%{}%",
        key.as_str()
            .replace('\\', "\\\\")
            .replace('%', "\\%")
            .replace('_', "\\_")
    ))
}

fn track_sort_expression(sort: TrackSort) -> &'static str {
    match sort {
        TrackSort::Title => "t.title_key",
        TrackSort::Artist => {
            "COALESCE((SELECT ar.name_key FROM track_artist_credit c \
               JOIN artist ar ON ar.id = c.artist_id WHERE c.track_id = t.id \
               ORDER BY (c.role = 'primary_artist') DESC, c.position, c.id LIMIT 1), '')"
        }
        TrackSort::Release => {
            "COALESCE((SELECT r.title_key FROM release_membership m \
               JOIN release r ON r.id = m.release_id WHERE m.track_id = t.id \
               AND r.retired_at IS NULL \
               ORDER BY m.disc_number, m.position, m.id LIMIT 1), '')"
        }
        TrackSort::Year => {
            "COALESCE((SELECT r.original_year::text FROM release_membership m \
               JOIN release r ON r.id = m.release_id WHERE m.track_id = t.id \
               AND r.retired_at IS NULL \
               ORDER BY m.disc_number, m.position, m.id LIMIT 1), '')"
        }
    }
}

/// Compute the current sort key for one Track.
///
/// Used to upgrade a legacy UUID-only cursor (the 1.0.x wire format) into the
/// keyset tuple without changing the page the caller asked for.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn track_sort_key(
    pool: &PgPool,
    track_id: i64,
    sort: TrackSort,
) -> Result<Option<String>, StoreError> {
    let expression = track_sort_expression(sort);
    let statement = format!("SELECT ({expression})::text FROM track t WHERE t.id = $1");
    sqlx::query_scalar::<_, String>(sqlx::AssertSqlSafe(statement))
        .bind(track_id)
        .fetch_optional(pool)
        .await
        .map_err(StoreError::Database)
}

/// List Tracks against the full catalog with server-side filters, a stable sort
/// and a keyset cursor.
///
/// Every supported sort has the internal Track key as a deterministic
/// tie-breaker, so equal titles/Artists/Releases/years cannot duplicate or omit
/// a row across pages.
///
/// # Errors
/// Returns [`StoreError::InvalidInput`] for an unusable filter and
/// [`StoreError`] for database failure.
pub async fn list_tracks_filtered(
    pool: &PgPool,
    account: i64,
    browse: &TrackBrowse<'_>,
) -> Result<Vec<TrackBrowseRow>, StoreError> {
    let title = browse.title.map(like_pattern).transpose()?;
    let artist = browse.artist.map(like_pattern).transpose()?;
    let release = browse.release.map(like_pattern).transpose()?;
    let genre = browse.genre.map(like_pattern).transpose()?;
    let expression = track_sort_expression(browse.sort);
    let mut qb = sqlx::QueryBuilder::<sqlx::Postgres>::new(
        "SELECT t.public_id, t.title, a.duration_ms, EXISTS (SELECT 1 FROM track_favorite f \
           WHERE f.track_id = t.id AND f.account_id = ",
    );
    qb.push_bind(account);
    qb.push(") AS favorite, (");
    qb.push(expression);
    qb.push(
        ") AS sort_key FROM track t \
             LEFT JOIN media_asset a ON a.id = t.preferred_asset_id \
             WHERE t.retired_at IS NULL",
    );
    if let Some(pattern) = title {
        qb.push(" AND t.title_key LIKE ");
        qb.push_bind(pattern);
        qb.push(" ESCAPE '\\'");
    }
    if let Some(pattern) = artist {
        qb.push(
            " AND EXISTS (SELECT 1 FROM track_artist_credit c2 \
               JOIN artist ar2 ON ar2.id = c2.artist_id \
               WHERE c2.track_id = t.id AND ar2.retired_at IS NULL \
                 AND ar2.name_key LIKE ",
        );
        qb.push_bind(pattern);
        qb.push(" ESCAPE '\\')");
    }
    if let Some(pattern) = release {
        qb.push(
            " AND EXISTS (SELECT 1 FROM release_membership m2 \
               JOIN release r2 ON r2.id = m2.release_id \
               WHERE m2.track_id = t.id AND r2.retired_at IS NULL AND r2.title_key LIKE ",
        );
        qb.push_bind(pattern);
        qb.push(" ESCAPE '\\')");
    }
    if let Some(pattern) = genre {
        qb.push(
            " AND EXISTS (SELECT 1 FROM track_genre g2 JOIN genre ge ON ge.id = g2.genre_id \
               WHERE g2.track_id = t.id AND ge.name_key LIKE ",
        );
        qb.push_bind(pattern);
        qb.push(" ESCAPE '\\')");
    }
    if let Some(year) = browse.year {
        qb.push(
            " AND EXISTS (SELECT 1 FROM release_membership m3 \
               JOIN release r3 ON r3.id = m3.release_id WHERE m3.track_id = t.id \
                 AND r3.retired_at IS NULL AND r3.original_year = ",
        );
        qb.push_bind(year);
        qb.push(")");
    }
    if let (Some(key), Some(id)) = (browse.after_key.as_ref(), browse.after_id) {
        let comparator = if browse.descending { "<" } else { ">" };
        qb.push(" AND ((");
        qb.push(expression);
        qb.push(") COLLATE \"C\", t.id) ");
        qb.push(comparator);
        qb.push(" (");
        qb.push_bind(key.clone());
        qb.push("::text COLLATE \"C\", ");
        qb.push_bind(id);
        qb.push("::bigint)");
    }
    let direction = if browse.descending { "DESC" } else { "ASC" };
    qb.push(" ORDER BY (");
    qb.push(expression);
    qb.push(") COLLATE \"C\" ");
    qb.push(direction);
    qb.push(", t.id ");
    qb.push(direction);
    qb.push(" LIMIT ");
    qb.push_bind(browse.limit);
    let rows: Vec<(Uuid, String, Option<i64>, bool, String)> =
        qb.build_query_as().fetch_all(pool).await?;
    Ok(rows
        .into_iter()
        .map(
            |(public_id, title, duration_ms, favorite, sort_key)| TrackBrowseRow {
                track: TrackRow {
                    public_id: PublicId::from_uuid(public_id),
                    title,
                    duration_ms,
                    favorite,
                    context: None,
                },
                sort_key,
            },
        )
        .collect())
}

// ------------------------------------------------------------------------- //
// PROD-05 — native search continuation
// ------------------------------------------------------------------------- //

/// One per-type search continuation position.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchCursor {
    /// Relevance rank (0 exact, 1 prefix, 2 substring).
    pub rank: i32,
    /// Normalized sort key of the last row.
    pub key: String,
    /// Public id of the last row.
    pub id: Uuid,
}

/// Search result totals for one query, independent of page size and cursors.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SearchCounts {
    /// Total matching Artists.
    pub artists: i64,
    /// Total matching Releases.
    pub releases: i64,
    /// Total matching Tracks.
    pub tracks: i64,
}

/// One search page with an optional continuation per type.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchPage {
    /// Matching Artists.
    pub artists: Vec<ArtistRow>,
    /// Matching Releases.
    pub releases: Vec<ReleaseRow>,
    /// Matching Tracks.
    pub tracks: Vec<TrackRow>,
    /// Continuation for Artists when more matches exist.
    pub next_artists: Option<SearchCursor>,
    /// Continuation for Releases when more matches exist.
    pub next_releases: Option<SearchCursor>,
    /// Continuation for Tracks when more matches exist.
    pub next_tracks: Option<SearchCursor>,
    /// Complete per-type match totals for this query.
    pub counts: SearchCounts,
}

fn search_patterns(key: &str) -> (String, String, String) {
    let escaped = key
        .replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_");
    (
        format!("%{escaped}%"),
        format!("{escaped}%"),
        format!("%{escaped}%"),
    )
}

type RawSearchArtist = (Uuid, String, String, i32);
type RawSearchRelease = (
    Uuid,
    String,
    String,
    String,
    i16,
    Uuid,
    String,
    i64,
    bool,
    String,
    i32,
);
type RawSearchTrack = (Uuid, String, Option<i64>, bool, String, i32);

/// Explicit allowlist of `artist_alias.scope` values eligible for listener-facing
/// Artist search (ADR-0063 §4.5). Arbitrary future internal scopes are excluded.
pub const LISTENER_SEARCH_ALIAS_SCOPES: &[&str] = &[
    "ingestion",
    "canonical",
    "historical",
    "editorial",
    "musicbrainz",
];

/// Maximum number of `rank 0..2` seed Artists used for 1-hop verified relationship expansion.
pub const RELATIONSHIP_SEARCH_MAX_SEEDS: i64 = 20;
/// Maximum number of verified related Artists expanded per seed Artist.
pub const RELATIONSHIP_SEARCH_MAX_PER_SEED: i64 = 25;
/// Maximum number of unique relationship-only (`rank 4`) Artists added to one search query.
pub const RELATIONSHIP_SEARCH_MAX_RELATED_RESULTS: i64 = 50;

/// Deterministic, bounded, 1-hop relationship-aware Artist search (ADR-0063 §4.5).
///
/// Ranking tiers (deduplicated per canonical `artist.id` by `MIN(rank)`):
/// - `0`: exact canonical `artist.name_key`
/// - `1`: exact allowlisted, unambiguous `artist_alias.name_key`
/// - `2`: direct `artist.name_key` prefix match
/// - `3`: direct `artist.name_key` substring match (when `allow_substring` is true)
/// - `4`: direct 1-hop `verified` `artist_relationship` from `rank 0..2` seeds only
///
/// Expansion limits (`20` seeds, `25` per seed, `50` unique relationship-only results)
/// apply exclusively to `rank 4` and never truncate direct (`rank 0..3`) results.
#[allow(clippy::too_many_lines)]
async fn search_artists_page(
    pool: &PgPool,
    key: &str,
    prefix: &str,
    pattern: &str,
    allow_substring: bool,
    limit: i64,
    cursor: Option<&SearchCursor>,
) -> Result<(Vec<ArtistRow>, Option<SearchCursor>), StoreError> {
    let rows: Vec<RawSearchArtist> = sqlx::query_as(
        "WITH unambiguous_aliases AS ( \
           SELECT al.name_key, min(al.artist_id) AS artist_id \
           FROM artist_alias al \
           JOIN artist a ON a.id = al.artist_id \
           WHERE a.retired_at IS NULL \
             AND al.scope = ANY($9::text[]) \
             AND al.name_key = $1 \
           GROUP BY al.name_key, al.scope \
           HAVING count(DISTINCT al.artist_id) = 1 \
         ), \
         direct_raw AS ( \
           SELECT a.id, a.public_id, a.display_name, a.name_key, \
                  CASE WHEN a.name_key = $1 THEN 0 \
                       WHEN a.name_key LIKE $2 ESCAPE '\\' THEN 2 ELSE 3 END AS rank \
           FROM artist a \
           WHERE a.retired_at IS NULL \
             AND (a.name_key = $1 OR a.name_key LIKE $2 ESCAPE '\\' \
                  OR ($3::bool AND a.name_key LIKE $4 ESCAPE '\\')) \
           UNION ALL \
           SELECT a.id, a.public_id, a.display_name, a.name_key, 1 AS rank \
           FROM unambiguous_aliases ua \
           JOIN artist a ON a.id = ua.artist_id \
           WHERE a.retired_at IS NULL \
         ), \
         direct_dedup AS ( \
           SELECT id, public_id, display_name, name_key, min(rank)::int AS rank \
           FROM direct_raw \
           GROUP BY id, public_id, display_name, name_key \
         ), \
         seeds AS ( \
           SELECT id \
           FROM direct_dedup \
           WHERE rank <= 2 \
           ORDER BY rank ASC, name_key COLLATE \"C\" ASC, public_id ASC \
           LIMIT 20 \
         ), \
         per_seed_rel AS ( \
           SELECT s.id AS seed_id, a.id, a.public_id, a.display_name, a.name_key, \
                  ROW_NUMBER() OVER ( \
                    PARTITION BY s.id \
                    ORDER BY a.name_key COLLATE \"C\" ASC, a.public_id ASC \
                  ) AS rn \
           FROM seeds s \
           JOIN ( \
             SELECT r.source_artist_id AS seed_id, r.target_artist_id AS related_id \
             FROM artist_relationship r \
             WHERE r.verification_status = 'verified' \
             UNION \
             SELECT r.target_artist_id AS seed_id, r.source_artist_id AS related_id \
             FROM artist_relationship r \
             WHERE r.verification_status = 'verified' \
           ) edges ON edges.seed_id = s.id \
           JOIN artist a ON a.id = edges.related_id \
           WHERE a.retired_at IS NULL AND a.system_key IS NULL \
         ), \
         related_only AS ( \
           SELECT id, public_id, display_name, name_key, 4 AS rank \
           FROM per_seed_rel \
           WHERE rn <= 25 \
             AND id NOT IN (SELECT id FROM direct_dedup) \
           GROUP BY id, public_id, display_name, name_key \
           ORDER BY name_key COLLATE \"C\" ASC, public_id ASC \
           LIMIT 50 \
         ), \
         combined AS ( \
           SELECT public_id, display_name, name_key, rank FROM direct_dedup \
           UNION ALL \
           SELECT public_id, display_name, name_key, rank FROM related_only \
         ) \
         SELECT public_id, display_name, name_key, rank \
         FROM combined \
         WHERE ($5::int IS NULL OR (rank, name_key COLLATE \"C\", public_id) > ($5, $6::text COLLATE \"C\", $7::uuid)) \
         ORDER BY rank ASC, name_key COLLATE \"C\" ASC, public_id ASC \
         LIMIT $8",
    )
    .bind(key)
    .bind(prefix)
    .bind(allow_substring)
    .bind(pattern)
    .bind(cursor.map(|cursor| cursor.rank))
    .bind(cursor.map(|cursor| cursor.key.clone()))
    .bind(cursor.map(|cursor| cursor.id))
    .bind(limit)
    .bind(LISTENER_SEARCH_ALIAS_SCOPES)
    .fetch_all(pool)
    .await?;
    let next = rows.last().map(|(_, _, key, rank)| SearchCursor {
        rank: *rank,
        key: key.clone(),
        id: rows.last().map_or_default(|row| row.0),
    });
    let items: Vec<ArtistRow> = rows
        .into_iter()
        .map(|(public_id, display_name, _, _)| ArtistRow {
            public_id: PublicId::from_uuid(public_id),
            display_name,
        })
        .collect();
    let next = (i64::try_from(items.len()).unwrap_or(i64::MAX) >= limit)
        .then_some(next)
        .flatten();
    Ok((items, next))
}

/// Centralized deterministic Artist search returning canonical public IDs in rank order
/// for protocol compatibility adapters (`OpenSubsonic` `search3`, Jellyfin `MusicArtist`).
///
/// Excludes system Artists (`system_key IS NOT NULL`) and retired Artists, applies the
/// exact same ADR-0063 ranking, alias allowlist, and bounded 1-hop verified relationship
/// expansion as Native `/api/v1/search`.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn search_artist_ids_ranked(
    pool: &PgPool,
    raw_query: &str,
    limit: i64,
    offset: i64,
) -> Result<Vec<Uuid>, StoreError> {
    let Some(key) = melodee_domain::text::search_key(raw_query) else {
        return Ok(Vec::new());
    };
    let key_str = key.as_str();
    if key_str.is_empty() || limit <= 0 {
        return Ok(Vec::new());
    }
    let (pattern, prefix, _) = search_patterns(key_str);
    let allow_substring = key_str.split_whitespace().count() < 3;
    let rows: Vec<(Uuid,)> = sqlx::query_as(
        "WITH unambiguous_aliases AS ( \
           SELECT al.name_key, min(al.artist_id) AS artist_id \
           FROM artist_alias al \
           JOIN artist a ON a.id = al.artist_id \
           WHERE a.retired_at IS NULL AND a.system_key IS NULL \
             AND al.scope = ANY($7::text[]) \
             AND al.name_key = $1 \
           GROUP BY al.name_key, al.scope \
           HAVING count(DISTINCT al.artist_id) = 1 \
         ), \
         direct_raw AS ( \
           SELECT a.id, a.public_id, a.name_key, \
                  CASE WHEN a.name_key = $1 THEN 0 \
                       WHEN a.name_key LIKE $2 ESCAPE '\\' THEN 2 ELSE 3 END AS rank \
           FROM artist a \
           WHERE a.retired_at IS NULL AND a.system_key IS NULL \
             AND (a.name_key = $1 OR a.name_key LIKE $2 ESCAPE '\\' \
                  OR ($3::bool AND a.name_key LIKE $4 ESCAPE '\\')) \
           UNION ALL \
           SELECT a.id, a.public_id, a.name_key, 1 AS rank \
           FROM unambiguous_aliases ua \
           JOIN artist a ON a.id = ua.artist_id \
           WHERE a.retired_at IS NULL AND a.system_key IS NULL \
         ), \
         direct_dedup AS ( \
           SELECT id, public_id, name_key, min(rank)::int AS rank \
           FROM direct_raw \
           GROUP BY id, public_id, name_key \
         ), \
         seeds AS ( \
           SELECT id \
           FROM direct_dedup \
           WHERE rank <= 2 \
           ORDER BY rank ASC, name_key COLLATE \"C\" ASC, public_id ASC \
           LIMIT 20 \
         ), \
         per_seed_rel AS ( \
           SELECT s.id AS seed_id, a.id, a.public_id, a.name_key, \
                  ROW_NUMBER() OVER ( \
                    PARTITION BY s.id \
                    ORDER BY a.name_key COLLATE \"C\" ASC, a.public_id ASC \
                  ) AS rn \
           FROM seeds s \
           JOIN ( \
             SELECT r.source_artist_id AS seed_id, r.target_artist_id AS related_id \
             FROM artist_relationship r \
             WHERE r.verification_status = 'verified' \
             UNION \
             SELECT r.target_artist_id AS seed_id, r.source_artist_id AS related_id \
             FROM artist_relationship r \
             WHERE r.verification_status = 'verified' \
           ) edges ON edges.seed_id = s.id \
           JOIN artist a ON a.id = edges.related_id \
           WHERE a.retired_at IS NULL AND a.system_key IS NULL \
         ), \
         related_only AS ( \
           SELECT id, public_id, name_key, 4 AS rank \
           FROM per_seed_rel \
           WHERE rn <= 25 \
             AND id NOT IN (SELECT id FROM direct_dedup) \
           GROUP BY id, public_id, name_key \
           ORDER BY name_key COLLATE \"C\" ASC, public_id ASC \
           LIMIT 50 \
         ), \
         combined AS ( \
           SELECT public_id, name_key, rank FROM direct_dedup \
           UNION ALL \
           SELECT public_id, name_key, rank FROM related_only \
         ) \
         SELECT public_id \
         FROM combined \
         ORDER BY rank ASC, name_key COLLATE \"C\" ASC, public_id ASC \
         LIMIT $5 OFFSET $6",
    )
    .bind(key_str)
    .bind(&prefix)
    .bind(allow_substring)
    .bind(&pattern)
    .bind(limit)
    .bind(offset.max(0))
    .bind(LISTENER_SEARCH_ALIAS_SCOPES)
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(|(id,)| id).collect())
}

async fn search_releases_page(
    pool: &PgPool,
    key: &str,
    prefix: &str,
    pattern: &str,
    allow_substring: bool,
    limit: i64,
    cursor: Option<&SearchCursor>,
) -> Result<(Vec<ReleaseRow>, Option<SearchCursor>), StoreError> {
    let rows: Vec<RawSearchRelease> = sqlx::query_as(
        "WITH candidates AS ( \
           SELECT r.id, \
                  CASE WHEN r.title_key = $1 THEN 0 \
                       WHEN r.title_key LIKE $2 ESCAPE '\\' THEN 1 ELSE 2 END AS rank \
           FROM release r \
           WHERE r.retired_at IS NULL \
             AND (r.title_key = $1 OR r.title_key LIKE $2 ESCAPE '\\' \
                  OR ($3::bool AND r.title_key LIKE $4 ESCAPE '\\')) \
           UNION ALL \
           SELECT r.id, \
                  CASE WHEN ra.name_key = $1 THEN 0 \
                       WHEN ra.name_key LIKE $2 ESCAPE '\\' THEN 1 ELSE 2 END AS rank \
           FROM release_alias ra JOIN release r ON r.id = ra.release_id \
           WHERE r.retired_at IS NULL \
             AND ra.scope = ANY($9::text[]) \
             AND (ra.name_key = $1 OR ra.name_key LIKE $2 ESCAPE '\\' \
                  OR ($3::bool AND ra.name_key LIKE $4 ESCAPE '\\')) \
         ), ranked AS ( \
           SELECT id, min(rank)::int AS rank FROM candidates GROUP BY id \
         ) \
         SELECT r.public_id, r.title, r.release_kind, r.classification, r.original_year, \
                a.public_id, a.display_name, r.revision, \
                EXISTS (SELECT 1 FROM artwork w \
                        WHERE w.owner_kind = 'release' \
                          AND w.owner_public_id = r.public_id \
                          AND w.role = 'primary' AND w.retired_at IS NULL), \
                r.title_key, ranked.rank \
         FROM ranked JOIN release r ON r.id = ranked.id \
         JOIN artist a ON a.id = r.main_artist_id \
         WHERE ($5::int IS NULL OR (ranked.rank, r.title_key COLLATE \"C\", r.public_id) > \
                ($5, $6::text COLLATE \"C\", $7::uuid)) \
         ORDER BY ranked.rank, r.title_key COLLATE \"C\", r.public_id LIMIT $8",
    )
    .bind(key)
    .bind(prefix)
    .bind(allow_substring)
    .bind(pattern)
    .bind(cursor.map(|cursor| cursor.rank))
    .bind(cursor.map(|cursor| cursor.key.clone()))
    .bind(cursor.map(|cursor| cursor.id))
    .bind(limit)
    .bind(LISTENER_SEARCH_ALIAS_SCOPES)
    .fetch_all(pool)
    .await?;
    let next = rows.last().map(|row| SearchCursor {
        rank: row.10,
        key: row.9.clone(),
        id: row.0,
    });
    let count = rows.len();
    let items: Vec<ReleaseRow> = rows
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
                has_primary_artwork,
                _,
                _,
            )| ReleaseRow {
                public_id: PublicId::from_uuid(public_id),
                title,
                kind,
                classification,
                original_year,
                main_artist_id: PublicId::from_uuid(main_artist_id),
                main_artist,
                revision,
                has_primary_artwork,
            },
        )
        .collect();
    let next = (i64::try_from(count).unwrap_or(i64::MAX) >= limit)
        .then_some(next)
        .flatten();
    Ok((items, next))
}

/// First search page for Tracks: exact, then prefix, then substring, each
/// bounded and index-backed. The paginated OR query evaluates every matching
/// Track; for a broad prefix that is a full-catalog scan even though only one
/// page is returned.
#[allow(clippy::too_many_arguments)]
async fn search_tracks_first_page(
    pool: &PgPool,
    account: i64,
    key: &str,
    prefix: &str,
    pattern: &str,
    allow_substring: bool,
    limit: i64,
) -> Result<(Vec<TrackRow>, Option<SearchCursor>), StoreError> {
    let prefix_upper = format!("{key}\u{10ffff}");
    let mut rows: Vec<RawSearchTrack> = sqlx::query_as(
        "SELECT t.public_id, t.title, a.duration_ms, \
                EXISTS (SELECT 1 FROM track_favorite f \
                        WHERE f.track_id = t.id AND f.account_id = $2) AS favorite, \
                t.title_key, 0 AS rank \
         FROM track t LEFT JOIN media_asset a ON a.id = t.preferred_asset_id \
         WHERE t.retired_at IS NULL AND t.title_key = $1 \
         ORDER BY t.title_key COLLATE \"C\", t.public_id LIMIT $3",
    )
    .bind(key)
    .bind(account)
    .bind(limit)
    .fetch_all(pool)
    .await?;
    if i64::try_from(rows.len()).unwrap_or(i64::MAX) < limit {
        let remaining = limit.saturating_sub(i64::try_from(rows.len()).unwrap_or(i64::MAX));
        let prefix_rows: Vec<RawSearchTrack> = sqlx::query_as(
            "SELECT t.public_id, t.title, a.duration_ms, \
                    EXISTS (SELECT 1 FROM track_favorite f \
                            WHERE f.track_id = t.id AND f.account_id = $3) AS favorite, \
                    t.title_key, 1 AS rank \
             FROM track t LEFT JOIN media_asset a ON a.id = t.preferred_asset_id \
             WHERE t.retired_at IS NULL AND t.title_key COLLATE \"C\" >= $1 \
               AND t.title_key COLLATE \"C\" < $2 AND t.title_key <> $1 \
             ORDER BY t.title_key COLLATE \"C\", t.public_id LIMIT $4",
        )
        .bind(key)
        .bind(&prefix_upper)
        .bind(account)
        .bind(remaining)
        .fetch_all(pool)
        .await?;
        rows.extend(prefix_rows);
    }
    if i64::try_from(rows.len()).unwrap_or(i64::MAX) < limit && allow_substring {
        let remaining = limit.saturating_sub(i64::try_from(rows.len()).unwrap_or(i64::MAX));
        let substring_rows: Vec<RawSearchTrack> = sqlx::query_as(
            "SELECT t.public_id, t.title, a.duration_ms, \
                    EXISTS (SELECT 1 FROM track_favorite f \
                            WHERE f.track_id = t.id AND f.account_id = $3) AS favorite, \
                    t.title_key, 2 AS rank \
             FROM track t LEFT JOIN media_asset a ON a.id = t.preferred_asset_id \
             WHERE t.retired_at IS NULL AND t.title_key LIKE $1 ESCAPE '\\' \
               AND t.title_key NOT LIKE $2 ESCAPE '\\' \
             ORDER BY t.title_key COLLATE \"C\", t.public_id LIMIT $4",
        )
        .bind(pattern)
        .bind(prefix)
        .bind(account)
        .bind(remaining)
        .fetch_all(pool)
        .await?;
        rows.extend(substring_rows);
    }
    let next = rows.last().map(|row| SearchCursor {
        rank: row.5,
        key: row.4.clone(),
        id: row.0,
    });
    let count = rows.len();
    let items: Vec<TrackRow> = rows
        .into_iter()
        .map(|(public_id, title, duration_ms, favorite, _, _)| TrackRow {
            public_id: PublicId::from_uuid(public_id),
            title,
            duration_ms,
            favorite,
            context: None,
        })
        .collect();
    let next = (i64::try_from(count).unwrap_or(i64::MAX) >= limit)
        .then_some(next)
        .flatten();
    Ok((items, next))
}

#[allow(clippy::too_many_arguments)]
async fn search_tracks_page(
    pool: &PgPool,
    account: i64,
    key: &str,
    prefix: &str,
    pattern: &str,
    allow_substring: bool,
    limit: i64,
    cursor: Option<&SearchCursor>,
) -> Result<(Vec<TrackRow>, Option<SearchCursor>), StoreError> {
    if cursor.is_none() {
        return search_tracks_first_page(
            pool,
            account,
            key,
            prefix,
            pattern,
            allow_substring,
            limit,
        )
        .await;
    }
    let rows: Vec<RawSearchTrack> = sqlx::query_as(
        "SELECT public_id, title, duration_ms, favorite, title_key, rank FROM ( \
           SELECT t.public_id, t.title, a.duration_ms, \
                  EXISTS (SELECT 1 FROM track_favorite f \
                          WHERE f.track_id = t.id AND f.account_id = $9) AS favorite, \
                  t.title_key, t.id, \
                  CASE WHEN t.title_key = $1 THEN 0 \
                       WHEN t.title_key LIKE $2 ESCAPE '\\' THEN 1 ELSE 2 END AS rank \
           FROM track t LEFT JOIN media_asset a ON a.id = t.preferred_asset_id \
           WHERE t.retired_at IS NULL \
             AND (t.title_key = $1 OR t.title_key LIKE $2 ESCAPE '\\' \
                  OR ($3::bool AND t.title_key LIKE $4 ESCAPE '\\')) \
         ) x \
         WHERE ($5::int IS NULL OR (rank, title_key COLLATE \"C\", public_id) > ($5, $6::text COLLATE \"C\", $7::uuid)) \
         ORDER BY rank, title_key COLLATE \"C\", public_id LIMIT $8",
    )
    .bind(key)
    .bind(prefix)
    .bind(allow_substring)
    .bind(pattern)
    .bind(cursor.map(|cursor| cursor.rank))
    .bind(cursor.map(|cursor| cursor.key.clone()))
    .bind(cursor.map(|cursor| cursor.id))
    .bind(limit)
    .bind(account)
    .fetch_all(pool)
    .await?;
    let next = rows.last().map(|row| SearchCursor {
        rank: row.5,
        key: row.4.clone(),
        id: row.0,
    });
    let count = rows.len();
    let items: Vec<TrackRow> = rows
        .into_iter()
        .map(|(public_id, title, duration_ms, favorite, _, _)| TrackRow {
            public_id: PublicId::from_uuid(public_id),
            title,
            duration_ms,
            favorite,
            context: None,
        })
        .collect();
    let next = (i64::try_from(count).unwrap_or(i64::MAX) >= limit)
        .then_some(next)
        .flatten();
    Ok((items, next))
}

async fn search_artist_count(
    pool: &PgPool,
    key: &str,
    prefix: &str,
    pattern: &str,
    allow_substring: bool,
) -> Result<i64, StoreError> {
    let total: i64 = sqlx::query_scalar(
        "WITH unambiguous_aliases AS ( \
           SELECT al.name_key, min(al.artist_id) AS artist_id \
           FROM artist_alias al \
           JOIN artist a ON a.id = al.artist_id \
           WHERE a.retired_at IS NULL \
             AND al.scope = ANY($5::text[]) \
             AND al.name_key = $1 \
           GROUP BY al.name_key, al.scope \
           HAVING count(DISTINCT al.artist_id) = 1 \
         ), \
         direct_raw AS ( \
           SELECT a.id, a.public_id, a.name_key, \
                  CASE WHEN a.name_key = $1 THEN 0 \
                       WHEN a.name_key LIKE $2 ESCAPE '\\' THEN 2 ELSE 3 END AS rank \
           FROM artist a \
           WHERE a.retired_at IS NULL \
             AND (a.name_key = $1 OR a.name_key LIKE $2 ESCAPE '\\' \
                  OR ($3::bool AND a.name_key LIKE $4 ESCAPE '\\')) \
           UNION ALL \
           SELECT a.id, a.public_id, a.name_key, 1 AS rank \
           FROM unambiguous_aliases ua \
           JOIN artist a ON a.id = ua.artist_id \
           WHERE a.retired_at IS NULL \
         ), \
         direct_dedup AS ( \
           SELECT id, public_id, name_key, min(rank)::int AS rank \
           FROM direct_raw \
           GROUP BY id, public_id, name_key \
         ), \
         seeds AS ( \
           SELECT id FROM direct_dedup WHERE rank <= 2 \
           ORDER BY rank ASC, name_key COLLATE \"C\" ASC, public_id ASC LIMIT 20 \
         ), \
         per_seed_rel AS ( \
           SELECT s.id AS seed_id, a.id, a.public_id, a.name_key, \
                  ROW_NUMBER() OVER ( \
                    PARTITION BY s.id \
                    ORDER BY a.name_key COLLATE \"C\" ASC, a.public_id ASC \
                  ) AS rn \
           FROM seeds s \
           JOIN ( \
             SELECT r.source_artist_id AS seed_id, r.target_artist_id AS related_id \
             FROM artist_relationship r WHERE r.verification_status = 'verified' \
             UNION \
             SELECT r.target_artist_id AS seed_id, r.source_artist_id AS related_id \
             FROM artist_relationship r WHERE r.verification_status = 'verified' \
           ) edges ON edges.seed_id = s.id \
           JOIN artist a ON a.id = edges.related_id \
           WHERE a.retired_at IS NULL AND a.system_key IS NULL \
         ), \
         related_only AS ( \
           SELECT id, public_id, name_key, 4 AS rank \
           FROM per_seed_rel \
           WHERE rn <= 25 AND id NOT IN (SELECT id FROM direct_dedup) \
           GROUP BY id, public_id, name_key \
           ORDER BY name_key COLLATE \"C\" ASC, public_id ASC LIMIT 50 \
         ), \
         combined AS ( \
           SELECT public_id, name_key, rank FROM direct_dedup \
           UNION ALL \
           SELECT public_id, name_key, rank FROM related_only \
         ) \
         SELECT count(*)::bigint FROM combined",
    )
    .bind(key)
    .bind(prefix)
    .bind(allow_substring)
    .bind(pattern)
    .bind(LISTENER_SEARCH_ALIAS_SCOPES)
    .fetch_one(pool)
    .await?;
    Ok(total)
}

async fn search_release_count(
    pool: &PgPool,
    key: &str,
    prefix: &str,
    pattern: &str,
    allow_substring: bool,
) -> Result<i64, StoreError> {
    let total: i64 = sqlx::query_scalar(
        "WITH candidates AS ( \
           SELECT r.id, r.title_key \
           FROM release r \
           WHERE r.retired_at IS NULL \
             AND (r.title_key = $1 OR r.title_key LIKE $2 ESCAPE '\\' \
                  OR ($3::bool AND r.title_key LIKE $4 ESCAPE '\\')) \
           UNION ALL \
           SELECT r.id, r.title_key \
           FROM release_alias ra JOIN release r ON r.id = ra.release_id \
           WHERE r.retired_at IS NULL \
             AND ra.scope = ANY($5::text[]) \
             AND (ra.name_key = $1 OR ra.name_key LIKE $2 ESCAPE '\\' \
                  OR ($3::bool AND ra.name_key LIKE $4 ESCAPE '\\')) \
         ) SELECT count(DISTINCT id)::bigint FROM candidates",
    )
    .bind(key)
    .bind(prefix)
    .bind(allow_substring)
    .bind(pattern)
    .bind(LISTENER_SEARCH_ALIAS_SCOPES)
    .fetch_one(pool)
    .await?;
    Ok(total)
}

async fn search_track_count(
    pool: &PgPool,
    key: &str,
    prefix: &str,
    pattern: &str,
    allow_substring: bool,
) -> Result<i64, StoreError> {
    let total: i64 = sqlx::query_scalar(
        "SELECT count(*)::bigint FROM track t \
         WHERE t.retired_at IS NULL \
           AND (t.title_key = $1 OR t.title_key LIKE $2 ESCAPE '\\' \
                OR ($3::bool AND t.title_key LIKE $4 ESCAPE '\\'))",
    )
    .bind(key)
    .bind(prefix)
    .bind(allow_substring)
    .bind(pattern)
    .fetch_one(pool)
    .await?;
    Ok(total)
}

async fn search_counts(
    pool: &PgPool,
    key: &str,
    prefix: &str,
    pattern: &str,
    allow_substring: bool,
) -> Result<SearchCounts, StoreError> {
    Ok(SearchCounts {
        artists: search_artist_count(pool, key, prefix, pattern, allow_substring).await?,
        releases: search_release_count(pool, key, prefix, pattern, allow_substring).await?,
        tracks: search_track_count(pool, key, prefix, pattern, allow_substring).await?,
    })
}

/// Search Artists, Releases and Tracks with per-type continuation.
///
/// Ordering is deterministic: exact normalized match first, then prefix, then
/// (for short queries) substring; each rank is ordered by normalized key and
/// public identity. A continuation cursor resumes one type at its last rank/key.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
#[allow(clippy::too_many_arguments)]
pub async fn search_page(
    pool: &PgPool,
    account: i64,
    key: &str,
    limit: i64,
    include_artists: bool,
    include_releases: bool,
    include_tracks: bool,
    artists_cursor: Option<&SearchCursor>,
    releases_cursor: Option<&SearchCursor>,
    tracks_cursor: Option<&SearchCursor>,
) -> Result<SearchPage, StoreError> {
    let (pattern, prefix, _) = search_patterns(key);
    let allow_substring = key.split_whitespace().count() < 3;
    let counts = search_counts(pool, key, &prefix, &pattern, allow_substring).await?;
    let (artists, next_artists) = if include_artists {
        search_artists_page(
            pool,
            key,
            &prefix,
            &pattern,
            allow_substring,
            limit,
            artists_cursor,
        )
        .await?
    } else {
        (Vec::new(), None)
    };
    let (releases, next_releases) = if include_releases {
        search_releases_page(
            pool,
            key,
            &prefix,
            &pattern,
            allow_substring,
            limit,
            releases_cursor,
        )
        .await?
    } else {
        (Vec::new(), None)
    };
    let (tracks, next_tracks) = if include_tracks {
        search_tracks_page(
            pool,
            account,
            key,
            &prefix,
            &pattern,
            allow_substring,
            limit,
            tracks_cursor,
        )
        .await?
    } else {
        (Vec::new(), None)
    };
    Ok(SearchPage {
        artists,
        releases,
        tracks,
        next_artists,
        next_releases,
        next_tracks,
        counts,
    })
}

/// One rated Artist summary.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RatedArtistRow {
    /// Public identifier.
    pub public_id: PublicId<kind::Artist>,
    /// Display name.
    pub display_name: String,
    /// Rating 1–5.
    pub rating: i16,
    /// Epoch milliseconds of the rating.
    pub rated_at_ms: i64,
}

/// One rated Release summary.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RatedReleaseRow {
    /// Public identifier.
    pub public_id: PublicId<kind::Release>,
    /// Release title.
    pub title: String,
    /// Main Artist display name.
    pub main_artist: String,
    /// Rating 1–5.
    pub rating: i16,
    /// Epoch milliseconds of the rating.
    pub rated_at_ms: i64,
}

/// One rated Track summary.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RatedTrackRow {
    /// Public identifier.
    pub public_id: PublicId<kind::Track>,
    /// Track title.
    pub title: String,
    /// Rating 1–5.
    pub rating: i16,
    /// Epoch milliseconds of the rating.
    pub rated_at_ms: i64,
}

/// Resolve a Release public id to its internal key.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn release_key(pool: &PgPool, public_id: Uuid) -> Result<Option<ReleaseId>, StoreError> {
    let row: Option<(i64,)> =
        sqlx::query_as("SELECT id FROM release WHERE public_id = $1 AND retired_at IS NULL")
            .bind(public_id)
            .fetch_optional(pool)
            .await?;
    row.map(|(id,)| ReleaseId::new(id).map_err(|error| StoreError::InvalidInput(error.to_string())))
        .transpose()
}

/// Favorite Artists for an account, oldest first with a stable tie-breaker.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn favorite_artists_page(
    pool: &PgPool,
    account: i64,
    after: Option<Uuid>,
    limit: i64,
) -> Result<Vec<ArtistRow>, StoreError> {
    let rows: Vec<(Uuid, String)> = sqlx::query_as(
        "SELECT a.public_id, a.display_name \
         FROM artist_favorite f JOIN artist a ON a.id = f.artist_id \
         WHERE f.account_id = $1 AND a.retired_at IS NULL \
           AND ($2::uuid IS NULL OR (f.favorited_at, f.artist_id) > ( \
                 SELECT f2.favorited_at, f2.artist_id FROM artist_favorite f2 \
                 JOIN artist a2 ON a2.id = f2.artist_id \
                 WHERE f2.account_id = $1 AND a2.public_id = $2)) \
         ORDER BY f.favorited_at, f.artist_id LIMIT $3",
    )
    .bind(account)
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

/// Favorite Releases for an account with keyset pagination.
///
/// The order matches the existing `release_favorite` storage order
/// (`favorited_at`, then the internal Release key).
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn favorite_releases_page(
    pool: &PgPool,
    account: i64,
    after: Option<Uuid>,
    limit: i64,
) -> Result<Vec<ReleaseRow>, StoreError> {
    let rows: Vec<RawRelease> = sqlx::query_as(
        "SELECT r.public_id, r.title, r.release_kind, r.classification, r.original_year, \
                a.public_id, a.display_name, r.revision, \
                EXISTS (SELECT 1 FROM artwork w \
                        WHERE w.owner_kind = 'release' \
                          AND w.owner_public_id = r.public_id \
                          AND w.role = 'primary' AND w.retired_at IS NULL) \
         FROM release_favorite f JOIN release r ON r.id = f.release_id \
         JOIN artist a ON a.id = r.main_artist_id \
         WHERE f.account_id = $1 AND r.retired_at IS NULL \
           AND ($2::uuid IS NULL OR (f.favorited_at, f.release_id) > ( \
                 SELECT f2.favorited_at, f2.release_id FROM release_favorite f2 \
                 JOIN release r2 ON r2.id = f2.release_id \
                 WHERE f2.account_id = $1 AND r2.public_id = $2)) \
         ORDER BY f.favorited_at, f.release_id LIMIT $3",
    )
    .bind(account)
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
                has_primary_artwork,
            )| ReleaseRow {
                public_id: PublicId::from_uuid(public_id),
                title,
                kind,
                classification,
                original_year,
                main_artist_id: PublicId::from_uuid(main_artist_id),
                main_artist,
                revision,
                has_primary_artwork,
            },
        )
        .collect())
}

/// Rated Artists for an account, newest rating first.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn rated_artists_page(
    pool: &PgPool,
    account: i64,
    min_rating: i16,
    max_rating: i16,
    after: Option<Uuid>,
    limit: i64,
) -> Result<Vec<RatedArtistRow>, StoreError> {
    let rows: Vec<(Uuid, String, i16, i64)> = sqlx::query_as(
        "SELECT a.public_id, a.display_name, ar.rating, \
                (EXTRACT(EPOCH FROM ar.rated_at) * 1000)::bigint \
         FROM artist_rating ar JOIN artist a ON a.id = ar.artist_id \
         WHERE ar.account_id = $1 AND a.retired_at IS NULL \
           AND ar.rating BETWEEN $2 AND $3 \
           AND ($4::uuid IS NULL OR (ar.rated_at, ar.artist_id) < ( \
                 SELECT ar2.rated_at, ar2.artist_id FROM artist_rating ar2 \
                 JOIN artist a2 ON a2.id = ar2.artist_id \
                 WHERE ar2.account_id = $1 AND a2.public_id = $4)) \
         ORDER BY ar.rated_at DESC, ar.artist_id DESC LIMIT $5",
    )
    .bind(account)
    .bind(min_rating)
    .bind(max_rating)
    .bind(after)
    .bind(limit)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(
            |(public_id, display_name, rating, rated_at_ms)| RatedArtistRow {
                public_id: PublicId::from_uuid(public_id),
                display_name,
                rating,
                rated_at_ms,
            },
        )
        .collect())
}

/// Rated Releases for an account, newest rating first.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn rated_releases_page(
    pool: &PgPool,
    account: i64,
    min_rating: i16,
    max_rating: i16,
    after: Option<Uuid>,
    limit: i64,
) -> Result<Vec<RatedReleaseRow>, StoreError> {
    let rows: Vec<(Uuid, String, String, i16, i64)> = sqlx::query_as(
        "SELECT r.public_id, r.title, a.display_name, rr.rating, \
                (EXTRACT(EPOCH FROM rr.rated_at) * 1000)::bigint \
         FROM release_rating rr JOIN release r ON r.id = rr.release_id \
         JOIN artist a ON a.id = r.main_artist_id \
         WHERE rr.account_id = $1 AND r.retired_at IS NULL \
           AND rr.rating BETWEEN $2 AND $3 \
           AND ($4::uuid IS NULL OR (rr.rated_at, rr.release_id) < ( \
                 SELECT rr2.rated_at, rr2.release_id FROM release_rating rr2 \
                 JOIN release r2 ON r2.id = rr2.release_id \
                 WHERE rr2.account_id = $1 AND r2.public_id = $4)) \
         ORDER BY rr.rated_at DESC, rr.release_id DESC LIMIT $5",
    )
    .bind(account)
    .bind(min_rating)
    .bind(max_rating)
    .bind(after)
    .bind(limit)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(
            |(public_id, title, main_artist, rating, rated_at_ms)| RatedReleaseRow {
                public_id: PublicId::from_uuid(public_id),
                title,
                main_artist,
                rating,
                rated_at_ms,
            },
        )
        .collect())
}

/// Rated Tracks for an account, newest rating first.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn rated_tracks_page(
    pool: &PgPool,
    account: i64,
    min_rating: i16,
    max_rating: i16,
    after: Option<Uuid>,
    limit: i64,
) -> Result<Vec<RatedTrackRow>, StoreError> {
    let rows: Vec<(Uuid, String, i16, i64)> = sqlx::query_as(
        "SELECT t.public_id, t.title, tr.rating, \
                (EXTRACT(EPOCH FROM tr.rated_at) * 1000)::bigint \
         FROM track_rating tr JOIN track t ON t.id = tr.track_id \
         WHERE tr.account_id = $1 AND t.retired_at IS NULL \
           AND tr.rating BETWEEN $2 AND $3 \
           AND ($4::uuid IS NULL OR (tr.rated_at, tr.track_id) < ( \
                 SELECT tr2.rated_at, tr2.track_id FROM track_rating tr2 \
                 JOIN track t2 ON t2.id = tr2.track_id \
                 WHERE tr2.account_id = $1 AND t2.public_id = $4)) \
         ORDER BY tr.rated_at DESC, tr.track_id DESC LIMIT $5",
    )
    .bind(account)
    .bind(min_rating)
    .bind(max_rating)
    .bind(after)
    .bind(limit)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(public_id, title, rating, rated_at_ms)| RatedTrackRow {
            public_id: PublicId::from_uuid(public_id),
            title,
            rating,
            rated_at_ms,
        })
        .collect())
}
