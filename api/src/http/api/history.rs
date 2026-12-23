//! Listening history and chart API (S4 C5).
//!
//! Everything here is account-scoped: the listener identity is taken from the
//! session, never from a parameter. Only qualified plays are reported; streaming
//! bytes never creates history.

use axum::Json;
use axum::extract::{Extension, Query, State};
use axum::http::{HeaderMap, HeaderValue, header};
use serde::{Deserialize, Serialize};

use super::{ApiError, Authenticated, default_page_size, max_page_size, system_now_ms};
use crate::http::AppState;
use crate::store::{history, query, reports};

/// Default report window in days.
pub const DEFAULT_WINDOW_DAYS: i64 = 30;
/// Maximum report window in days.
pub const MAX_WINDOW_DAYS: i64 = 366;
const DAY_MS: i64 = 24 * 60 * 60 * 1_000;

/// History query.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryQuery {
    /// Range start epoch milliseconds (default: 30 days before `toMillis`).
    pub from_millis: Option<i64>,
    /// Range end epoch milliseconds (exclusive; default: now).
    pub to_millis: Option<i64>,
    /// Page size.
    pub limit: Option<u32>,
    /// Opaque cursor.
    pub cursor: Option<String>,
}

/// History event DTO.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct HistoryEventDto {
    /// Event id.
    pub id: String,
    /// Track id.
    pub track_id: String,
    /// Track title.
    pub title: String,
    /// Occurrence epoch milliseconds.
    pub occurred_at_millis: i64,
    /// Played milliseconds.
    pub played_millis: i64,
    /// Playback source.
    pub source: String,
}

/// History page.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct HistoryPage {
    /// Events, newest first.
    pub items: Vec<HistoryEventDto>,
    /// Next cursor.
    pub next_cursor: Option<String>,
}

/// Recent query.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecentQuery {
    /// Maximum distinct Tracks.
    pub limit: Option<u32>,
}

/// Recently played Track DTO.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RecentTrackDto {
    /// Track id.
    pub track_id: String,
    /// Title.
    pub title: String,
    /// Last qualified play epoch milliseconds.
    pub last_played_at_millis: i64,
    /// Qualified plays in the window.
    pub play_count: i64,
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

/// Recent page.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RecentPage {
    /// Tracks.
    pub items: Vec<RecentTrackDto>,
}

/// Statistics query.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StatsQuery {
    /// Range start epoch milliseconds.
    pub from_millis: Option<i64>,
    /// Range end epoch milliseconds.
    pub to_millis: Option<i64>,
    /// IANA timezone used for local-day buckets (default UTC).
    pub timezone: Option<String>,
    /// Chart size (1–100).
    pub limit: Option<u32>,
}

/// Totals DTO.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct TotalsDto {
    /// Qualified plays.
    pub plays: i64,
    /// Played milliseconds.
    pub played_millis: i64,
    /// Distinct Tracks.
    pub distinct_tracks: i64,
    /// Distinct primary Artists.
    pub distinct_artists: i64,
    /// Distinct containing Releases.
    pub distinct_releases: i64,
}

/// Day bucket DTO.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DayDto {
    /// Local ISO date.
    pub date: String,
    /// Qualified plays.
    pub plays: i64,
    /// Played milliseconds.
    pub played_millis: i64,
}

/// Track chart DTO.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct TrackChartDto {
    /// Track id.
    pub track_id: String,
    /// Title.
    pub title: String,
    /// Plays.
    pub plays: i64,
    /// Played milliseconds.
    pub played_millis: i64,
}

/// Artist chart DTO.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ArtistChartDto {
    /// Artist id.
    pub artist_id: String,
    /// Name.
    pub name: String,
    /// Plays.
    pub plays: i64,
    /// Played milliseconds.
    pub played_millis: i64,
}

/// Release chart DTO.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ReleaseChartDto {
    /// Release id.
    pub release_id: String,
    /// Title.
    pub title: String,
    /// Plays.
    pub plays: i64,
    /// Played milliseconds.
    pub played_millis: i64,
}

/// Listening statistics DTO.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ListeningStatsDto {
    /// Effective range start.
    pub from_millis: i64,
    /// Effective range end (exclusive).
    pub to_millis: i64,
    /// Effective timezone.
    pub timezone: String,
    /// Totals.
    pub totals: TotalsDto,
    /// Local-day buckets.
    pub days: Vec<DayDto>,
    /// Top Tracks.
    pub top_tracks: Vec<TrackChartDto>,
    /// Top Artists.
    pub top_artists: Vec<ArtistChartDto>,
    /// Top Releases.
    pub top_releases: Vec<ReleaseChartDto>,
}

fn api(state: &AppState) -> Result<std::sync::Arc<super::NativeApi>, ApiError> {
    state
        .api()
        .cloned()
        .ok_or_else(|| ApiError::unavailable("native API is not configured"))
}

fn resolve_range(from: Option<i64>, to: Option<i64>) -> Result<(i64, i64), ApiError> {
    let now = i64::try_from(system_now_ms()).unwrap_or(i64::MAX);
    let to = to.unwrap_or(now);
    if to <= 0 {
        return Err(ApiError::bad_request(
            "invalid_range",
            "toMillis must be positive",
        ));
    }
    let from = from.unwrap_or_else(|| to.saturating_sub(DEFAULT_WINDOW_DAYS * DAY_MS));
    if from >= to {
        return Err(ApiError::bad_request(
            "invalid_range",
            "fromMillis must be before toMillis",
        ));
    }
    if to.saturating_sub(from) > MAX_WINDOW_DAYS * DAY_MS {
        return Err(ApiError::bad_request(
            "range_too_large",
            format!("the report window may not exceed {MAX_WINDOW_DAYS} days"),
        ));
    }
    Ok((from, to))
}

/// `GET /api/v1/history`
pub async fn history_page(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Query(query): Query<HistoryQuery>,
) -> Result<Json<HistoryPage>, ApiError> {
    let api = api(&state)?;
    let (from, to) = resolve_range(query.from_millis, query.to_millis)?;
    let max_size = max_page_size();
    let limit = query.limit.unwrap_or_else(default_page_size);
    if limit == 0 || limit > max_size {
        return Err(ApiError::bad_request(
            "invalid_limit",
            format!("limit must be 1-{max_size}"),
        ));
    }
    let after = match query.cursor.as_deref() {
        None => None,
        Some(value) => Some(history::decode_history_cursor(value).ok_or_else(|| {
            ApiError::bad_request(
                "invalid_cursor",
                "the cursor is not a valid history position",
            )
        })?),
    };
    let mut events = history::history(
        api.pool(),
        &authenticated.account_public(),
        from,
        to,
        after,
        limit,
    )
    .await
    .map_err(ApiError::from_store)?;
    let next_cursor = if u32::try_from(events.len()).unwrap_or(0) > limit {
        events.truncate(limit as usize);
        events.last().map(history::history_cursor)
    } else {
        None
    };
    Ok(Json(HistoryPage {
        items: events
            .into_iter()
            .map(|event| HistoryEventDto {
                id: event.public_id.to_hyphenated(),
                track_id: event.track.to_hyphenated(),
                title: event.title,
                occurred_at_millis: event.occurred_at_ms,
                played_millis: event.played_ms,
                source: event.source,
            })
            .collect(),
        next_cursor,
    }))
}

/// `GET /api/v1/history/recent`
pub async fn recent(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Query(query): Query<RecentQuery>,
) -> Result<Json<RecentPage>, ApiError> {
    let api = api(&state)?;
    let max_size = max_page_size();
    let limit = query.limit.unwrap_or_else(default_page_size);
    if limit == 0 || limit > max_size {
        return Err(ApiError::bad_request(
            "invalid_limit",
            format!("limit must be 1-{max_size}"),
        ));
    }
    let items = history::recent(api.pool(), &authenticated.account_public(), limit)
        .await
        .map_err(ApiError::from_store)?;
    let ids: Vec<sqlx::types::Uuid> = items.iter().map(|item| item.track.as_uuid()).collect();
    let mut context = query::track_context(api.pool(), &ids)
        .await
        .map_err(ApiError::from_store)?;
    Ok(Json(RecentPage {
        items: items
            .into_iter()
            .map(|item| {
                let track_context = context.remove(&item.track.as_uuid()).unwrap_or_default();
                RecentTrackDto {
                    track_id: item.track.to_hyphenated(),
                    title: item.title,
                    last_played_at_millis: item.last_played_ms,
                    play_count: item.play_count,
                    artist_id: track_context
                        .artist_id
                        .map(melodee_domain::public_id::PublicId::to_hyphenated),
                    artist_name: track_context.artist_name,
                    release_id: track_context
                        .release_id
                        .map(melodee_domain::public_id::PublicId::to_hyphenated),
                    release_title: track_context.release_title,
                    release_year: track_context.release_year,
                }
            })
            .collect(),
    }))
}

/// `GET /api/v1/stats/listening`
pub async fn listening_stats(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Query(query): Query<StatsQuery>,
) -> Result<Json<ListeningStatsDto>, ApiError> {
    let api = api(&state)?;
    let (from, to) = resolve_range(query.from_millis, query.to_millis)?;
    let max_size = max_page_size();
    let limit = query.limit.unwrap_or(10);
    if limit == 0 || limit > max_size {
        return Err(ApiError::bad_request(
            "invalid_limit",
            format!("limit must be 1-{max_size}"),
        ));
    }
    let timezone = query.timezone.unwrap_or_else(|| "UTC".to_owned());
    let report = history::report(
        api.pool(),
        &authenticated.account_public(),
        from,
        to,
        &timezone,
        limit,
    )
    .await
    .map_err(|error| match error {
        crate::store::StoreError::InvalidInput(message) => {
            ApiError::bad_request("invalid_timezone", message)
        }
        other => ApiError::from_store(other),
    })?;
    Ok(Json(ListeningStatsDto {
        from_millis: from,
        to_millis: to,
        timezone,
        totals: TotalsDto {
            plays: report.totals.plays,
            played_millis: report.totals.played_ms,
            distinct_tracks: report.totals.distinct_tracks,
            distinct_artists: report.totals.distinct_artists,
            distinct_releases: report.totals.distinct_releases,
        },
        days: report
            .days
            .into_iter()
            .map(|day| DayDto {
                date: day.date,
                plays: day.plays,
                played_millis: day.played_ms,
            })
            .collect(),
        top_tracks: report
            .top_tracks
            .into_iter()
            .map(|row| TrackChartDto {
                track_id: row.id.to_hyphenated(),
                title: row.name,
                plays: row.plays,
                played_millis: row.played_ms,
            })
            .collect(),
        top_artists: report
            .top_artists
            .into_iter()
            .map(|row| ArtistChartDto {
                artist_id: row.id.to_hyphenated(),
                name: row.name,
                plays: row.plays,
                played_millis: row.played_ms,
            })
            .collect(),
        top_releases: report
            .top_releases
            .into_iter()
            .map(|row| ReleaseChartDto {
                release_id: row.id.to_hyphenated(),
                title: row.title,
                plays: row.plays,
                played_millis: row.played_ms,
            })
            .collect(),
    }))
}

/// API-wide Catalog and qualified-play totals.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CatalogStatsDto {
    /// Qualified live plays across every account.
    pub plays: i64,
    /// Active canonical Artists (including the reserved system identity).
    pub artists: i64,
    /// Active Releases.
    pub releases: i64,
    /// Active Tracks.
    pub tracks: i64,
    /// Sum of known preferred durations.
    pub total_duration_ms: i64,
}

/// `GET /api/v1/stats/catalog`
///
/// Instance-wide, not listener-scoped: the dashboard shows the Catalog itself and
/// the total number of qualified plays the API has recorded. Only
/// `listening_event` rows with `qualification = 'qualified'` count; imported
/// summaries and legacy cumulative counters are not plays recorded by this API.
pub async fn catalog_stats(
    State(state): State<AppState>,
    Extension(_authenticated): Extension<Authenticated>,
) -> Result<(HeaderMap, Json<CatalogStatsDto>), ApiError> {
    let api = api(&state)?;
    let summary = reports::instance_summary(api.pool())
        .await
        .map_err(ApiError::from_store)?;
    let mut headers = HeaderMap::new();
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    Ok((
        headers,
        Json(CatalogStatsDto {
            plays: summary.plays,
            artists: summary.artists,
            releases: summary.releases,
            tracks: summary.tracks,
            total_duration_ms: summary.total_duration_ms,
        }),
    ))
}
