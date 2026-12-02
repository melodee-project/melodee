//! Account-scoped Track favorites over the native API.
//!
//! The account comes only from the authenticated session. Mutations are
//! idempotent (a retried PUT/DELETE reaches the same state) and follow canonical
//! Track identity, so asset replacement and membership changes preserve them.

use axum::Json;
use axum::extract::{Extension, Path, Query, State};
use melodee_domain::public_id::kind;
use serde::Serialize;

use super::{ApiError, Authenticated, ListResponse, PageQuery, path_id};
use crate::http::AppState;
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
