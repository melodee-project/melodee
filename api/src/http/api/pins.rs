//! Account-scoped pins on canonical Tracks, Artists and Releases.
//!
//! A pin is independent of a favorite and a rating. The account comes only from
//! the authenticated session; mutations are idempotent.

use axum::Json;
use axum::extract::{Extension, Path, State};
use melodee_domain::public_id::kind;
use serde::Serialize;

use super::{ApiError, Authenticated, path_id};
use crate::http::AppState;
use crate::store::{catalog, pins, query};

/// Track pin state.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct TrackPinDto {
    /// Canonical Track id.
    pub track_id: String,
    /// Current pin state.
    pub pinned: bool,
}

/// Artist pin state.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ArtistPinDto {
    /// Canonical Artist id.
    pub artist_id: String,
    /// Current pin state.
    pub pinned: bool,
}

/// Release pin state.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ReleasePinDto {
    /// Canonical Release id.
    pub release_id: String,
    /// Current pin state.
    pub pinned: bool,
}

fn api(state: &AppState) -> Result<std::sync::Arc<super::NativeApi>, ApiError> {
    state
        .api()
        .cloned()
        .ok_or_else(|| ApiError::unavailable("native API is not configured"))
}

async fn track_key(
    api: &super::NativeApi,
    track_id: &str,
) -> Result<melodee_domain::ids::TrackId, ApiError> {
    let public = path_id::<kind::Track>(track_id, "track")?;
    query::track_key(api.pool(), public.as_uuid())
        .await
        .map_err(ApiError::from_store)?
        .ok_or_else(|| ApiError::not_found("track"))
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

/// `GET /api/v1/tracks/{track_id}/pin`
pub async fn track_state(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(track_id): Path<String>,
) -> Result<Json<TrackPinDto>, ApiError> {
    let api = api(&state)?;
    let id = path_id::<kind::Track>(&track_id, "track")?;
    let key = track_key(&api, &track_id).await?;
    let pinned = pins::is_track_pinned(api.pool(), authenticated.account_key, key)
        .await
        .map_err(ApiError::from_store)?;
    Ok(Json(TrackPinDto {
        track_id: id.to_hyphenated(),
        pinned,
    }))
}

/// `PUT /api/v1/tracks/{track_id}/pin`
pub async fn track_set(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(track_id): Path<String>,
) -> Result<Json<TrackPinDto>, ApiError> {
    let api = api(&state)?;
    let id = path_id::<kind::Track>(&track_id, "track")?;
    let key = track_key(&api, &track_id).await?;
    pins::set_track_pin(api.pool(), authenticated.account_key, key, 0, "native_api")
        .await
        .map_err(ApiError::from_store)?;
    Ok(Json(TrackPinDto {
        track_id: id.to_hyphenated(),
        pinned: true,
    }))
}

/// `DELETE /api/v1/tracks/{track_id}/pin`
pub async fn track_remove(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(track_id): Path<String>,
) -> Result<Json<TrackPinDto>, ApiError> {
    let api = api(&state)?;
    let id = path_id::<kind::Track>(&track_id, "track")?;
    let key = track_key(&api, &track_id).await?;
    pins::remove_track_pin(api.pool(), authenticated.account_key, key)
        .await
        .map_err(ApiError::from_store)?;
    Ok(Json(TrackPinDto {
        track_id: id.to_hyphenated(),
        pinned: false,
    }))
}

/// `GET /api/v1/artists/{artist_id}/pin`
pub async fn artist_state(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(artist_id): Path<String>,
) -> Result<Json<ArtistPinDto>, ApiError> {
    let api = api(&state)?;
    let id = path_id::<kind::Artist>(&artist_id, "artist")?;
    let key = artist_key(&api, &artist_id).await?;
    let pinned = pins::is_artist_pinned(api.pool(), authenticated.account_key, key)
        .await
        .map_err(ApiError::from_store)?;
    Ok(Json(ArtistPinDto {
        artist_id: id.to_hyphenated(),
        pinned,
    }))
}

/// `PUT /api/v1/artists/{artist_id}/pin`
pub async fn artist_set(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(artist_id): Path<String>,
) -> Result<Json<ArtistPinDto>, ApiError> {
    let api = api(&state)?;
    let id = path_id::<kind::Artist>(&artist_id, "artist")?;
    let key = artist_key(&api, &artist_id).await?;
    pins::set_artist_pin(api.pool(), authenticated.account_key, key, 0, "native_api")
        .await
        .map_err(ApiError::from_store)?;
    Ok(Json(ArtistPinDto {
        artist_id: id.to_hyphenated(),
        pinned: true,
    }))
}

/// `DELETE /api/v1/artists/{artist_id}/pin`
pub async fn artist_remove(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(artist_id): Path<String>,
) -> Result<Json<ArtistPinDto>, ApiError> {
    let api = api(&state)?;
    let id = path_id::<kind::Artist>(&artist_id, "artist")?;
    let key = artist_key(&api, &artist_id).await?;
    pins::remove_artist_pin(api.pool(), authenticated.account_key, key)
        .await
        .map_err(ApiError::from_store)?;
    Ok(Json(ArtistPinDto {
        artist_id: id.to_hyphenated(),
        pinned: false,
    }))
}

/// `GET /api/v1/releases/{release_id}/pin`
pub async fn release_state(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(release_id): Path<String>,
) -> Result<Json<ReleasePinDto>, ApiError> {
    let api = api(&state)?;
    let id = path_id::<kind::Release>(&release_id, "release")?;
    let key = release_key(&api, &release_id).await?;
    let pinned = pins::is_release_pinned(api.pool(), authenticated.account_key, key)
        .await
        .map_err(ApiError::from_store)?;
    Ok(Json(ReleasePinDto {
        release_id: id.to_hyphenated(),
        pinned,
    }))
}

/// `PUT /api/v1/releases/{release_id}/pin`
pub async fn release_set(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(release_id): Path<String>,
) -> Result<Json<ReleasePinDto>, ApiError> {
    let api = api(&state)?;
    let id = path_id::<kind::Release>(&release_id, "release")?;
    let key = release_key(&api, &release_id).await?;
    pins::set_release_pin(api.pool(), authenticated.account_key, key, 0, "native_api")
        .await
        .map_err(ApiError::from_store)?;
    Ok(Json(ReleasePinDto {
        release_id: id.to_hyphenated(),
        pinned: true,
    }))
}

/// `DELETE /api/v1/releases/{release_id}/pin`
pub async fn release_remove(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(release_id): Path<String>,
) -> Result<Json<ReleasePinDto>, ApiError> {
    let api = api(&state)?;
    let id = path_id::<kind::Release>(&release_id, "release")?;
    let key = release_key(&api, &release_id).await?;
    pins::remove_release_pin(api.pool(), authenticated.account_key, key)
        .await
        .map_err(ApiError::from_store)?;
    Ok(Json(ReleasePinDto {
        release_id: id.to_hyphenated(),
        pinned: false,
    }))
}
