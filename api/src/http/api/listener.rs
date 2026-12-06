//! Canonical listener state API (S4 C3).
//!
//! Favorites, ratings, dislikes, preferences and genre exclusions are separate,
//! account-scoped facts on canonical Track identity. Genre exclusions only affect
//! automatic playback candidate selection; search, detail and explicit playback
//! never consult them.

use axum::Json;
use axum::extract::{Extension, Path, Query, State};
use axum::http::StatusCode;
use melodee_domain::public_id::kind;
use serde::{Deserialize, Serialize};

use super::{
    ApiError, Authenticated, ListResponse, Page, PageQuery, catalog::TrackDto, path_id,
    require_capability,
};
use crate::http::AppState;
use crate::store::catalog;
use crate::store::listener;
use crate::store::query;

/// Per-Track listener state.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct TrackListenerStateDto {
    /// Favorite.
    pub favorite: bool,
    /// Rating 1–5, or absent.
    pub rating: Option<i16>,
    /// Disliked.
    pub disliked: bool,
    /// Pinned.
    pub pinned: bool,
}

/// Rating body.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RatingBody {
    /// Rating 1–5.
    pub rating: i16,
}

/// Preference DTO.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PreferenceDto {
    /// Automatic playback enabled.
    pub autoplay_enabled: bool,
    /// Prefer lossless media.
    pub prefer_lossless: bool,
    /// Report qualifying plays.
    pub scrobble_enabled: bool,
    /// Excluded canonical genre public ids.
    pub excluded_genre_ids: Vec<String>,
}

/// Genre DTO.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct GenreDto {
    /// Public id.
    pub id: String,
    /// Registry index.
    pub id3_index: i32,
    /// Canonical name.
    pub name: String,
    /// Melodee extension rather than upstream ID3 baseline.
    pub extension: bool,
}

/// Genre registry response.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct GenreRegistryDto {
    /// Registry version.
    pub registry_version: u32,
    /// Genres in registry order.
    pub items: Vec<GenreDto>,
}

/// Autoplay candidate page.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AutoplayPage {
    /// Candidates.
    pub items: Vec<TrackDto>,
    /// Policy applied to the selection.
    pub policy: AutoplayPolicyDto,
}

/// Autoplay policy facts for the caller.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AutoplayPolicyDto {
    /// Whether autoplay is enabled for the account.
    pub enabled: bool,
    /// Excluded genre count.
    pub excluded_genres: u32,
    /// Whether disliked Tracks are excluded.
    pub excludes_disliked: bool,
    /// Whether explicit search/playback is affected.
    pub affects_explicit_playback: bool,
}

/// Autoplay query.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AutoplayQuery {
    /// Page size (1–100).
    pub limit: Option<u32>,
    /// Deterministic shuffle seed.
    pub seed: Option<String>,
}

/// Admin genre replacement body.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GenresBody {
    /// Canonical genre names; unknown names are rejected.
    pub genres: Vec<String>,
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

/// `GET /api/v1/tracks/{track_id}/listener-state`
pub async fn track_state(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(track_id): Path<String>,
) -> Result<Json<TrackListenerStateDto>, ApiError> {
    let api = api(&state)?;
    let track = track_key(&api, &track_id).await?;
    let state = listener::track_state(
        api.pool(),
        authenticated.account.public_id().as_uuid(),
        track,
    )
    .await
    .map_err(ApiError::from_store)?;
    Ok(Json(TrackListenerStateDto {
        favorite: state.favorite,
        rating: state.rating,
        disliked: state.disliked,
        pinned: state.pinned,
    }))
}

/// `PUT /api/v1/tracks/{track_id}/rating`
pub async fn set_rating(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(track_id): Path<String>,
    Json(body): Json<RatingBody>,
) -> Result<StatusCode, ApiError> {
    let api = api(&state)?;
    let track = track_key(&api, &track_id).await?;
    listener::set_rating(
        api.pool(),
        authenticated.account.public_id().as_uuid(),
        track,
        body.rating,
        "native",
    )
    .await
    .map_err(|error| match error {
        crate::store::StoreError::InvalidInput(message) => {
            ApiError::bad_request("invalid_rating", message)
        }
        other => ApiError::from_store(other),
    })?;
    Ok(StatusCode::NO_CONTENT)
}

/// `DELETE /api/v1/tracks/{track_id}/rating`
pub async fn clear_rating(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(track_id): Path<String>,
) -> Result<StatusCode, ApiError> {
    let api = api(&state)?;
    let track = track_key(&api, &track_id).await?;
    listener::remove_rating(
        api.pool(),
        authenticated.account.public_id().as_uuid(),
        track,
    )
    .await
    .map_err(ApiError::from_store)?;
    Ok(StatusCode::NO_CONTENT)
}

/// `PUT /api/v1/tracks/{track_id}/dislike`
pub async fn set_dislike(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(track_id): Path<String>,
) -> Result<StatusCode, ApiError> {
    let api = api(&state)?;
    let track = track_key(&api, &track_id).await?;
    listener::set_dislike(
        api.pool(),
        authenticated.account.public_id().as_uuid(),
        track,
        "native",
    )
    .await
    .map_err(ApiError::from_store)?;
    Ok(StatusCode::NO_CONTENT)
}

/// `DELETE /api/v1/tracks/{track_id}/dislike`
pub async fn clear_dislike(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(track_id): Path<String>,
) -> Result<StatusCode, ApiError> {
    let api = api(&state)?;
    let track = track_key(&api, &track_id).await?;
    listener::remove_dislike(
        api.pool(),
        authenticated.account.public_id().as_uuid(),
        track,
    )
    .await
    .map_err(ApiError::from_store)?;
    Ok(StatusCode::NO_CONTENT)
}

/// `GET /api/v1/auth/preferences`
pub async fn get_preferences(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
) -> Result<Json<PreferenceDto>, ApiError> {
    let api = api(&state)?;
    let preference = listener::preferences(api.pool(), authenticated.account.public_id().as_uuid())
        .await
        .map_err(ApiError::from_store)?;
    Ok(Json(PreferenceDto {
        autoplay_enabled: preference.autoplay_enabled,
        prefer_lossless: preference.prefer_lossless,
        scrobble_enabled: preference.scrobble_enabled,
        excluded_genre_ids: preference
            .excluded_genres
            .iter()
            .map(|genre| genre.to_hyphenated())
            .collect(),
    }))
}

/// `PUT /api/v1/auth/preferences`
pub async fn set_preferences(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Json(body): Json<PreferenceDto>,
) -> Result<Json<PreferenceDto>, ApiError> {
    let api = api(&state)?;
    if body.excluded_genre_ids.len() > 200 {
        return Err(ApiError::bad_request(
            "invalid_genres",
            "at most 200 genre exclusions are accepted",
        ));
    }
    let mut excluded = Vec::with_capacity(body.excluded_genre_ids.len());
    for value in &body.excluded_genre_ids {
        excluded.push(path_id::<kind::Genre>(value, "genre")?);
    }
    listener::set_preferences(
        api.pool(),
        authenticated.account.public_id().as_uuid(),
        &listener::ListenerPreference {
            autoplay_enabled: body.autoplay_enabled,
            prefer_lossless: body.prefer_lossless,
            scrobble_enabled: body.scrobble_enabled,
            excluded_genres: excluded,
        },
    )
    .await
    .map_err(|error| match error {
        crate::store::StoreError::NotFound => ApiError::not_found("genre"),
        other => ApiError::from_store(other),
    })?;
    get_preferences(State(state), Extension(authenticated)).await
}

/// `GET /api/v1/genres`
pub async fn genres(State(state): State<AppState>) -> Result<Json<GenreRegistryDto>, ApiError> {
    let api = api(&state)?;
    let items = listener::genres(api.pool())
        .await
        .map_err(ApiError::from_store)?;
    Ok(Json(GenreRegistryDto {
        registry_version: crate::genres::GENRE_REGISTRY_VERSION,
        items: items
            .into_iter()
            .map(|genre| GenreDto {
                id: genre.public_id.to_hyphenated(),
                id3_index: genre.id3_index,
                name: genre.name,
                extension: genre.extension,
            })
            .collect(),
    }))
}

/// `GET /api/v1/playback/autoplay`
pub async fn autoplay(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Query(query_params): Query<AutoplayQuery>,
) -> Result<Json<AutoplayPage>, ApiError> {
    let api = api(&state)?;
    let limit = query_params.limit.unwrap_or(25);
    if limit == 0 || limit > super::MAX_PAGE_SIZE {
        return Err(ApiError::bad_request(
            "invalid_limit",
            format!("limit must be 1-{}", super::MAX_PAGE_SIZE),
        ));
    }
    let seed = query_params.seed.unwrap_or_default();
    if seed.len() > 64 {
        return Err(ApiError::bad_request(
            "invalid_seed",
            "seed must be at most 64 characters",
        ));
    }
    let account = authenticated.account.public_id().as_uuid();
    let preference = listener::preferences(api.pool(), account)
        .await
        .map_err(ApiError::from_store)?;
    if !preference.autoplay_enabled {
        return Ok(Json(AutoplayPage {
            items: Vec::new(),
            policy: AutoplayPolicyDto {
                enabled: false,
                excluded_genres: u32::try_from(preference.excluded_genres.len()).unwrap_or(0),
                excludes_disliked: true,
                affects_explicit_playback: false,
            },
        }));
    }
    let ids = listener::autoplay_candidates(api.pool(), account, &seed, limit)
        .await
        .map_err(ApiError::from_store)?;
    let items = query::tracks_for_ids(api.pool(), authenticated.account_key, &ids)
        .await
        .map_err(ApiError::from_store)?;
    Ok(Json(AutoplayPage {
        items: items.into_iter().map(TrackDto::from).collect(),
        policy: AutoplayPolicyDto {
            enabled: true,
            excluded_genres: u32::try_from(preference.excluded_genres.len()).unwrap_or(0),
            excludes_disliked: true,
            affects_explicit_playback: false,
        },
    }))
}

/// `PUT /api/v1/admin/tracks/{track_id}/genres`
pub async fn admin_set_genres(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(track_id): Path<String>,
    Json(body): Json<GenresBody>,
) -> Result<Json<Vec<String>>, ApiError> {
    let api = require_capability(&state, &authenticated, "admin_catalog").await?;
    if body.genres.len() > 20 {
        return Err(ApiError::bad_request(
            "invalid_genres",
            "at most 20 canonical genres per Track",
        ));
    }
    let public = path_id::<kind::Track>(&track_id, "track")?;
    let actor = authenticated.account.public_id().to_hyphenated();
    listener::set_track_genres(
        api.pool(),
        public.as_uuid(),
        &body.genres,
        &format!("admin:{actor}"),
    )
    .await
    .map_err(|error| match error {
        crate::store::StoreError::InvalidInput(message) => {
            ApiError::bad_request("invalid_genres", message)
        }
        crate::store::StoreError::NotFound => ApiError::not_found("track"),
        other => ApiError::from_store(other),
    })?;
    let track = track_key(&api, &track_id).await?;
    Ok(Json(
        listener::track_genres(api.pool(), track)
            .await
            .map_err(ApiError::from_store)?,
    ))
}

/// One rated Artist.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RatedArtistDto {
    /// Canonical Artist id.
    pub id: String,
    /// Display name.
    pub name: String,
    /// Rating 1–5.
    pub rating: i16,
    /// Epoch milliseconds of the rating.
    pub rated_at_millis: i64,
}

/// One rated Release.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RatedReleaseDto {
    /// Canonical Release id.
    pub id: String,
    /// Release title.
    pub title: String,
    /// Main Artist display name.
    pub main_artist: String,
    /// Rating 1–5.
    pub rating: i16,
    /// Epoch milliseconds of the rating.
    pub rated_at_millis: i64,
}

/// One rated Track.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RatedTrackDto {
    /// Canonical Track id.
    pub id: String,
    /// Track title.
    pub title: String,
    /// Rating 1–5.
    pub rating: i16,
    /// Epoch milliseconds of the rating.
    pub rated_at_millis: i64,
}

/// Artist listener state.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ArtistListenerStateDto {
    /// Favorite.
    pub favorite: bool,
    /// Rating 1–5, or absent.
    pub rating: Option<i16>,
    /// Disliked.
    pub disliked: bool,
    /// Pinned.
    pub pinned: bool,
}

/// Release listener state.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ReleaseListenerStateDto {
    /// Favorite.
    pub favorite: bool,
    /// Rating 1–5, or absent.
    pub rating: Option<i16>,
    /// Disliked.
    pub disliked: bool,
    /// Pinned.
    pub pinned: bool,
}

/// `GET /api/v1/artists/{artist_id}/listener-state`
pub async fn artist_state(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(artist_id): Path<String>,
) -> Result<Json<ArtistListenerStateDto>, ApiError> {
    let api = api(&state)?;
    let key = artist_key(&api, &artist_id).await?;
    let favorite: Option<(i32,)> =
        sqlx::query_as("SELECT 1 FROM artist_favorite WHERE account_id = $1 AND artist_id = $2")
            .bind(authenticated.account_key)
            .bind(key.raw())
            .fetch_optional(api.pool())
            .await
            .map_err(|error| ApiError::from_store(crate::store::StoreError::Database(error)))?;
    let rating: Option<(i16,)> =
        sqlx::query_as("SELECT rating FROM artist_rating WHERE account_id = $1 AND artist_id = $2")
            .bind(authenticated.account_key)
            .bind(key.raw())
            .fetch_optional(api.pool())
            .await
            .map_err(|error| ApiError::from_store(crate::store::StoreError::Database(error)))?;
    let disliked: Option<(i32,)> =
        sqlx::query_as("SELECT 1 FROM artist_dislike WHERE account_id = $1 AND artist_id = $2")
            .bind(authenticated.account_key)
            .bind(key.raw())
            .fetch_optional(api.pool())
            .await
            .map_err(|error| ApiError::from_store(crate::store::StoreError::Database(error)))?;
    let pinned: Option<(i32,)> =
        sqlx::query_as("SELECT 1 FROM artist_pin WHERE account_id = $1 AND artist_id = $2")
            .bind(authenticated.account_key)
            .bind(key.raw())
            .fetch_optional(api.pool())
            .await
            .map_err(|error| ApiError::from_store(crate::store::StoreError::Database(error)))?;
    Ok(Json(ArtistListenerStateDto {
        favorite: favorite.is_some(),
        rating: rating.map(|(value,)| value),
        disliked: disliked.is_some(),
        pinned: pinned.is_some(),
    }))
}

/// `GET /api/v1/releases/{release_id}/listener-state`
pub async fn release_state(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(release_id): Path<String>,
) -> Result<Json<ReleaseListenerStateDto>, ApiError> {
    let api = api(&state)?;
    let key = release_key(&api, &release_id).await?;
    let favorite: Option<(i32,)> =
        sqlx::query_as("SELECT 1 FROM release_favorite WHERE account_id = $1 AND release_id = $2")
            .bind(authenticated.account_key)
            .bind(key.raw())
            .fetch_optional(api.pool())
            .await
            .map_err(|error| ApiError::from_store(crate::store::StoreError::Database(error)))?;
    let rating: Option<(i16,)> = sqlx::query_as(
        "SELECT rating FROM release_rating WHERE account_id = $1 AND release_id = $2",
    )
    .bind(authenticated.account_key)
    .bind(key.raw())
    .fetch_optional(api.pool())
    .await
    .map_err(|error| ApiError::from_store(crate::store::StoreError::Database(error)))?;
    let disliked: Option<(i32,)> =
        sqlx::query_as("SELECT 1 FROM release_dislike WHERE account_id = $1 AND release_id = $2")
            .bind(authenticated.account_key)
            .bind(key.raw())
            .fetch_optional(api.pool())
            .await
            .map_err(|error| ApiError::from_store(crate::store::StoreError::Database(error)))?;
    let pinned: Option<(i32,)> =
        sqlx::query_as("SELECT 1 FROM release_pin WHERE account_id = $1 AND release_id = $2")
            .bind(authenticated.account_key)
            .bind(key.raw())
            .fetch_optional(api.pool())
            .await
            .map_err(|error| ApiError::from_store(crate::store::StoreError::Database(error)))?;
    Ok(Json(ReleaseListenerStateDto {
        favorite: favorite.is_some(),
        rating: rating.map(|(value,)| value),
        disliked: disliked.is_some(),
        pinned: pinned.is_some(),
    }))
}

/// Bounded rating-filter query.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RatedQuery {
    /// Page size (1–100).
    pub limit: Option<u32>,
    /// Opaque public-id cursor.
    pub cursor: Option<String>,
    /// Inclusive minimum rating, default 1.
    pub min_rating: Option<i16>,
    /// Inclusive maximum rating, default 5.
    pub max_rating: Option<i16>,
}

impl RatedQuery {
    fn parse(&self) -> Result<(Page, i16, i16), ApiError> {
        let page = PageQuery {
            limit: self.limit,
            cursor: self.cursor.clone(),
        }
        .parse()?;
        let min = self.min_rating.unwrap_or(1);
        let max = self.max_rating.unwrap_or(5);
        if !(1..=5).contains(&min) || !(1..=5).contains(&max) || min > max {
            return Err(ApiError::bad_request(
                "invalid_rating_filter",
                "minRating and maxRating must be 1-5 and minRating <= maxRating",
            ));
        }
        Ok((page, min, max))
    }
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

fn rating_error(error: crate::store::StoreError) -> ApiError {
    match error {
        crate::store::StoreError::InvalidInput(message) => {
            ApiError::bad_request("invalid_rating", message)
        }
        other => ApiError::from_store(other),
    }
}

/// `PUT /api/v1/artists/{artist_id}/rating`
pub async fn set_artist_rating(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(artist_id): Path<String>,
    Json(body): Json<RatingBody>,
) -> Result<StatusCode, ApiError> {
    let api = api(&state)?;
    let key = artist_key(&api, &artist_id).await?;
    listener::set_artist_rating(
        api.pool(),
        authenticated.account.public_id().as_uuid(),
        key,
        body.rating,
        "native_api",
    )
    .await
    .map_err(rating_error)?;
    Ok(StatusCode::NO_CONTENT)
}

/// `DELETE /api/v1/artists/{artist_id}/rating`
pub async fn clear_artist_rating(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(artist_id): Path<String>,
) -> Result<StatusCode, ApiError> {
    let api = api(&state)?;
    let key = artist_key(&api, &artist_id).await?;
    listener::remove_artist_rating(api.pool(), authenticated.account.public_id().as_uuid(), key)
        .await
        .map_err(ApiError::from_store)?;
    Ok(StatusCode::NO_CONTENT)
}

/// `PUT /api/v1/releases/{release_id}/rating`
pub async fn set_release_rating(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(release_id): Path<String>,
    Json(body): Json<RatingBody>,
) -> Result<StatusCode, ApiError> {
    let api = api(&state)?;
    let key = release_key(&api, &release_id).await?;
    listener::set_release_rating(
        api.pool(),
        authenticated.account.public_id().as_uuid(),
        key,
        body.rating,
        "native_api",
    )
    .await
    .map_err(rating_error)?;
    Ok(StatusCode::NO_CONTENT)
}

/// `DELETE /api/v1/releases/{release_id}/rating`
pub async fn clear_release_rating(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(release_id): Path<String>,
) -> Result<StatusCode, ApiError> {
    let api = api(&state)?;
    let key = release_key(&api, &release_id).await?;
    listener::remove_release_rating(api.pool(), authenticated.account.public_id().as_uuid(), key)
        .await
        .map_err(ApiError::from_store)?;
    Ok(StatusCode::NO_CONTENT)
}

/// `GET /api/v1/ratings/artists`
pub async fn rated_artists(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Query(query): Query<RatedQuery>,
) -> Result<Json<ListResponse<RatedArtistDto>>, ApiError> {
    let api = api(&state)?;
    let (page, min, max) = query.parse()?;
    let rows = query::rated_artists_page(
        api.pool(),
        authenticated.account_key,
        min,
        max,
        page.after,
        page.limit,
    )
    .await
    .map_err(ApiError::from_store)?;
    let items: Vec<RatedArtistDto> = rows
        .into_iter()
        .map(|row| RatedArtistDto {
            id: row.public_id.to_hyphenated(),
            name: row.display_name,
            rating: row.rating,
            rated_at_millis: row.rated_at_ms,
        })
        .collect();
    Ok(Json(ListResponse::paginate(items, page.limit, |row| {
        row.id.clone()
    })))
}

/// `GET /api/v1/ratings/releases`
pub async fn rated_releases(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Query(query): Query<RatedQuery>,
) -> Result<Json<ListResponse<RatedReleaseDto>>, ApiError> {
    let api = api(&state)?;
    let (page, min, max) = query.parse()?;
    let rows = query::rated_releases_page(
        api.pool(),
        authenticated.account_key,
        min,
        max,
        page.after,
        page.limit,
    )
    .await
    .map_err(ApiError::from_store)?;
    let items: Vec<RatedReleaseDto> = rows
        .into_iter()
        .map(|row| RatedReleaseDto {
            id: row.public_id.to_hyphenated(),
            title: row.title,
            main_artist: row.main_artist,
            rating: row.rating,
            rated_at_millis: row.rated_at_ms,
        })
        .collect();
    Ok(Json(ListResponse::paginate(items, page.limit, |row| {
        row.id.clone()
    })))
}

/// `GET /api/v1/ratings/tracks`
pub async fn rated_tracks(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Query(query): Query<RatedQuery>,
) -> Result<Json<ListResponse<RatedTrackDto>>, ApiError> {
    let api = api(&state)?;
    let (page, min, max) = query.parse()?;
    let rows = query::rated_tracks_page(
        api.pool(),
        authenticated.account_key,
        min,
        max,
        page.after,
        page.limit,
    )
    .await
    .map_err(ApiError::from_store)?;
    let items: Vec<RatedTrackDto> = rows
        .into_iter()
        .map(|row| RatedTrackDto {
            id: row.public_id.to_hyphenated(),
            title: row.title,
            rating: row.rating,
            rated_at_millis: row.rated_at_ms,
        })
        .collect();
    Ok(Json(ListResponse::paginate(items, page.limit, |row| {
        row.id.clone()
    })))
}

/// `PUT /api/v1/artists/{artist_id}/dislike`
pub async fn set_artist_dislike(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(artist_id): Path<String>,
) -> Result<StatusCode, ApiError> {
    let api = api(&state)?;
    let key = artist_key(&api, &artist_id).await?;
    listener::set_artist_dislike(
        api.pool(),
        authenticated.account.public_id().as_uuid(),
        key,
        "native_api",
    )
    .await
    .map_err(ApiError::from_store)?;
    Ok(StatusCode::NO_CONTENT)
}

/// `DELETE /api/v1/artists/{artist_id}/dislike`
pub async fn clear_artist_dislike(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(artist_id): Path<String>,
) -> Result<StatusCode, ApiError> {
    let api = api(&state)?;
    let key = artist_key(&api, &artist_id).await?;
    listener::remove_artist_dislike(api.pool(), authenticated.account.public_id().as_uuid(), key)
        .await
        .map_err(ApiError::from_store)?;
    Ok(StatusCode::NO_CONTENT)
}

/// `PUT /api/v1/releases/{release_id}/dislike`
pub async fn set_release_dislike(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(release_id): Path<String>,
) -> Result<StatusCode, ApiError> {
    let api = api(&state)?;
    let key = release_key(&api, &release_id).await?;
    listener::set_release_dislike(
        api.pool(),
        authenticated.account.public_id().as_uuid(),
        key,
        "native_api",
    )
    .await
    .map_err(ApiError::from_store)?;
    Ok(StatusCode::NO_CONTENT)
}

/// `DELETE /api/v1/releases/{release_id}/dislike`
pub async fn clear_release_dislike(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(release_id): Path<String>,
) -> Result<StatusCode, ApiError> {
    let api = api(&state)?;
    let key = release_key(&api, &release_id).await?;
    listener::remove_release_dislike(api.pool(), authenticated.account.public_id().as_uuid(), key)
        .await
        .map_err(ApiError::from_store)?;
    Ok(StatusCode::NO_CONTENT)
}
