//! Browse, detail and search handlers for native API v1.

use axum::Json;
use axum::extract::{Extension, Path, Query, State};
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use melodee_domain::public_id::kind;
use melodee_domain::text::search_key;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::listener::ListenerStateDto;
use super::{
    ApiError, Authenticated, ListResponse, MAX_SEARCH_CHARS, default_page_size, max_page_size,
    path_id,
};
use crate::http::AppState;
use crate::store::query;
use crate::store::query::{ArtistSort, ReleaseSort, TrackSort};
use crate::store::{catalog as catalog_store, listener};

/// Artist summary DTO.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ArtistDto {
    /// Stable public id.
    pub id: String,
    /// Display name.
    pub name: String,
    /// Epoch milliseconds when the Artist record was created.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub created_at_millis: Option<i64>,
    /// Epoch milliseconds when the Artist record was last updated.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub updated_at_millis: Option<i64>,
}

impl From<query::ArtistRow> for ArtistDto {
    fn from(row: query::ArtistRow) -> Self {
        Self {
            id: row.public_id.to_hyphenated(),
            name: row.display_name,
            created_at_millis: None,
            updated_at_millis: None,
        }
    }
}

impl ArtistDto {
    fn from_list_row(row: query::ArtistListRow) -> Self {
        let mut dto = Self::from(row.artist);
        dto.created_at_millis = Some(row.created_at_ms);
        dto.updated_at_millis = Some(row.updated_at_ms);
        dto
    }
}

/// Release summary DTO.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ReleaseDto {
    /// Stable public id.
    pub id: String,
    /// Title.
    pub title: String,
    /// `real` or `virtual`.
    pub kind: String,
    /// Studio/live/compilation/etc.
    pub classification: String,
    /// Canonical original year.
    pub original_year: i16,
    /// Optimistic revision for conditional editorial updates.
    pub revision: i64,
    /// Whether a current primary artwork exists for the Release.
    pub has_primary_artwork: bool,
    /// Main Artist summary.
    pub main_artist: ArtistDto,
    /// Epoch milliseconds when the Release record was created.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub created_at_millis: Option<i64>,
    /// Epoch milliseconds when the Release record was last updated.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub updated_at_millis: Option<i64>,
}

impl From<query::ReleaseRow> for ReleaseDto {
    fn from(row: query::ReleaseRow) -> Self {
        Self {
            id: row.public_id.to_hyphenated(),
            title: row.title,
            kind: row.kind,
            classification: row.classification,
            original_year: row.original_year,
            revision: row.revision,
            has_primary_artwork: row.has_primary_artwork,
            main_artist: ArtistDto {
                id: row.main_artist_id.to_hyphenated(),
                name: row.main_artist,
                created_at_millis: None,
                updated_at_millis: None,
            },
            created_at_millis: None,
            updated_at_millis: None,
        }
    }
}

impl ReleaseDto {
    fn from_list_row(row: query::ReleaseListRow) -> Self {
        let mut dto = Self::from(row.release);
        dto.created_at_millis = Some(row.created_at_ms);
        dto.updated_at_millis = Some(row.updated_at_ms);
        dto
    }
}

/// Track summary DTO.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct TrackDto {
    /// Stable public id.
    pub id: String,
    /// Canonical title.
    pub title: String,
    /// Preferred asset duration, when known.
    pub duration_ms: Option<i64>,
    /// Favorite state for the requesting account.
    pub favorite: bool,
    /// Representative performing Artist public id, when the Track has a credit.
    pub artist_id: Option<String>,
    /// Representative performing Artist display name.
    pub artist_name: Option<String>,
    /// Representative Release public id, when the Track has a membership.
    pub release_id: Option<String>,
    /// Representative Release title.
    pub release_title: Option<String>,
    /// Representative Release canonical original year.
    pub release_year: Option<i16>,
}

impl From<query::TrackRow> for TrackDto {
    fn from(row: query::TrackRow) -> Self {
        let context = row.context.unwrap_or_default();
        Self {
            id: row.public_id.to_hyphenated(),
            title: row.title,
            duration_ms: row.duration_ms,
            favorite: row.favorite,
            artist_id: context
                .artist_id
                .map(melodee_domain::public_id::PublicId::to_hyphenated),
            artist_name: context.artist_name,
            release_id: context
                .release_id
                .map(melodee_domain::public_id::PublicId::to_hyphenated),
            release_title: context.release_title,
            release_year: context.release_year,
        }
    }
}

/// One ordered membership DTO.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct MembershipDto {
    /// Stable membership id (occurrence identity).
    pub id: String,
    /// Disc number.
    pub disc_number: i16,
    /// Position within the disc.
    pub position: i16,
    /// Whether this is an accepted addition.
    pub is_addition: bool,
    /// Contextual display-title override.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub display_title: Option<String>,
    /// Referenced canonical Track summary.
    pub track: TrackRefDto,
}

/// Minimal Track reference inside a Release.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct TrackRefDto {
    /// Stable public id.
    pub id: String,
    /// Canonical title.
    pub title: String,
}

/// Release detail DTO.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ReleaseDetailDto {
    /// Summary fields.
    #[serde(flatten)]
    pub release: ReleaseDto,
    /// Ordered memberships.
    pub tracks: Vec<MembershipDto>,
    /// Bounded aliases for this Release.
    pub aliases: Vec<ReleaseAliasDto>,
    /// Number of memberships on the Release.
    pub track_count: i64,
    /// Sum of known preferred track durations, when at least one is known.
    pub runtime_ms: Option<i64>,
    /// Number of tracks contributing to `runtimeMs`.
    pub runtime_known_track_count: i64,
    /// Listener state for the authenticated account.
    pub listener_state: ListenerStateDto,
    /// Accepted `MusicBrainz` Release UUID, when set.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub musicbrainz_release_id: Option<String>,
    /// Accepted `MusicBrainz` Release Group UUID, when set.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub musicbrainz_release_group_id: Option<String>,
    /// Accepted `MusicBrainz` Artist UUID of the Release's main Artist, when set.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub main_artist_musicbrainz_id: Option<String>,
}

/// Preferred asset descriptor.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PreferredAssetDto {
    /// Stable asset id.
    pub id: String,
    /// Stored media format.
    pub format: String,
    /// Immutable content digest (strong revision).
    pub digest: String,
    /// Whether a published/verified location currently exists.
    pub playable: bool,
    /// Relative URL that streams this exact immutable revision.
    pub stream_url: String,
}

/// Track detail DTO.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct TrackDetailDto {
    /// Summary fields.
    #[serde(flatten)]
    pub track: TrackDto,
    /// Optimistic revision for conditional editorial updates.
    pub revision: i64,
    /// Selected asset, when one is assigned.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub preferred_asset: Option<PreferredAssetDto>,
    /// Canonical genres in registry order.
    pub genres: Vec<String>,
    /// Canonical Artist credits, bounded.
    pub credits: Vec<TrackCreditDto>,
    /// Release memberships for this canonical Track, bounded.
    pub memberships: Vec<TrackMembershipDto>,
    /// Total Release memberships, even when the page is bounded.
    pub membership_total: i64,
    /// Whether the membership list was truncated by the bound.
    pub memberships_truncated: bool,
    /// Listener state for the authenticated account.
    pub listener_state: ListenerStateDto,
    /// Optional editorial sort title.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sort_title: Option<String>,
    /// Optional editorial comment.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub comment: Option<String>,
    /// Optional editorial BPM.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bpm: Option<i16>,
}

/// One canonical Track credit.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct TrackCreditDto {
    /// Credited Artist public id.
    pub artist_id: String,
    /// Credited Artist display name.
    pub artist_name: String,
    /// Credit role.
    pub role: String,
    /// Position within the role.
    pub position: i16,
    /// Retained source billing text.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub billing_text: Option<String>,
}

/// One Release membership reference for a Track.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct TrackMembershipDto {
    /// Membership public id.
    pub id: String,
    /// Release public id.
    pub release_id: String,
    /// Release title.
    pub release_title: String,
    /// Release kind.
    pub release_kind: String,
    /// Disc number.
    pub disc_number: i16,
    /// Position within the disc.
    pub position: i16,
    /// Whether this is an accepted addition.
    pub is_addition: bool,
    /// Contextual display-title override.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub display_title: Option<String>,
    /// Owning Release canonical original year.
    pub release_year: i16,
    /// Owning Release optimistic revision.
    pub release_revision: i64,
    /// Owning Release main Artist public id.
    pub release_main_artist_id: String,
    /// Owning Release main Artist display name.
    pub release_main_artist_name: String,
}

/// One Release alias.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ReleaseAliasDto {
    /// Stable public alias id.
    pub id: String,
    /// Alias display text.
    pub name: String,
    /// Alias scope.
    pub scope: String,
}

/// One Artist alias.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ArtistAliasDto {
    /// Alias display text.
    pub name: String,
    /// Alias scope.
    pub scope: String,
}

/// Self-contained Artist detail with a bounded Release page.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ArtistDetailDto {
    /// Stable public id.
    pub id: String,
    /// Display name.
    pub name: String,
    /// Artist kind.
    pub kind: String,
    /// Optional sort name.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sort_name: Option<String>,
    /// Optimistic revision for conditional editorial updates.
    pub revision: i64,
    /// Active aliases, bounded.
    pub aliases: Vec<ArtistAliasDto>,
    /// Releases where the Artist is main or credited (bounded page).
    pub releases: ListResponse<ReleaseDto>,
    /// Total Release count for this Artist.
    pub release_count: i64,
    /// Total Track credit count for this Artist.
    pub track_credit_count: i64,
    /// Listener state for the authenticated account.
    pub listener_state: ListenerStateDto,
    /// Accepted `MusicBrainz` Artist UUID, when set.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub musicbrainz_id: Option<String>,
    /// Accepted Wikidata QID, when set.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wikidata_id: Option<String>,
}

/// Complete per-type search match totals, independent of page size.
#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SearchCountsDto {
    /// Total matching Artists.
    pub artists: i64,
    /// Total matching Releases.
    pub releases: i64,
    /// Total matching Tracks.
    pub tracks: i64,
}

/// Search result groups.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SearchResponse {
    /// Artist matches.
    pub artists: Vec<ArtistDto>,
    /// Release matches.
    pub releases: Vec<ReleaseDto>,
    /// Track matches.
    pub tracks: Vec<TrackDto>,
    /// Per-type continuation cursors, when more matches exist.
    pub next_cursors: SearchCursorsDto,
    /// Complete per-type match totals for the query.
    pub counts: SearchCountsDto,
}

/// Common Artist and Release list query.
#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct CatalogListQuery {
    /// Requested page size.
    pub limit: Option<u32>,
    /// Public-id cursor for the historical order or an opaque sort cursor.
    pub cursor: Option<String>,
    /// Selected sort key; omit for the historical insertion order.
    pub sort: Option<String>,
    /// `asc` or `desc` (default `asc`) when a sort key is selected.
    pub direction: Option<String>,
}

/// Opaque Artist/Release sort cursor payload.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct CatalogCursorPayload {
    v: u8,
    sort: String,
    direction: String,
    key: String,
    id: String,
}

fn catalog_limit(limit: Option<u32>) -> Result<i64, ApiError> {
    let max_size = max_page_size();
    let limit = limit.unwrap_or_else(default_page_size);
    if !(1..=max_size).contains(&limit) {
        return Err(ApiError::bad_request(
            "invalid_page",
            format!("limit must be between 1 and {max_size}"),
        ));
    }
    Ok(i64::from(limit))
}

fn catalog_direction(direction: Option<&str>) -> Result<(&'static str, bool), ApiError> {
    match direction.unwrap_or("asc") {
        "asc" => Ok(("asc", false)),
        "desc" => Ok(("desc", true)),
        _ => Err(ApiError::bad_request(
            "invalid_direction",
            "direction must be asc or desc",
        )),
    }
}

fn encode_catalog_cursor(payload: &CatalogCursorPayload) -> Result<String, ApiError> {
    let json = serde_json::to_vec(payload)
        .map_err(|_| ApiError::internal("list cursor could not be encoded"))?;
    Ok(URL_SAFE_NO_PAD.encode(json))
}

fn decode_catalog_cursor(value: &str) -> Result<CatalogCursorPayload, ApiError> {
    let bytes = URL_SAFE_NO_PAD
        .decode(value.as_bytes())
        .map_err(|_| ApiError::bad_request("invalid_cursor", "cursor is not valid"))?;
    if bytes.len() > 4_096 {
        return Err(ApiError::bad_request(
            "invalid_cursor",
            "cursor is too large",
        ));
    }
    let payload: CatalogCursorPayload = serde_json::from_slice(&bytes)
        .map_err(|_| ApiError::bad_request("invalid_cursor", "cursor is not valid"))?;
    if payload.v != 1 || payload.key.chars().count() > 4_000 {
        return Err(ApiError::bad_request(
            "invalid_cursor",
            "cursor is not valid",
        ));
    }
    Ok(payload)
}

fn decode_catalog_cursor_optional(value: &str) -> Result<Option<CatalogCursorPayload>, ApiError> {
    match decode_catalog_cursor(value) {
        Ok(payload) => Ok(Some(payload)),
        Err(error) => {
            if sqlx::types::Uuid::parse_str(value).is_ok() {
                Ok(None)
            } else {
                Err(error)
            }
        }
    }
}

fn legacy_cursor_after(value: &str) -> Result<sqlx::types::Uuid, ApiError> {
    sqlx::types::Uuid::parse_str(value)
        .map_err(|_| ApiError::bad_request("invalid_cursor", "cursor is not a valid id"))
}

/// `GET /api/v1/artists`
#[allow(clippy::too_many_lines)] // legacy and sorted keyset paths share one handler
pub async fn list_artists(
    State(state): State<AppState>,
    Query(query): Query<CatalogListQuery>,
) -> Result<Json<ListResponse<ArtistDto>>, ApiError> {
    let api = api(&state)?;
    let limit = catalog_limit(query.limit)?;
    let Some(sort_token) = query.sort.as_deref() else {
        if query.direction.is_some() {
            return Err(ApiError::bad_request(
                "invalid_sort",
                "sort is required when direction is provided",
            ));
        }
        let after = query
            .cursor
            .as_deref()
            .map(legacy_cursor_after)
            .transpose()?;
        let rows = query::list_artists(api.pool(), after, limit)
            .await
            .map_err(ApiError::from_store)?;
        let items: Vec<ArtistDto> = rows.into_iter().map(ArtistDto::from).collect();
        return Ok(Json(ListResponse::paginate(items, limit, |row| {
            row.id.clone()
        })));
    };
    let sort = ArtistSort::parse(sort_token)
        .ok_or_else(|| ApiError::bad_request("invalid_sort", "sort must be artist or created"))?;
    let (direction, descending) = catalog_direction(query.direction.as_deref())?;
    let mut after_key = None;
    let mut after_id = None;
    if let Some(cursor) = query.cursor.as_deref() {
        if let Some(payload) = decode_catalog_cursor_optional(cursor)? {
            if payload.sort != sort.as_str() || payload.direction != direction {
                return Err(ApiError::bad_request(
                    "invalid_cursor",
                    "cursor does not match the current sort; start a new page",
                ));
            }
            let public_id = legacy_cursor_after(&payload.id)?;
            let (id, _) = query::artist_cursor(api.pool(), public_id, sort)
                .await
                .map_err(ApiError::from_store)?
                .ok_or_else(|| {
                    ApiError::bad_request("invalid_cursor", "cursor Artist is not available")
                })?;
            after_key = Some(payload.key);
            after_id = Some(id.raw());
        } else {
            let public_id = legacy_cursor_after(cursor)?;
            let (id, key) = query::artist_cursor(api.pool(), public_id, sort)
                .await
                .map_err(ApiError::from_store)?
                .ok_or_else(|| {
                    ApiError::bad_request("invalid_cursor", "cursor Artist is not available")
                })?;
            after_key = Some(key);
            after_id = Some(id.raw());
        }
    }
    let mut rows = query::list_artists_sorted(
        api.pool(),
        sort,
        descending,
        after_key.as_deref().zip(after_id),
        limit.saturating_add(1),
    )
    .await
    .map_err(ApiError::from_store)?;
    let next_cursor = if i64::try_from(rows.len()).unwrap_or(i64::MAX) > limit {
        rows.truncate(usize::try_from(limit).unwrap_or(0));
        rows.last()
            .map(|row| {
                encode_catalog_cursor(&CatalogCursorPayload {
                    v: 1,
                    sort: sort.as_str().to_owned(),
                    direction: direction.to_owned(),
                    key: row.sort_key.clone(),
                    id: row.artist.public_id.to_hyphenated(),
                })
            })
            .transpose()?
    } else {
        None
    };
    let items: Vec<ArtistDto> = rows.into_iter().map(ArtistDto::from_list_row).collect();
    Ok(Json(ListResponse { items, next_cursor }))
}

/// `GET /api/v1/releases`
#[allow(clippy::too_many_lines)] // legacy and sorted keyset paths share one handler
pub async fn list_releases(
    State(state): State<AppState>,
    Query(query): Query<CatalogListQuery>,
) -> Result<Json<ListResponse<ReleaseDto>>, ApiError> {
    let api = api(&state)?;
    let limit = catalog_limit(query.limit)?;
    let Some(sort_token) = query.sort.as_deref() else {
        if query.direction.is_some() {
            return Err(ApiError::bad_request(
                "invalid_sort",
                "sort is required when direction is provided",
            ));
        }
        let after = query
            .cursor
            .as_deref()
            .map(legacy_cursor_after)
            .transpose()?;
        let rows = query::list_releases(api.pool(), after, limit)
            .await
            .map_err(ApiError::from_store)?;
        let items: Vec<ReleaseDto> = rows.into_iter().map(ReleaseDto::from).collect();
        return Ok(Json(ListResponse::paginate(items, limit, |row| {
            row.id.clone()
        })));
    };
    let sort = ReleaseSort::parse(sort_token).ok_or_else(|| {
        ApiError::bad_request(
            "invalid_sort",
            "sort must be mainArtist, release, originalYear, created or updated",
        )
    })?;
    let (direction, descending) = catalog_direction(query.direction.as_deref())?;
    let mut after_key = None;
    let mut after_id = None;
    if let Some(cursor) = query.cursor.as_deref() {
        if let Some(payload) = decode_catalog_cursor_optional(cursor)? {
            if payload.sort != sort.as_str() || payload.direction != direction {
                return Err(ApiError::bad_request(
                    "invalid_cursor",
                    "cursor does not match the current sort; start a new page",
                ));
            }
            let public_id = legacy_cursor_after(&payload.id)?;
            let (id, _) = query::release_cursor(api.pool(), public_id, sort)
                .await
                .map_err(ApiError::from_store)?
                .ok_or_else(|| {
                    ApiError::bad_request("invalid_cursor", "cursor Release is not available")
                })?;
            after_key = Some(payload.key);
            after_id = Some(id.raw());
        } else {
            let public_id = legacy_cursor_after(cursor)?;
            let (id, key) = query::release_cursor(api.pool(), public_id, sort)
                .await
                .map_err(ApiError::from_store)?
                .ok_or_else(|| {
                    ApiError::bad_request("invalid_cursor", "cursor Release is not available")
                })?;
            after_key = Some(key);
            after_id = Some(id.raw());
        }
    }
    let mut rows = query::list_releases_sorted(
        api.pool(),
        sort,
        descending,
        after_key.as_deref().zip(after_id),
        limit.saturating_add(1),
    )
    .await
    .map_err(ApiError::from_store)?;
    let next_cursor = if i64::try_from(rows.len()).unwrap_or(i64::MAX) > limit {
        rows.truncate(usize::try_from(limit).unwrap_or(0));
        rows.last()
            .map(|row| {
                encode_catalog_cursor(&CatalogCursorPayload {
                    v: 1,
                    sort: sort.as_str().to_owned(),
                    direction: direction.to_owned(),
                    key: row.sort_key.clone(),
                    id: row.release.public_id.to_hyphenated(),
                })
            })
            .transpose()?
    } else {
        None
    };
    let items: Vec<ReleaseDto> = rows.into_iter().map(ReleaseDto::from_list_row).collect();
    Ok(Json(ListResponse { items, next_cursor }))
}

/// `GET /api/v1/releases/{release_id}`
pub async fn release_detail(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(release_id): Path<String>,
) -> Result<Json<ReleaseDetailDto>, ApiError> {
    let api = api(&state)?;
    let id = path_id::<kind::Release>(&release_id, "release")?;
    let detail = query::release_detail(api.pool(), id.as_uuid())
        .await
        .map_err(ApiError::from_store)?
        .ok_or_else(|| ApiError::not_found("release"))?;
    let key = query::release_key(api.pool(), id.as_uuid())
        .await
        .map_err(ApiError::from_store)?
        .ok_or_else(|| ApiError::not_found("release"))?;
    let listener_state = listener::release_state(api.pool(), authenticated.account_key, key)
        .await
        .map_err(ApiError::from_store)?;
    let track_count = i64::try_from(detail.memberships.len()).unwrap_or(i64::MAX);
    let runtime_known_track_count = i64::try_from(
        detail
            .memberships
            .iter()
            .filter(|membership| membership.duration_ms.is_some())
            .count(),
    )
    .unwrap_or(i64::MAX);
    let runtime_ms = (runtime_known_track_count > 0)
        .then(|| {
            detail
                .memberships
                .iter()
                .filter_map(|membership| membership.duration_ms)
                .try_fold(0_i64, i64::checked_add)
        })
        .flatten();
    let external_ids = crate::store::editing::accepted_release_external_ids(api.pool(), id)
        .await
        .map_err(ApiError::from_store)?;
    let artist_external_ids = crate::store::editing::accepted_artist_external_ids(
        api.pool(),
        detail.release.main_artist_id,
    )
    .await
    .map_err(ApiError::from_store)?;
    Ok(Json(ReleaseDetailDto {
        release: ReleaseDto::from(detail.release),
        tracks: detail
            .memberships
            .into_iter()
            .map(|membership| MembershipDto {
                id: membership.public_id.to_hyphenated(),
                disc_number: membership.disc_number,
                position: membership.position,
                is_addition: membership.is_addition,
                display_title: membership.display_title,
                track: TrackRefDto {
                    id: membership.track_id.to_hyphenated(),
                    title: membership.track_title,
                },
            })
            .collect(),
        aliases: detail
            .aliases
            .into_iter()
            .map(|alias| ReleaseAliasDto {
                id: alias.public_id.hyphenated().to_string(),
                name: alias.name,
                scope: alias.scope,
            })
            .collect(),
        track_count,
        runtime_ms,
        runtime_known_track_count,
        listener_state: listener_state.into(),
        musicbrainz_release_id: external_ids.musicbrainz_release_id,
        musicbrainz_release_group_id: external_ids.musicbrainz_release_group_id,
        main_artist_musicbrainz_id: artist_external_ids.musicbrainz_id,
    }))
}

/// Track browse query with server-side filtering and stable sort.
#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct TrackListQuery {
    /// Page size (1-100, default 25).
    pub limit: Option<u32>,
    /// Opaque sort/filter cursor.
    pub cursor: Option<String>,
    /// Canonical title substring.
    pub q: Option<String>,
    /// Credited Artist substring.
    pub artist: Option<String>,
    /// Release title substring.
    pub release: Option<String>,
    /// Canonical genre substring.
    pub genre: Option<String>,
    /// Release original year.
    pub year: Option<i16>,
    /// `title`, `artist`, `release` or `year` (default `title`).
    pub sort: Option<String>,
    /// `asc` or `desc` (default `asc`).
    pub direction: Option<String>,
}

/// Opaque Track cursor payload.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct TrackCursorPayload {
    v: u8,
    sort: String,
    direction: String,
    fingerprint: String,
    key: String,
    id: String,
}

fn cursor_fingerprint(
    title: Option<&str>,
    artist: Option<&str>,
    release: Option<&str>,
    genre: Option<&str>,
    year: Option<i16>,
    sort: &str,
    direction: &str,
) -> String {
    let joined = format!(
        "q={}\u{1f}artist={}\u{1f}release={}\u{1f}genre={}\u{1f}year={}\u{1f}sort={sort}\u{1f}dir={direction}",
        title.unwrap_or_default(),
        artist.unwrap_or_default(),
        release.unwrap_or_default(),
        genre.unwrap_or_default(),
        year.map_or_else(String::new, |value| value.to_string()),
    );
    let digest = Sha256::digest(joined.as_bytes());
    let mut hex = String::with_capacity(digest.len() * 2);
    for byte in digest {
        use std::fmt::Write as _;
        let _ = write!(hex, "{byte:02x}");
    }
    hex
}

fn encode_track_cursor(payload: &TrackCursorPayload) -> Result<String, ApiError> {
    let json = serde_json::to_vec(payload)
        .map_err(|_| ApiError::internal("track cursor could not be encoded"))?;
    Ok(URL_SAFE_NO_PAD.encode(json))
}

fn decode_track_cursor(value: &str) -> Result<TrackCursorPayload, ApiError> {
    let bytes = URL_SAFE_NO_PAD
        .decode(value.as_bytes())
        .map_err(|_| ApiError::bad_request("invalid_cursor", "cursor is not valid"))?;
    if bytes.len() > 4_096 {
        return Err(ApiError::bad_request(
            "invalid_cursor",
            "cursor is too large",
        ));
    }
    let payload: TrackCursorPayload = serde_json::from_slice(&bytes)
        .map_err(|_| ApiError::bad_request("invalid_cursor", "cursor is not valid"))?;
    if payload.v != 1 || payload.key.chars().count() > 4_000 {
        return Err(ApiError::bad_request(
            "invalid_cursor",
            "cursor is not valid",
        ));
    }
    Ok(payload)
}

/// `GET /api/v1/tracks`
#[allow(clippy::too_many_lines)] // bounded filter validation + stable cursor assembly
pub async fn list_tracks(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Query(query): Query<TrackListQuery>,
) -> Result<Json<ListResponse<TrackDto>>, ApiError> {
    let api = api(&state)?;
    let max_size = max_page_size();
    let limit = query.limit.unwrap_or_else(default_page_size);
    if !(1..=max_size).contains(&limit) {
        return Err(ApiError::bad_request(
            "invalid_page",
            format!("limit must be between 1 and {max_size}"),
        ));
    }
    for (name, value) in [
        ("q", query.q.as_deref()),
        ("artist", query.artist.as_deref()),
        ("release", query.release.as_deref()),
        ("genre", query.genre.as_deref()),
    ] {
        if let Some(value) = value
            && (value.trim().is_empty() || value.chars().count() > MAX_SEARCH_CHARS)
        {
            return Err(ApiError::bad_request(
                "invalid_filter",
                format!("{name} must be 1-{MAX_SEARCH_CHARS} characters"),
            ));
        }
    }
    if let Some(year) = query.year
        && !(1877..=2200).contains(&year)
    {
        return Err(ApiError::bad_request(
            "invalid_filter",
            "year must be between 1877 and 2200",
        ));
    }
    let sort_token = query.sort.as_deref().unwrap_or("title");
    let sort = TrackSort::parse(sort_token).ok_or_else(|| {
        ApiError::bad_request(
            "invalid_sort",
            "sort must be title, artist, release or year",
        )
    })?;
    let direction = query.direction.as_deref().unwrap_or("asc");
    if !matches!(direction, "asc" | "desc") {
        return Err(ApiError::bad_request(
            "invalid_direction",
            "direction must be asc or desc",
        ));
    }
    let descending = direction == "desc";
    let fingerprint = cursor_fingerprint(
        query.q.as_deref(),
        query.artist.as_deref(),
        query.release.as_deref(),
        query.genre.as_deref(),
        query.year,
        sort.as_str(),
        direction,
    );
    let mut after_key = None;
    let mut after_id = None;
    if let Some(cursor) = query.cursor.as_deref() {
        // Accept both the current opaque payload and the 1.0.x bare Track UUID.
        // A legacy cursor is upgraded to the keyset tuple under the request's
        // current sort, so baseline clients can continue paginating.
        let legacy = decode_track_cursor(cursor).is_err();
        if legacy {
            let public_id = kind_uuid(cursor)
                .map_err(|_| ApiError::bad_request("invalid_cursor", "cursor is not valid"))?;
            let track = query::track_key(api.pool(), public_id)
                .await
                .map_err(ApiError::from_store)?
                .ok_or_else(|| {
                    ApiError::bad_request("invalid_cursor", "cursor Track is not available")
                })?;
            let key = query::track_sort_key(api.pool(), track.raw(), sort)
                .await
                .map_err(ApiError::from_store)?
                .ok_or_else(|| {
                    ApiError::bad_request("invalid_cursor", "cursor Track is not available")
                })?;
            after_key = Some(key);
            after_id = Some(track.raw());
        } else {
            let payload = decode_track_cursor(cursor)?;
            if payload.sort != sort.as_str()
                || payload.direction != direction
                || payload.fingerprint != fingerprint
            {
                return Err(ApiError::bad_request(
                    "invalid_cursor",
                    "cursor does not match the current filters or sort; start a new page",
                ));
            }
            let public_id = kind_uuid(&payload.id)?;
            let track = query::track_key(api.pool(), public_id)
                .await
                .map_err(ApiError::from_store)?
                .ok_or_else(|| {
                    ApiError::bad_request("invalid_cursor", "cursor Track is not available")
                })?;
            after_key = Some(payload.key);
            after_id = Some(track.raw());
        }
    }
    let rows = query::list_tracks_filtered(
        api.pool(),
        authenticated.account_key,
        &query::TrackBrowse {
            title: query.q.as_deref(),
            artist: query.artist.as_deref(),
            release: query.release.as_deref(),
            genre: query.genre.as_deref(),
            year: query.year,
            sort,
            descending,
            after_key,
            after_id,
            limit: i64::from(limit) + 1,
        },
    )
    .await
    .map_err(ApiError::from_store)?;
    let mut rows = rows;
    let next_cursor = if u32::try_from(rows.len()).unwrap_or(0) > limit {
        rows.truncate(limit as usize);
        rows.last()
            .map(|row| {
                encode_track_cursor(&TrackCursorPayload {
                    v: 1,
                    sort: sort.as_str().to_owned(),
                    direction: direction.to_owned(),
                    fingerprint: fingerprint.clone(),
                    key: row.sort_key.clone(),
                    id: row.track.public_id.to_hyphenated(),
                })
            })
            .transpose()?
    } else {
        None
    };
    let mut tracks: Vec<query::TrackRow> = rows.into_iter().map(|row| row.track).collect();
    query::fill_track_context(api.pool(), &mut tracks)
        .await
        .map_err(ApiError::from_store)?;
    let items: Vec<TrackDto> = tracks.into_iter().map(TrackDto::from).collect();
    Ok(Json(ListResponse { items, next_cursor }))
}

fn kind_uuid(value: &str) -> Result<sqlx::types::Uuid, ApiError> {
    sqlx::types::Uuid::parse_str(value)
        .map_err(|_| ApiError::bad_request("invalid_cursor", "cursor Track is not valid"))
}

/// Random eligible-Track query.
///
/// String fields are parsed explicitly so every validation failure uses the
/// stable `Error` envelope instead of the extractor's plain-text rejection.
#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct RandomTracksQuery {
    /// Maximum number of Tracks (1–100, default 50).
    pub limit: Option<String>,
    /// Canonical genre name, exact match.
    pub genre: Option<String>,
    /// Earliest Release original year.
    pub from_year: Option<String>,
    /// Latest Release original year.
    pub to_year: Option<String>,
    /// Whether to exclude the caller's disliked Tracks (default true).
    pub exclude_disliked: Option<String>,
    /// Whether to return only the caller's favorite Tracks (default false).
    pub favorite_only: Option<String>,
    /// Inclusive minimum rating (1-5).
    pub min_rating: Option<String>,
    /// Rating fact for `minRating`: `mine` (default) or `community`.
    pub rating_source: Option<String>,
    /// Minimum consenting community ratings required (default 1).
    pub min_community_rating_count: Option<String>,
    /// Whether to exclude a Track when any containing Release is disliked.
    pub exclude_disliked_releases: Option<String>,
    /// Whether to exclude a Track when any credited Artist is disliked.
    pub exclude_disliked_artists: Option<String>,
    /// Stable seed for deterministic seeded pagination (opt-in).
    pub seed: Option<String>,
    /// Opaque continuation token from a prior seeded response.
    pub cursor: Option<String>,
}

fn parse_random_bool(
    value: Option<&str>,
    field: &'static str,
    code: &'static str,
) -> Result<bool, ApiError> {
    match value {
        None => Ok(false),
        Some(raw) => raw
            .parse::<bool>()
            .map_err(|_| ApiError::bad_request(code, format!("{field} must be true or false"))),
    }
}

fn parse_random_bool_default_true(
    value: Option<&str>,
    field: &'static str,
    code: &'static str,
) -> Result<bool, ApiError> {
    match value {
        None => Ok(true),
        Some(raw) => raw
            .parse::<bool>()
            .map_err(|_| ApiError::bad_request(code, format!("{field} must be true or false"))),
    }
}

fn parse_min_rating(value: Option<&str>) -> Result<Option<i16>, ApiError> {
    value
        .map(|raw| {
            let rating = raw.parse::<i16>().map_err(|_| {
                ApiError::bad_request(
                    "invalid_min_rating",
                    "minRating must be an integer between 1 and 5",
                )
            })?;
            if !(1..=5).contains(&rating) {
                return Err(ApiError::bad_request(
                    "invalid_min_rating",
                    "minRating must be between 1 and 5",
                ));
            }
            Ok(rating)
        })
        .transpose()
}

fn parse_min_community_rating_count(value: Option<&str>) -> Result<i32, ApiError> {
    match value {
        None => Ok(1),
        Some(raw) => {
            let count = raw.parse::<i32>().map_err(|_| {
                ApiError::bad_request(
                    "invalid_min_community_rating_count",
                    "minCommunityRatingCount must be an integer between 1 and 1000",
                )
            })?;
            if !(1..=1_000).contains(&count) {
                return Err(ApiError::bad_request(
                    "invalid_min_community_rating_count",
                    "minCommunityRatingCount must be between 1 and 1000",
                ));
            }
            Ok(count)
        }
    }
}

fn parse_random_year(value: Option<&str>, field: &'static str) -> Result<Option<i16>, ApiError> {
    value
        .map(|raw| {
            let year = raw.parse::<i16>().map_err(|_| {
                ApiError::bad_request(
                    "invalid_year",
                    format!("{field} must be an integer between 1877 and 2200"),
                )
            })?;
            if !(1877..=2200).contains(&year) {
                return Err(ApiError::bad_request(
                    "invalid_year",
                    format!("{field} must be between 1877 and 2200"),
                ));
            }
            Ok(year)
        })
        .transpose()
}

/// Opaque seeded-random continuation payload.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct RandomCursorPayload {
    v: u8,
    fingerprint: String,
    key: String,
    id: String,
}

fn random_cursor_fingerprint(
    account: &str,
    seed: &str,
    filter: &listener::RandomTrackFilter<'_>,
) -> String {
    let genre = filter
        .genre
        .map_or_else(String::new, crate::genres::normalize_key);
    let rating_source = match filter.rating_source {
        listener::RandomRatingSource::Mine => "mine",
        listener::RandomRatingSource::Community => "community",
    };
    let joined = format!(
        "account={account}\u{1f}seed={seed}\u{1f}genre={genre}\u{1f}from={}\u{1f}to={}\u{1f}exclude={}\u{1f}favorite={}\u{1f}minRating={}\u{1f}ratingSource={rating_source}\u{1f}minCommunity={}\u{1f}excludeReleases={}\u{1f}excludeArtists={}",
        filter
            .from_year
            .map_or_else(String::new, |value| value.to_string()),
        filter
            .to_year
            .map_or_else(String::new, |value| value.to_string()),
        filter.exclude_disliked,
        filter.favorite_only,
        filter
            .min_rating
            .map_or_else(String::new, |value| value.to_string()),
        filter.min_community_rating_count,
        filter.exclude_disliked_releases,
        filter.exclude_disliked_artists,
    );
    let digest = Sha256::digest(joined.as_bytes());
    let mut hex = String::with_capacity(digest.len() * 2);
    for byte in digest {
        use std::fmt::Write as _;
        let _ = write!(hex, "{byte:02x}");
    }
    hex
}

fn encode_random_cursor(payload: &RandomCursorPayload) -> Result<String, ApiError> {
    let json = serde_json::to_vec(payload)
        .map_err(|_| ApiError::internal("random cursor could not be encoded"))?;
    Ok(URL_SAFE_NO_PAD.encode(json))
}

fn decode_random_cursor(value: &str) -> Result<RandomCursorPayload, ApiError> {
    let bytes = URL_SAFE_NO_PAD
        .decode(value.as_bytes())
        .map_err(|_| ApiError::bad_request("invalid_cursor", "cursor is not valid"))?;
    if bytes.len() > 4_096 {
        return Err(ApiError::bad_request(
            "invalid_cursor",
            "cursor is too large",
        ));
    }
    let payload: RandomCursorPayload = serde_json::from_slice(&bytes)
        .map_err(|_| ApiError::bad_request("invalid_cursor", "cursor is not valid"))?;
    if payload.v != 1
        || payload.fingerprint.len() != 64
        || payload.key.len() != 32
        || sqlx::types::Uuid::parse_str(&payload.id).is_err()
    {
        return Err(ApiError::bad_request(
            "invalid_cursor",
            "cursor is not valid",
        ));
    }
    Ok(payload)
}

/// `GET /api/v1/tracks/random`
///
/// Without `seed`, returns up to `limit` distinct eligible Tracks in uniformly
/// random order and is not paged (`nextCursor` is absent). With `seed`, returns a
/// deterministic hash order and an opaque `nextCursor`; `cursor` continues that
/// sequence only when the account, seed and filters match. `items` may be empty.
#[allow(clippy::too_many_lines)] // one explicit validation block for every filter
pub async fn random_tracks(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Query(query): Query<RandomTracksQuery>,
) -> Result<Response, ApiError> {
    let api = api(&state)?;
    let max_size = max_page_size();
    let limit = match query.limit.as_deref() {
        None => 50_u32.min(max_size),
        Some(raw) => raw.parse::<u32>().map_err(|_| {
            ApiError::bad_request(
                "invalid_limit",
                format!("limit must be an integer between 1 and {max_size}"),
            )
        })?,
    };
    if !(1..=max_size).contains(&limit) {
        return Err(ApiError::bad_request(
            "invalid_limit",
            format!("limit must be between 1 and {max_size}"),
        ));
    }
    if let Some(genre) = query.genre.as_deref() {
        let length = genre.chars().count();
        if length == 0 || length > MAX_SEARCH_CHARS {
            return Err(ApiError::bad_request(
                "invalid_genre",
                format!("genre must be 1-{MAX_SEARCH_CHARS} characters"),
            ));
        }
    }
    let from_year = parse_random_year(query.from_year.as_deref(), "fromYear")?;
    let to_year = parse_random_year(query.to_year.as_deref(), "toYear")?;
    if let (Some(from), Some(to)) = (from_year, to_year)
        && from > to
    {
        return Err(ApiError::bad_request(
            "invalid_year_range",
            "fromYear must be less than or equal to toYear",
        ));
    }
    let exclude_disliked = parse_random_bool_default_true(
        query.exclude_disliked.as_deref(),
        "excludeDisliked",
        "invalid_exclude_disliked",
    )?;
    let favorite_only = parse_random_bool(
        query.favorite_only.as_deref(),
        "favoriteOnly",
        "invalid_favorite_only",
    )?;
    let min_rating = parse_min_rating(query.min_rating.as_deref())?;
    let rating_source = match query.rating_source.as_deref() {
        None => listener::RandomRatingSource::Mine,
        Some(raw) => listener::RandomRatingSource::parse(raw).ok_or_else(|| {
            ApiError::bad_request(
                "invalid_rating_source",
                "ratingSource must be mine or community",
            )
        })?,
    };
    let min_community_rating_count =
        parse_min_community_rating_count(query.min_community_rating_count.as_deref())?;
    let exclude_disliked_releases = parse_random_bool_default_true(
        query.exclude_disliked_releases.as_deref(),
        "excludeDislikedReleases",
        "invalid_exclude_disliked_releases",
    )?;
    let exclude_disliked_artists = parse_random_bool_default_true(
        query.exclude_disliked_artists.as_deref(),
        "excludeDislikedArtists",
        "invalid_exclude_disliked_artists",
    )?;
    let seed = match query.seed.as_deref() {
        None => None,
        Some(value) if value.trim().is_empty() || value.chars().count() > MAX_SEARCH_CHARS => {
            return Err(ApiError::bad_request(
                "invalid_seed",
                format!("seed must be 1-{MAX_SEARCH_CHARS} characters"),
            ));
        }
        Some(value) => Some(value),
    };
    if query.cursor.is_some() && seed.is_none() {
        return Err(ApiError::bad_request(
            "invalid_cursor",
            "cursor requires seed",
        ));
    }
    let filter = listener::RandomTrackFilter {
        limit,
        genre: query.genre.as_deref(),
        from_year,
        to_year,
        exclude_disliked,
        favorite_only,
        min_rating,
        rating_source,
        min_community_rating_count,
        exclude_disliked_releases,
        exclude_disliked_artists,
    };
    let (ids, next_cursor) = if let Some(seed) = seed {
        let fingerprint = random_cursor_fingerprint(&authenticated.account_public(), seed, &filter);
        let after = match query.cursor.as_deref() {
            None => None,
            Some(value) => {
                let payload = decode_random_cursor(value)?;
                if payload.fingerprint != fingerprint {
                    return Err(ApiError::bad_request(
                        "invalid_cursor",
                        "cursor does not match this account, seed and filters",
                    ));
                }
                let public_id = sqlx::types::Uuid::parse_str(&payload.id)
                    .map_err(|_| ApiError::bad_request("invalid_cursor", "cursor is not valid"))?;
                Some((payload, public_id))
            }
        };
        let after = after
            .as_ref()
            .map(|(payload, public_id)| listener::RandomTrackAfter {
                public_id: *public_id,
                sort_key: &payload.key,
            });
        let mut rows = listener::seeded_random_tracks(
            api.pool(),
            authenticated.account.public_id().as_uuid(),
            &filter,
            seed,
            after,
        )
        .await
        .map_err(|error| match error {
            crate::store::StoreError::InvalidInput(message) => {
                ApiError::bad_request("invalid_genre", message)
            }
            other => ApiError::from_store(other),
        })?;
        let has_more = rows.len() > usize::try_from(limit).unwrap_or(usize::MAX);
        rows.truncate(usize::try_from(limit).unwrap_or(usize::MAX));
        let next_cursor = if has_more {
            let Some(last) = rows.last() else {
                return Err(ApiError::internal("seeded random page was empty"));
            };
            Some(encode_random_cursor(&RandomCursorPayload {
                v: 1,
                fingerprint,
                key: last.sort_key.clone(),
                id: last.public_id.to_string(),
            })?)
        } else {
            None
        };
        (
            rows.into_iter().map(|row| row.public_id).collect(),
            next_cursor,
        )
    } else {
        let ids = listener::random_tracks(
            api.pool(),
            authenticated.account.public_id().as_uuid(),
            &filter,
        )
        .await
        .map_err(|error| match error {
            crate::store::StoreError::InvalidInput(message) => {
                ApiError::bad_request("invalid_genre", message)
            }
            other => ApiError::from_store(other),
        })?;
        (ids, None)
    };
    let mut items: Vec<query::TrackRow> =
        query::tracks_for_ids(api.pool(), authenticated.account_key, &ids)
            .await
            .map_err(ApiError::from_store)?;
    query::fill_track_context(api.pool(), &mut items)
        .await
        .map_err(ApiError::from_store)?;
    let items = items.into_iter().map(TrackDto::from).collect();
    let mut response = (StatusCode::OK, Json(ListResponse { items, next_cursor })).into_response();
    response
        .headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    Ok(response)
}

/// `GET /api/v1/tracks/{track_id}`
#[allow(clippy::too_many_lines)] // detail aggregates the bounded per-track surfaces
pub async fn track_detail(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(track_id): Path<String>,
) -> Result<Json<TrackDetailDto>, ApiError> {
    let api = api(&state)?;
    let id = path_id::<kind::Track>(&track_id, "track")?;
    let detail = query::track_detail(api.pool(), authenticated.account_key, id.as_uuid())
        .await
        .map_err(ApiError::from_store)?
        .ok_or_else(|| ApiError::not_found("track"))?;
    let track_public = id.to_hyphenated();
    let preferred_asset = match (
        detail.preferred_asset_id,
        detail.preferred_format,
        detail.preferred_digest,
    ) {
        (Some(asset_id), Some(format), Some(digest)) => Some(PreferredAssetDto {
            id: asset_id.to_hyphenated(),
            format,
            digest,
            playable: detail.playable,
            stream_url: format!(
                "/api/v1/tracks/{track_public}/stream?asset={}",
                asset_id.to_hyphenated()
            ),
        }),
        _ => None,
    };
    let track_key = query::track_key(api.pool(), id.as_uuid())
        .await
        .map_err(ApiError::from_store)?
        .ok_or_else(|| ApiError::not_found("track"))?;
    let listener_state = listener::track_state(api.pool(), authenticated.account_key, track_key)
        .await
        .map_err(ApiError::from_store)?;
    let genres = listener::track_genres(api.pool(), track_key)
        .await
        .map_err(ApiError::from_store)?;
    let credits = query::track_credits(api.pool(), id.as_uuid(), 100)
        .await
        .map_err(ApiError::from_store)?;
    let memberships = query::track_memberships(api.pool(), id.as_uuid(), 50)
        .await
        .map_err(ApiError::from_store)?;
    let membership_total = query::track_membership_count(api.pool(), id.as_uuid())
        .await
        .map_err(ApiError::from_store)?;
    let memberships_truncated =
        i64::try_from(memberships.len()).unwrap_or(i64::MAX) < membership_total;
    let mut track = detail.track;
    query::fill_track_context(api.pool(), std::slice::from_mut(&mut track))
        .await
        .map_err(ApiError::from_store)?;
    Ok(Json(TrackDetailDto {
        track: TrackDto::from(track),
        revision: detail.revision,
        preferred_asset,
        genres,
        credits: credits
            .into_iter()
            .map(|credit| TrackCreditDto {
                artist_id: credit.artist_id.to_hyphenated(),
                artist_name: credit.artist_name,
                role: credit.role,
                position: credit.position,
                billing_text: credit.billing_text,
            })
            .collect(),
        memberships: memberships
            .into_iter()
            .map(|membership| TrackMembershipDto {
                id: membership.public_id.to_hyphenated(),
                release_id: membership.release_id.to_hyphenated(),
                release_title: membership.release_title,
                release_kind: membership.release_kind,
                disc_number: membership.disc_number,
                position: membership.position,
                is_addition: membership.is_addition,
                display_title: membership.display_title,
                release_year: membership.release_year,
                release_revision: membership.release_revision,
                release_main_artist_id: membership.release_main_artist_id.to_hyphenated(),
                release_main_artist_name: membership.release_main_artist_name,
            })
            .collect(),
        membership_total,
        memberships_truncated,
        listener_state: listener_state.into(),
        sort_title: detail.sort_title,
        comment: detail.comment,
        bpm: detail.bpm,
    }))
}

/// `GET /api/v1/artists/{artist_id}`
pub async fn artist_detail(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(artist_id): Path<String>,
    Query(page): Query<super::PageQuery>,
) -> Result<Json<ArtistDetailDto>, ApiError> {
    let api = api(&state)?;
    let id = path_id::<kind::Artist>(&artist_id, "artist")?;
    let missing_only = match page.artwork.as_deref() {
        None | Some("all") => false,
        Some("missing") => true,
        Some(_) => {
            return Err(ApiError::bad_request(
                "invalid_artwork_filter",
                "artwork must be all or missing",
            ));
        }
    };
    let page = page.parse()?;
    let detail = query::artist_detail(api.pool(), id.as_uuid())
        .await
        .map_err(ApiError::from_store)?
        .ok_or_else(|| ApiError::not_found("artist"))?;
    let key = catalog_store::artist_key(api.pool(), id)
        .await
        .map_err(ApiError::from_store)?
        .ok_or_else(|| ApiError::not_found("artist"))?;
    let listener_state = listener::artist_state(api.pool(), authenticated.account_key, key)
        .await
        .map_err(ApiError::from_store)?;
    let releases = query::artist_releases_filtered(
        api.pool(),
        id.as_uuid(),
        page.after,
        page.limit + 1,
        missing_only,
    )
    .await
    .map_err(ApiError::from_store)?;
    let mut releases = releases;
    let next_cursor = if i64::try_from(releases.len()).unwrap_or(i64::MAX) > page.limit {
        releases.truncate(usize::try_from(page.limit).unwrap_or(0));
        releases.last().map(|row| row.public_id.to_hyphenated())
    } else {
        None
    };
    let items: Vec<ReleaseDto> = releases.into_iter().map(ReleaseDto::from).collect();
    let external_ids = crate::store::editing::accepted_artist_external_ids(api.pool(), id)
        .await
        .map_err(ApiError::from_store)?;
    Ok(Json(ArtistDetailDto {
        id: detail.public_id.to_hyphenated(),
        name: detail.display_name,
        kind: detail.kind,
        sort_name: detail.sort_name,
        revision: detail.revision,
        aliases: detail
            .aliases
            .into_iter()
            .map(|alias| ArtistAliasDto {
                name: alias.name,
                scope: alias.scope,
            })
            .collect(),
        releases: ListResponse { items, next_cursor },
        release_count: detail.release_count,
        track_credit_count: detail.track_credit_count,
        listener_state: listener_state.into(),
        musicbrainz_id: external_ids.musicbrainz_id,
        wikidata_id: external_ids.wikidata_id,
    }))
}

/// Search query parameters.
#[derive(Debug, Clone, Deserialize, Default)]
pub struct SearchQuery {
    /// Plain text query; at least one non-whitespace character.
    pub q: Option<String>,
    /// Optional result filter: `artists`, `releases` or `tracks`.
    #[serde(rename = "type")]
    pub kind: Option<String>,
    /// Bounded result count per type.
    pub limit: Option<u32>,
    /// Opaque continuation cursor for one result type.
    pub cursor: Option<String>,
}

/// Opaque search cursor payload.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct SearchCursorPayload {
    v: u8,
    query: String,
    #[serde(rename = "type")]
    kind: String,
    rank: i32,
    key: String,
    id: String,
}

/// Per-type continuation cursors.
#[derive(Debug, Clone, Default, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SearchCursorsDto {
    /// Artist continuation.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub artists: Option<String>,
    /// Release continuation.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub releases: Option<String>,
    /// Track continuation.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tracks: Option<String>,
}

fn encode_search_cursor(payload: &SearchCursorPayload) -> Result<String, ApiError> {
    let json = serde_json::to_vec(payload)
        .map_err(|_| ApiError::internal("search cursor could not be encoded"))?;
    Ok(URL_SAFE_NO_PAD.encode(json))
}

fn decode_search_cursor(value: &str) -> Result<SearchCursorPayload, ApiError> {
    let bytes = URL_SAFE_NO_PAD
        .decode(value.as_bytes())
        .map_err(|_| ApiError::bad_request("invalid_cursor", "cursor is not valid"))?;
    if bytes.len() > 4_096 {
        return Err(ApiError::bad_request(
            "invalid_cursor",
            "cursor is too large",
        ));
    }
    let payload: SearchCursorPayload = serde_json::from_slice(&bytes)
        .map_err(|_| ApiError::bad_request("invalid_cursor", "cursor is not valid"))?;
    if payload.v != 1
        || !(0..=2).contains(&payload.rank)
        || payload.key.chars().count() > 4_000
        || !matches!(payload.kind.as_str(), "artists" | "releases" | "tracks")
    {
        return Err(ApiError::bad_request(
            "invalid_cursor",
            "cursor is not valid",
        ));
    }
    Ok(payload)
}

/// `GET /api/v1/search`
#[allow(clippy::too_many_lines)] // stable per-type continuation and validation
pub async fn search(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Query(query): Query<SearchQuery>,
) -> Result<Json<SearchResponse>, ApiError> {
    let api = api(&state)?;
    let raw = query.q.as_deref().unwrap_or_default().trim();
    if raw.is_empty() {
        return Err(ApiError::bad_request("invalid_query", "q is required"));
    }
    if raw.chars().count() > MAX_SEARCH_CHARS {
        return Err(ApiError::bad_request(
            "invalid_query",
            format!("q must be at most {MAX_SEARCH_CHARS} characters"),
        ));
    }
    let Some(key) = search_key(raw) else {
        return Err(ApiError::bad_request(
            "invalid_query",
            "q has no usable search key",
        ));
    };
    let max_size = max_page_size();
    let limit = query.limit.unwrap_or_else(default_page_size);
    if !(1..=max_size).contains(&limit) {
        return Err(ApiError::bad_request(
            "invalid_page",
            format!("limit must be between 1 and {max_size}"),
        ));
    }
    let filter = query.kind.as_deref().unwrap_or("all");
    if !matches!(filter, "all" | "artists" | "releases" | "tracks") {
        return Err(ApiError::bad_request(
            "invalid_type",
            "type must be artists, releases or tracks",
        ));
    }
    let mut artists_cursor = None;
    let mut releases_cursor = None;
    let mut tracks_cursor = None;
    if let Some(cursor) = query.cursor.as_deref() {
        let payload = decode_search_cursor(cursor)?;
        if payload.query != key.as_str() {
            return Err(ApiError::bad_request(
                "invalid_cursor",
                "cursor does not match the current query",
            ));
        }
        if filter == "all" || payload.kind != filter {
            return Err(ApiError::bad_request(
                "invalid_cursor",
                "a continuation cursor requires its matching type",
            ));
        }
        let id = kind_uuid(&payload.id)?;
        let cursor = query::SearchCursor {
            rank: payload.rank,
            key: payload.key,
            id,
        };
        match payload.kind.as_str() {
            "artists" => artists_cursor = Some(cursor),
            "releases" => releases_cursor = Some(cursor),
            _ => tracks_cursor = Some(cursor),
        }
    }
    let include = |kind: &str| filter == kind;
    let mut page = query::search_page(
        api.pool(),
        authenticated.account_key,
        key.as_str(),
        i64::from(limit),
        include("artists") || filter == "all",
        include("releases") || filter == "all",
        include("tracks") || filter == "all",
        artists_cursor.as_ref(),
        releases_cursor.as_ref(),
        tracks_cursor.as_ref(),
    )
    .await
    .map_err(ApiError::from_store)?;
    query::fill_track_context(api.pool(), &mut page.tracks)
        .await
        .map_err(ApiError::from_store)?;
    let encode = |kind: &str, cursor: Option<query::SearchCursor>| {
        cursor
            .map(|cursor| {
                encode_search_cursor(&SearchCursorPayload {
                    v: 1,
                    query: key.as_str().to_owned(),
                    kind: kind.to_owned(),
                    rank: cursor.rank,
                    key: cursor.key,
                    id: cursor.id.hyphenated().to_string(),
                })
            })
            .transpose()
    };
    let next_cursors = SearchCursorsDto {
        artists: encode("artists", page.next_artists)?,
        releases: encode("releases", page.next_releases)?,
        tracks: encode("tracks", page.next_tracks)?,
    };
    let counts = SearchCountsDto {
        artists: page.counts.artists,
        releases: page.counts.releases,
        tracks: page.counts.tracks,
    };
    Ok(Json(SearchResponse {
        artists: if include("artists") || filter == "all" {
            page.artists.into_iter().map(ArtistDto::from).collect()
        } else {
            Vec::new()
        },
        releases: if include("releases") || filter == "all" {
            page.releases.into_iter().map(ReleaseDto::from).collect()
        } else {
            Vec::new()
        },
        tracks: if include("tracks") || filter == "all" {
            page.tracks.into_iter().map(TrackDto::from).collect()
        } else {
            Vec::new()
        },
        next_cursors,
        counts,
    }))
}

fn api(state: &AppState) -> Result<&std::sync::Arc<super::NativeApi>, ApiError> {
    state
        .api()
        .ok_or_else(|| ApiError::unavailable("native API is not configured"))
}
