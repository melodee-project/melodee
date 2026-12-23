//! Administrative Now Playing surface.
//!
//! The list is an inference, not a play fact: it reports one row per account and
//! device that most recently reported starting (or continuing) a Track, while the
//! remaining verified duration plus a grace window has not elapsed. The underlying
//! `listening_event` facts are unchanged, and this route never records a play.
//!
//! The route is administrative (`admin_reports`) because it exposes account and
//! device identity across the instance. Protocol adapters receive a caller-scoped
//! view from the store instead. Explicit native presence adds listened time and a
//! policy/threshold projection; completed and skipped occurrences are cleared and
//! remain only in the terminal play history.

use axum::Json;
use axum::extract::{Extension, Query, State};
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use melodee_domain::reporting::PlaybackPolicy;
use serde::{Deserialize, Serialize};

use super::{ApiError, Authenticated, require_capability};
use crate::http::AppState;
use crate::store::now_playing::{self, PresenceItem};

const CAPABILITY: &str = "admin_reports";
const DEFAULT_LIMIT: u32 = 200;
const MAX_LIMIT: u32 = now_playing::MAX_LIST;

/// Query for the administrative Now Playing list.
#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct NowPlayingQuery {
    /// Maximum rows to return (1-500, default 200).
    pub limit: Option<u32>,
}

/// One likely-playing account/device session.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct NowPlayingItemDto {
    /// Account public id.
    pub account_id: String,
    /// Account display name.
    pub account_display_name: String,
    /// Stable device identity.
    pub device_id: String,
    /// Operator-supplied device label, when known.
    pub device_label: Option<String>,
    /// Client name reported by the protocol, when known.
    pub client_name: Option<String>,
    /// Playback protocol (`native_api`, `opensubsonic` or `jellyfin`).
    pub protocol: String,
    /// Canonical Track public id.
    pub track_id: String,
    /// Track title.
    pub track_title: String,
    /// Primary Release Artist name, when known.
    pub artist_name: Option<String>,
    /// Containing Release title, when known.
    pub release_title: Option<String>,
    /// Playback start epoch milliseconds.
    pub started_at_millis: i64,
    /// Last observation epoch milliseconds.
    pub last_seen_at_millis: i64,
    /// Last reported position in milliseconds.
    pub position_millis: i64,
    /// Verified preferred-asset duration in milliseconds.
    pub duration_millis: i64,
    /// Instant after which the session is no longer likely playing.
    pub expected_end_at_millis: i64,
    /// Cumulative listened milliseconds reported by an explicit client.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub played_ms: Option<i64>,
    /// Whether the current playback policy's scrobble thresholds have been met.
    ///
    /// Omitted when listened time was not explicitly reported, and also when an
    /// explicit occurrence has no verified Track duration to apply the fraction.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scrobble_threshold_reached: Option<bool>,
    /// `playing` or `paused` (paused rows are not returned).
    pub state: String,
}

/// Administrative Now Playing response.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct NowPlayingListDto {
    /// Response generation epoch milliseconds.
    pub generated_at_millis: i64,
    /// Grace applied after the expected end.
    pub grace_millis: i64,
    /// Likely-playing sessions, newest observation first.
    pub items: Vec<NowPlayingItemDto>,
}

fn threshold_reached(
    played_ms: Option<i64>,
    duration_ms: i64,
    policy: &PlaybackPolicy,
) -> Option<bool> {
    let played_ms = played_ms?;
    if duration_ms <= 0 {
        return None;
    }
    let played = u64::try_from(played_ms).unwrap_or(0);
    let duration = u64::try_from(duration_ms).unwrap_or(0);
    Some(
        played >= policy.minimum_played_ms
            && u128::from(played) * 10_000
                >= u128::from(duration) * u128::from(policy.minimum_fraction_basis_points),
    )
}

fn item_dto(item: PresenceItem, grace_ms: i64, policy: &PlaybackPolicy) -> NowPlayingItemDto {
    let expected_end_at_millis = now_playing::expected_end_ms(&item, grace_ms);
    let scrobble_threshold_reached = threshold_reached(item.played_ms, item.duration_ms, policy);
    NowPlayingItemDto {
        account_id: item.account.to_hyphenated(),
        account_display_name: item.account_display_name,
        device_id: item.device_key,
        device_label: item.device_label,
        client_name: item.client_name,
        protocol: item.protocol,
        track_id: item.track.to_hyphenated(),
        track_title: item.track_title,
        artist_name: item.artist_name,
        release_title: item.release_title,
        started_at_millis: item.started_at_ms,
        last_seen_at_millis: item.last_seen_at_ms,
        position_millis: item.position_ms,
        duration_millis: item.duration_ms,
        expected_end_at_millis,
        played_ms: item.played_ms,
        scrobble_threshold_reached,
        state: item.state,
    }
}

/// `GET /api/v1/admin/now-playing`
pub async fn admin_list(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Query(query): Query<NowPlayingQuery>,
) -> Result<Response, ApiError> {
    let api = require_capability(&state, &authenticated, CAPABILITY).await?;
    let limit = query.limit.unwrap_or(DEFAULT_LIMIT);
    if limit == 0 || limit > MAX_LIMIT {
        return Err(ApiError::bad_request(
            "invalid_limit",
            format!("limit must be between 1 and {MAX_LIMIT}"),
        ));
    }
    let now_ms = i64::try_from(super::system_now_ms()).unwrap_or(i64::MAX);
    let grace_ms = now_playing::LIKELY_PLAYING_GRACE_MS;
    let policy = api.policy();
    let items = now_playing::list(api.pool(), None, now_ms, grace_ms, limit)
        .await
        .map_err(ApiError::from_store)?;
    let body = Json(NowPlayingListDto {
        generated_at_millis: now_ms,
        grace_millis: grace_ms,
        items: items
            .into_iter()
            .map(|item| item_dto(item, grace_ms, &policy))
            .collect(),
    });
    let mut response = (StatusCode::OK, body).into_response();
    response.headers_mut().insert(
        header::CACHE_CONTROL,
        header::HeaderValue::from_static("no-store"),
    );
    Ok(response)
}
