//! Explicit native playback presence.
//!
//! A client-managed occurrence sends PUT progress with a per-Track playback id
//! and cumulative listened milliseconds, then DELETE when it finishes or abandons
//! that occurrence. These are operational Now Playing operations only: they never
//! create a `listening_event`; the terminal play fact remains `POST /api/v1/plays`.

use axum::Json;
use axum::extract::{Extension, Query, State};
use axum::http::{HeaderMap, StatusCode, header};
use melodee_domain::reporting::Timestamp;
use serde::Deserialize;
use sqlx::types::Uuid;

use super::plays::MAX_PLAYED_MS;
use super::stream::native_device_key;
use super::{ApiError, Authenticated, path_id, system_now_ms};
use crate::http::AppState;
use crate::store::StoreError;
use crate::store::now_playing::{self, NewPresence};

/// Explicit native presence body.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PresenceUpdate {
    /// Canonical Track public id.
    pub track_id: String,
    /// Client-generated occurrence identity for this Track.
    pub playback_id: String,
    /// Current reported position.
    pub position_ms: u64,
    /// Cumulative listened milliseconds for this occurrence.
    pub played_ms: u64,
    /// `playing` or `paused`.
    pub state: String,
}

/// Explicit native presence clear query.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PresenceClear {
    /// Canonical Track public id.
    pub track_id: Option<String>,
    /// Current occurrence identity.
    pub playback_id: Option<String>,
}

fn map_store(error: StoreError) -> ApiError {
    match error {
        StoreError::InvalidInput(message) => ApiError::unprocessable("invalid_presence", message),
        StoreError::NotFound => ApiError::not_found("track"),
        other => ApiError::from_store(other),
    }
}

fn parse_playback_id(raw: &str) -> Result<Uuid, ApiError> {
    Uuid::parse_str(raw)
        .map_err(|_| ApiError::unprocessable("invalid_presence", "playbackId must be a UUID"))
}

fn device_key(authenticated: &Authenticated) -> Result<String, ApiError> {
    native_device_key(authenticated).ok_or_else(|| {
        ApiError::unprocessable(
            "invalid_presence",
            "the credential has no native device identity",
        )
    })
}

fn client_name(headers: &HeaderMap) -> Option<String> {
    headers
        .get(header::USER_AGENT)
        .and_then(|value| value.to_str().ok())
        .map(|value| value.chars().take(200).collect())
}

fn bounded_millis(value: u64, field: &str) -> Result<i64, ApiError> {
    if value > MAX_PLAYED_MS {
        return Err(ApiError::unprocessable(
            "invalid_presence",
            format!("{field} exceeds the accepted bound"),
        ));
    }
    i64::try_from(value)
        .map_err(|_| ApiError::unprocessable("invalid_presence", format!("{field} is too large")))
}

/// `PUT /api/v1/playback/presence`
///
/// Applies progress for the current occurrence, replaces a different current
/// occurrence, and ignores a delayed operation for a tombstoned occurrence. All
/// applied and ignored cases return `204`.
pub async fn set(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    headers: HeaderMap,
    Json(request): Json<PresenceUpdate>,
) -> Result<StatusCode, ApiError> {
    let api = api(&state)?;
    let track = path_id::<melodee_domain::public_id::kind::Track>(&request.track_id, "track")?;
    let playback_id = parse_playback_id(&request.playback_id)?;
    let state = match request.state.as_str() {
        "playing" => "playing",
        "paused" => "paused",
        _ => {
            return Err(ApiError::unprocessable(
                "invalid_presence",
                "state must be playing or paused",
            ));
        }
    };
    let position_ms = bounded_millis(request.position_ms, "positionMs")?;
    let played_ms = bounded_millis(request.played_ms, "playedMs")?;
    let now_ms = system_now_ms();
    let started_ms = now_ms.saturating_sub(request.position_ms);
    let key = device_key(&authenticated)?;
    let client_name = client_name(&headers);
    now_playing::set(
        api.pool(),
        &NewPresence {
            account: authenticated.account.public_id().as_uuid(),
            device_key: &key,
            device_label: None,
            client_name: client_name.as_deref(),
            protocol: "native_api",
            track,
            playback_id: Some(playback_id),
            played_ms: Some(played_ms),
            position_ms,
            started_at: Timestamp::from_millis(started_ms),
            last_seen_at: Timestamp::from_millis(now_ms),
            state,
        },
    )
    .await
    .map_err(map_store)?;
    Ok(StatusCode::NO_CONTENT)
}

/// `DELETE /api/v1/playback/presence?trackId=<id>&playbackId=<uuid>`
///
/// Clears only the matching current occurrence. A delayed or mismatched delete
/// is ignored and still returns `204`; no play fact is created.
pub async fn clear(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Query(query): Query<PresenceClear>,
) -> Result<StatusCode, ApiError> {
    let api = api(&state)?;
    let Some(track_param) = query.track_id.as_deref() else {
        return Err(ApiError::bad_request(
            "invalid_presence",
            "trackId and playbackId are required",
        ));
    };
    let Some(playback_param) = query.playback_id.as_deref() else {
        return Err(ApiError::bad_request(
            "invalid_presence",
            "trackId and playbackId are required",
        ));
    };
    let track = path_id::<melodee_domain::public_id::kind::Track>(track_param, "track")?;
    let playback_id = parse_playback_id(playback_param)?;
    let key = device_key(&authenticated)?;
    now_playing::clear_occurrence(
        api.pool(),
        authenticated.account.public_id().as_uuid(),
        &key,
        track,
        playback_id,
    )
    .await
    .map_err(map_store)?;
    Ok(StatusCode::NO_CONTENT)
}

fn api(state: &AppState) -> Result<&std::sync::Arc<super::NativeApi>, ApiError> {
    state
        .api()
        .ok_or_else(|| ApiError::unavailable("native API is not configured"))
}
