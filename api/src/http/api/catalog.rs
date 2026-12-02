//! Browse, detail and search handlers for native API v1.

use axum::Json;
use axum::extract::{Extension, Path, Query, State};
use melodee_domain::public_id::kind;
use melodee_domain::text::search_key;
use serde::{Deserialize, Serialize};

use super::{
    ApiError, Authenticated, ListResponse, MAX_PAGE_SIZE, MAX_SEARCH_CHARS, PageQuery, path_id,
};
use crate::http::AppState;
use crate::store::query;

/// Artist summary DTO.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ArtistDto {
    /// Stable public id.
    pub id: String,
    /// Display name.
    pub name: String,
}

impl From<query::ArtistRow> for ArtistDto {
    fn from(row: query::ArtistRow) -> Self {
        Self {
            id: row.public_id.to_hyphenated(),
            name: row.display_name,
        }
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
    /// Main Artist summary.
    pub main_artist: ArtistDto,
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
            main_artist: ArtistDto {
                id: row.main_artist_id.to_hyphenated(),
                name: row.main_artist,
            },
        }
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
}

impl From<query::TrackRow> for TrackDto {
    fn from(row: query::TrackRow) -> Self {
        Self {
            id: row.public_id.to_hyphenated(),
            title: row.title,
            duration_ms: row.duration_ms,
            favorite: row.favorite,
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
    /// Selected asset, when one is assigned.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub preferred_asset: Option<PreferredAssetDto>,
    /// Canonical genres in registry order.
    pub genres: Vec<String>,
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
}

/// `GET /api/v1/artists`
pub async fn list_artists(
    State(state): State<AppState>,
    Query(page): Query<PageQuery>,
) -> Result<Json<ListResponse<ArtistDto>>, ApiError> {
    let api = api(&state)?;
    let page = page.parse()?;
    let rows = query::list_artists(api.pool(), page.after, page.limit)
        .await
        .map_err(ApiError::from_store)?;
    let items: Vec<ArtistDto> = rows.into_iter().map(ArtistDto::from).collect();
    Ok(Json(ListResponse::paginate(items, page.limit, |row| {
        row.id.clone()
    })))
}

/// `GET /api/v1/releases`
pub async fn list_releases(
    State(state): State<AppState>,
    Query(page): Query<PageQuery>,
) -> Result<Json<ListResponse<ReleaseDto>>, ApiError> {
    let api = api(&state)?;
    let page = page.parse()?;
    let rows = query::list_releases(api.pool(), page.after, page.limit)
        .await
        .map_err(ApiError::from_store)?;
    let items: Vec<ReleaseDto> = rows.into_iter().map(ReleaseDto::from).collect();
    Ok(Json(ListResponse::paginate(items, page.limit, |row| {
        row.id.clone()
    })))
}

/// `GET /api/v1/releases/{release_id}`
pub async fn release_detail(
    State(state): State<AppState>,
    Path(release_id): Path<String>,
) -> Result<Json<ReleaseDetailDto>, ApiError> {
    let api = api(&state)?;
    let id = path_id::<kind::Release>(&release_id, "release")?;
    let detail = query::release_detail(api.pool(), id.as_uuid())
        .await
        .map_err(ApiError::from_store)?
        .ok_or_else(|| ApiError::not_found("release"))?;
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
    }))
}

/// `GET /api/v1/tracks`
pub async fn list_tracks(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Query(page): Query<PageQuery>,
) -> Result<Json<ListResponse<TrackDto>>, ApiError> {
    let api = api(&state)?;
    let page = page.parse()?;
    let rows = query::list_tracks(
        api.pool(),
        authenticated.account_key,
        page.after,
        page.limit,
    )
    .await
    .map_err(ApiError::from_store)?;
    let items: Vec<TrackDto> = rows.into_iter().map(TrackDto::from).collect();
    Ok(Json(ListResponse::paginate(items, page.limit, |row| {
        row.id.clone()
    })))
}

/// `GET /api/v1/tracks/{track_id}`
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
    let genres = crate::store::listener::track_genres(api.pool(), track_key)
        .await
        .map_err(ApiError::from_store)?;
    Ok(Json(TrackDetailDto {
        track: TrackDto::from(detail.track),
        preferred_asset,
        genres,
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
}

/// `GET /api/v1/search`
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
    let limit = query.limit.unwrap_or(super::DEFAULT_PAGE_SIZE);
    if !(1..=MAX_PAGE_SIZE).contains(&limit) {
        return Err(ApiError::bad_request(
            "invalid_page",
            format!("limit must be between 1 and {MAX_PAGE_SIZE}"),
        ));
    }
    let filter = query.kind.as_deref().unwrap_or("all");
    let include = |kind: &str| matches!(filter, "all") || filter == kind;
    if !matches!(filter, "all" | "artists" | "releases" | "tracks") {
        return Err(ApiError::bad_request(
            "invalid_type",
            "type must be artists, releases or tracks",
        ));
    }
    let rows = query::search(
        api.pool(),
        authenticated.account_key,
        key.as_str(),
        i64::from(limit),
    )
    .await
    .map_err(ApiError::from_store)?;
    Ok(Json(SearchResponse {
        artists: if include("artists") {
            rows.artists.into_iter().map(ArtistDto::from).collect()
        } else {
            Vec::new()
        },
        releases: if include("releases") {
            rows.releases.into_iter().map(ReleaseDto::from).collect()
        } else {
            Vec::new()
        },
        tracks: if include("tracks") {
            rows.tracks.into_iter().map(TrackDto::from).collect()
        } else {
            Vec::new()
        },
    }))
}

fn api(state: &AppState) -> Result<&std::sync::Arc<super::NativeApi>, ApiError> {
    state
        .api()
        .ok_or_else(|| ApiError::unavailable("native API is not configured"))
}
