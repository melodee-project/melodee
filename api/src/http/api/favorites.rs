//! Account-scoped Track favorites over the native API.
//!
//! The account comes only from the authenticated session. Mutations are
//! idempotent (a retried PUT/DELETE reaches the same state) and follow canonical
//! Track identity, so asset replacement and membership changes preserve them.

use axum::Json;
use axum::extract::{Extension, Path, Query, State};
use melodee_domain::public_id::kind;
use serde::Serialize;

use super::catalog::{ArtistDto, ReleaseDto};
use super::{ApiError, Authenticated, ListResponse, PageQuery, path_id};
use crate::http::AppState;
use crate::store::catalog;
use crate::store::favorites;
use crate::store::query;

/// Favorite state DTO.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FavoriteDto {
    /// Canonical Track id.
    pub track_id: String,
    /// Current favorite state.
    pub favorite: bool,
}

/// `GET /api/v1/tracks/{track_id}/favorite`
pub async fn state(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(track_id): Path<String>,
) -> Result<Json<FavoriteDto>, ApiError> {
    let api = api(&state)?;
    let id = path_id::<kind::Track>(&track_id, "track")?;
    let key = query::track_key(api.pool(), id.as_uuid())
        .await
        .map_err(ApiError::from_store)?
        .ok_or_else(|| ApiError::not_found("track"))?;
    let favorite = favorites::is_favorite(api.pool(), authenticated.account_key, key)
        .await
        .map_err(ApiError::from_store)?;
    Ok(Json(FavoriteDto {
        track_id: id.to_hyphenated(),
        favorite,
    }))
}

/// `PUT /api/v1/tracks/{track_id}/favorite`
pub async fn set(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(track_id): Path<String>,
) -> Result<Json<FavoriteDto>, ApiError> {
    let api = api(&state)?;
    let id = path_id::<kind::Track>(&track_id, "track")?;
    let key = query::track_key(api.pool(), id.as_uuid())
        .await
        .map_err(ApiError::from_store)?
        .ok_or_else(|| ApiError::not_found("track"))?;
    favorites::set_favorite(api.pool(), authenticated.account_key, key, "native_api")
        .await
        .map_err(ApiError::from_store)?;
    Ok(Json(FavoriteDto {
        track_id: id.to_hyphenated(),
        favorite: true,
    }))
}

/// `DELETE /api/v1/tracks/{track_id}/favorite`
pub async fn remove(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(track_id): Path<String>,
) -> Result<Json<FavoriteDto>, ApiError> {
    let api = api(&state)?;
    let id = path_id::<kind::Track>(&track_id, "track")?;
    let key = query::track_key(api.pool(), id.as_uuid())
        .await
        .map_err(ApiError::from_store)?
        .ok_or_else(|| ApiError::not_found("track"))?;
    favorites::remove_favorite(api.pool(), authenticated.account_key, key)
        .await
        .map_err(ApiError::from_store)?;
    Ok(Json(FavoriteDto {
        track_id: id.to_hyphenated(),
        favorite: false,
    }))
}

/// `GET /api/v1/favorites`
pub async fn list(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Query(page): Query<PageQuery>,
) -> Result<Json<ListResponse<super::catalog::TrackDto>>, ApiError> {
    let api = api(&state)?;
    let page = page.parse()?;
    let rows = query::favorite_tracks_page(
        api.pool(),
        authenticated.account_key,
        page.after,
        page.limit,
    )
    .await
    .map_err(ApiError::from_store)?;
    let mut rows = rows;
    query::fill_track_context(api.pool(), &mut rows)
        .await
        .map_err(ApiError::from_store)?;
    let items: Vec<super::catalog::TrackDto> = rows
        .into_iter()
        .map(super::catalog::TrackDto::from)
        .collect();
    Ok(Json(ListResponse::paginate(items, page.limit, |row| {
        row.id.clone()
    })))
}

fn api(state: &AppState) -> Result<&std::sync::Arc<super::NativeApi>, ApiError> {
    state
        .api()
        .ok_or_else(|| ApiError::unavailable("native API is not configured"))
}

/// Artist favorite state DTO.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ArtistFavoriteDto {
    /// Canonical Artist id.
    pub artist_id: String,
    /// Current favorite state.
    pub favorite: bool,
}

/// Release favorite state DTO.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ReleaseFavoriteDto {
    /// Canonical Release id.
    pub release_id: String,
    /// Current favorite state.
    pub favorite: bool,
}

async fn artist_key(
    api: &super::NativeApi,
    artist_id: &str,
) -> Result<melodee_domain::ids::ArtistId, ApiError> {
    let public = path_id::<kind::Artist>(artist_id, "artist")?;
    catalog::artist_key(api.pool(), public)
        .await
        .map_err(ApiError::from_store)?
        .ok_or_else(|| ApiError::not_found("artist"))
}

async fn release_key(
    api: &super::NativeApi,
    release_id: &str,
) -> Result<melodee_domain::ids::ReleaseId, ApiError> {
    let public = path_id::<kind::Release>(release_id, "release")?;
    query::release_key(api.pool(), public.as_uuid())
        .await
        .map_err(ApiError::from_store)?
        .ok_or_else(|| ApiError::not_found("release"))
}

/// `GET /api/v1/artists/{artist_id}/favorite`
pub async fn artist_state(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(artist_id): Path<String>,
) -> Result<Json<ArtistFavoriteDto>, ApiError> {
    let api = api(&state)?;
    let id = path_id::<kind::Artist>(&artist_id, "artist")?;
    let key = artist_key(api, &artist_id).await?;
    let favorite = favorites::is_artist_favorite(api.pool(), authenticated.account_key, key)
        .await
        .map_err(ApiError::from_store)?;
    Ok(Json(ArtistFavoriteDto {
        artist_id: id.to_hyphenated(),
        favorite,
    }))
}

/// `PUT /api/v1/artists/{artist_id}/favorite`
pub async fn artist_set(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(artist_id): Path<String>,
) -> Result<Json<ArtistFavoriteDto>, ApiError> {
    let api = api(&state)?;
    let id = path_id::<kind::Artist>(&artist_id, "artist")?;
    let key = artist_key(api, &artist_id).await?;
    favorites::set_artist_favorite(api.pool(), authenticated.account_key, key, "native_api")
        .await
        .map_err(ApiError::from_store)?;
    Ok(Json(ArtistFavoriteDto {
        artist_id: id.to_hyphenated(),
        favorite: true,
    }))
}

/// `DELETE /api/v1/artists/{artist_id}/favorite`
pub async fn artist_remove(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(artist_id): Path<String>,
) -> Result<Json<ArtistFavoriteDto>, ApiError> {
    let api = api(&state)?;
    let id = path_id::<kind::Artist>(&artist_id, "artist")?;
    let key = artist_key(api, &artist_id).await?;
    favorites::remove_artist_favorite(api.pool(), authenticated.account_key, key)
        .await
        .map_err(ApiError::from_store)?;
    Ok(Json(ArtistFavoriteDto {
        artist_id: id.to_hyphenated(),
        favorite: false,
    }))
}

/// `GET /api/v1/releases/{release_id}/favorite`
pub async fn release_state(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(release_id): Path<String>,
) -> Result<Json<ReleaseFavoriteDto>, ApiError> {
    let api = api(&state)?;
    let id = path_id::<kind::Release>(&release_id, "release")?;
    let key = release_key(api, &release_id).await?;
    let favorite = favorites::is_release_favorite(api.pool(), authenticated.account_key, key)
        .await
        .map_err(ApiError::from_store)?;
    Ok(Json(ReleaseFavoriteDto {
        release_id: id.to_hyphenated(),
        favorite,
    }))
}

/// `PUT /api/v1/releases/{release_id}/favorite`
pub async fn release_set(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(release_id): Path<String>,
) -> Result<Json<ReleaseFavoriteDto>, ApiError> {
    let api = api(&state)?;
    let id = path_id::<kind::Release>(&release_id, "release")?;
    let key = release_key(api, &release_id).await?;
    favorites::set_release_favorite(api.pool(), authenticated.account_key, key, "native_api")
        .await
        .map_err(ApiError::from_store)?;
    Ok(Json(ReleaseFavoriteDto {
        release_id: id.to_hyphenated(),
        favorite: true,
    }))
}

/// `DELETE /api/v1/releases/{release_id}/favorite`
pub async fn release_remove(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(release_id): Path<String>,
) -> Result<Json<ReleaseFavoriteDto>, ApiError> {
    let api = api(&state)?;
    let id = path_id::<kind::Release>(&release_id, "release")?;
    let key = release_key(api, &release_id).await?;
    favorites::remove_release_favorite(api.pool(), authenticated.account_key, key)
        .await
        .map_err(ApiError::from_store)?;
    Ok(Json(ReleaseFavoriteDto {
        release_id: id.to_hyphenated(),
        favorite: false,
    }))
}

/// `GET /api/v1/favorites/artists`
pub async fn list_artists(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Query(page): Query<PageQuery>,
) -> Result<Json<ListResponse<ArtistDto>>, ApiError> {
    let api = api(&state)?;
    let page = page.parse()?;
    let rows = query::favorite_artists_page(
        api.pool(),
        authenticated.account_key,
        page.after,
        page.limit,
    )
    .await
    .map_err(ApiError::from_store)?;
    let items: Vec<ArtistDto> = rows.into_iter().map(ArtistDto::from).collect();
    Ok(Json(ListResponse::paginate(items, page.limit, |row| {
        row.id.clone()
    })))
}

/// `GET /api/v1/favorites/releases`
pub async fn list_releases(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Query(page): Query<PageQuery>,
) -> Result<Json<ListResponse<ReleaseDto>>, ApiError> {
    let api = api(&state)?;
    let page = page.parse()?;
    let rows = query::favorite_releases_page(
        api.pool(),
        authenticated.account_key,
        page.after,
        page.limit,
    )
    .await
    .map_err(ApiError::from_store)?;
    let items: Vec<ReleaseDto> = rows.into_iter().map(ReleaseDto::from).collect();
    Ok(Json(ListResponse::paginate(items, page.limit, |row| {
        row.id.clone()
    })))
}
