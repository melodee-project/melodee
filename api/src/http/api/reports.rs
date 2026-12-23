//! Reporting API (S2-06).
//!
//! Reports are capability-gated (`admin_reports`), read durable business facts and
//! carry dictionary version, generation instant and coverage. Ingestion buckets
//! are recomputed idempotently for the requested bounded range before they are
//! returned. CSV output is bounded and formula-safe.

use axum::Json;
use axum::extract::{Extension, Query, State};
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use serde::{Deserialize, Serialize};
use sqlx::types::Uuid;
use std::fmt::Write;
use std::time::Instant;

use super::{ApiError, Authenticated, require_capability};
use crate::http::AppState;
use crate::store::reports::{self, IngestionReport, SnapshotKind, SnapshotMeta};

const CAPABILITY: &str = "admin_reports";
const DEFAULT_RANGE_MS: u64 = 30 * 24 * 60 * 60 * 1_000;
const MAX_RANGE_MS: u64 = 366 * 24 * 60 * 60 * 1_000;

/// Report query parameters.
#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ReportQuery {
    /// Inclusive start epoch milliseconds.
    pub from_millis: Option<u64>,
    /// Inclusive end epoch milliseconds.
    pub to_millis: Option<u64>,
    /// `json` (default) or `csv`.
    pub format: Option<String>,
    /// Explicit IANA reporting timezone (default UTC).
    pub timezone: Option<String>,
}

struct Range {
    from: u64,
    to: u64,
}

fn range(query: &ReportQuery) -> Result<Range, ApiError> {
    let now = super::system_now_ms();
    let to = query.to_millis.unwrap_or(now);
    let from = query
        .from_millis
        .unwrap_or_else(|| to.saturating_sub(DEFAULT_RANGE_MS));
    if from > to {
        return Err(ApiError::bad_request(
            "invalid_range",
            "fromMillis must not be after toMillis",
        ));
    }
    if to.saturating_sub(from) > MAX_RANGE_MS {
        return Err(ApiError::bad_request(
            "invalid_range",
            "report range must not exceed 366 days",
        ));
    }
    Ok(Range { from, to })
}

fn wants_csv(query: &ReportQuery) -> bool {
    query.format.as_deref() == Some("csv")
}

fn timed(mut response: Response, started: Instant, domain: &str) -> Response {
    let elapsed = started.elapsed().as_secs_f64() * 1000.0;
    if let Ok(value) =
        header::HeaderValue::from_str(&format!("report;desc=\"{domain}\";dur={elapsed:.3}"))
    {
        response
            .headers_mut()
            .insert(header::HeaderName::from_static("server-timing"), value);
    }
    response
}

fn csv_response(filename: &str, body: String) -> Response {
    let mut response = (
        StatusCode::OK,
        [(header::CONTENT_TYPE, "text/csv; charset=utf-8")],
        body,
    )
        .into_response();
    if let Ok(value) = header::HeaderValue::from_str(&format!("attachment; filename={filename}")) {
        response
            .headers_mut()
            .insert(header::CONTENT_DISPOSITION, value);
    }
    response
}

/// `GET /api/v1/admin/reports/catalog`
pub async fn catalog(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Query(query): Query<ReportQuery>,
) -> Result<Response, ApiError> {
    let started = Instant::now();
    let domain = "catalog";
    let api = require_capability(&state, &authenticated, CAPABILITY).await?;
    let summary = reports::catalog_summary(api.pool())
        .await
        .map_err(ApiError::from_store)?;
    if !wants_csv(&query) {
        return Ok(timed(Json(summary).into_response(), started, domain));
    }
    let mut csv = String::from("metric,value\n");
    for (metric, value) in [
        ("artists", summary.artists),
        ("systemArtists", summary.system_artists),
        ("releases", summary.releases),
        ("tracks", summary.tracks),
        ("memberships", summary.memberships),
        ("playableTracks", summary.playable_tracks),
        ("unknownDurationTracks", summary.unknown_duration_tracks),
        (
            "tracksWithoutPreferredAsset",
            summary.tracks_without_preferred_asset,
        ),
        ("totalDurationMs", summary.total_duration_ms),
        ("dictionaryVersion", i64::from(summary.dictionary_version)),
    ] {
        let _ = writeln!(csv, "{},{}", reports::csv_cell(metric), value);
    }
    Ok(timed(
        csv_response("catalog-report.csv", csv),
        started,
        domain,
    ))
}

/// ADR-0053 completeness query parameters.
#[derive(Debug, Clone, Deserialize, Default)]
pub struct CompletenessQuery {
    /// Public-id cursor: only releases after this one.
    pub after: Option<String>,
    /// Page size (default 100, max 1000).
    pub limit: Option<i64>,
    /// `json` (default) or `csv`.
    pub format: Option<String>,
}

/// One serialized completeness row.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct CompletenessRow {
    /// Release public id.
    public_id: String,
    /// Release title.
    title: String,
    /// Main artist display name.
    artist: String,
    /// Original year.
    year: i16,
    /// Committed membership count.
    committed: i64,
    /// Latest observed intended track count.
    observed: Option<i32>,
    /// Missing tracks.
    missing: i64,
    /// Open review cases on the source.
    open_reviews: i64,
}

/// `GET /api/v1/admin/reports/completeness`
pub async fn completeness(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Query(query): Query<CompletenessQuery>,
) -> Result<Response, ApiError> {
    let started = Instant::now();
    let domain = "completeness";
    let api = require_capability(&state, &authenticated, CAPABILITY).await?;
    let after = query
        .after
        .as_deref()
        .map(|value| {
            Uuid::parse_str(value)
                .map_err(|_| ApiError::bad_request("invalid_cursor", "after must be a public id"))
        })
        .transpose()
        .map_err(|error: ApiError| error)?;
    let limit = query.limit.unwrap_or(100).clamp(1, 1000);
    let items = reports::completeness_page(api.pool(), after, limit)
        .await
        .map_err(ApiError::from_store)?;
    let rows: Vec<CompletenessRow> = items
        .iter()
        .map(|item| CompletenessRow {
            public_id: item.public_id.to_string(),
            title: item.title.clone(),
            artist: item.artist.clone(),
            year: item.year,
            committed: item.committed,
            observed: item.observed,
            missing: item.missing,
            open_reviews: item.open_reviews,
        })
        .collect();
    if query.format.as_deref() != Some("csv") {
        return Ok(timed(
            Json(serde_json::json!({ "items": rows, "count": rows.len() })).into_response(),
            started,
            domain,
        ));
    }
    let mut csv = String::from(
        "release_public_id,title,artist,year,committed_tracks,observed_tracks,missing,open_reviews\n",
    );
    for item in &items {
        let _ = writeln!(
            csv,
            "{},{},{},{},{},{},{},{}",
            item.public_id,
            reports::csv_cell(&item.title),
            reports::csv_cell(&item.artist),
            item.year,
            item.committed,
            item.observed.unwrap_or_default(),
            item.missing,
            item.open_reviews
        );
    }
    Ok(timed(
        csv_response("release-completeness.csv", csv),
        started,
        domain,
    ))
}

/// Missing-artwork report query parameters.
#[derive(Debug, Clone, Deserialize, Default)]
pub struct MissingArtworkQuery {
    /// Public-id cursor: only rows after this one.
    pub cursor: Option<String>,
    /// Page size (default 100, max 1000).
    pub limit: Option<i64>,
    /// `json` (default) or `csv`.
    pub format: Option<String>,
}

/// One serialized missing release-artwork row.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct MissingReleaseArtworkRow {
    /// Release public id.
    public_id: String,
    /// Release title.
    title: String,
    /// Main Artist display name.
    artist: String,
    /// Main Artist public id.
    artist_id: String,
    /// Original year.
    year: i16,
    /// `real` or `virtual`.
    release_kind: String,
    /// Release membership count.
    track_count: i64,
    /// Whether non-retired additional artwork still exists.
    has_additional_artwork: bool,
}

/// One serialized missing artist-artwork row.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct MissingArtistArtworkRow {
    /// Artist public id.
    public_id: String,
    /// Artist display name.
    display_name: String,
    /// Artist kind.
    kind: String,
    /// Active releases whose main Artist is this artist.
    release_count: i64,
    /// Whether non-retired additional artwork still exists.
    has_additional_artwork: bool,
}

fn missing_artwork_cursor(query: &MissingArtworkQuery) -> Result<Option<Uuid>, ApiError> {
    query
        .cursor
        .as_deref()
        .map(|value| {
            Uuid::parse_str(value)
                .map_err(|_| ApiError::bad_request("invalid_cursor", "cursor must be a public id"))
        })
        .transpose()
}

/// `GET /api/v1/admin/reports/releases/missing-artwork`
pub async fn missing_release_artwork(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Query(query): Query<MissingArtworkQuery>,
) -> Result<Response, ApiError> {
    let started = Instant::now();
    let domain = "missing-release-artwork";
    let api = require_capability(&state, &authenticated, CAPABILITY).await?;
    let after = missing_artwork_cursor(&query)?;
    let limit = query.limit.unwrap_or(100).clamp(1, 1000);
    let items = reports::missing_release_artwork_page(api.pool(), after, limit)
        .await
        .map_err(ApiError::from_store)?;
    let rows: Vec<MissingReleaseArtworkRow> = items
        .iter()
        .map(|item| MissingReleaseArtworkRow {
            public_id: item.public_id.to_string(),
            title: item.title.clone(),
            artist: item.artist.clone(),
            artist_id: item.artist_id.to_string(),
            year: item.year,
            release_kind: item.release_kind.clone(),
            track_count: item.track_count,
            has_additional_artwork: item.has_additional_artwork,
        })
        .collect();
    if query.format.as_deref() != Some("csv") {
        return Ok(timed(
            Json(serde_json::json!({ "items": rows, "count": rows.len() })).into_response(),
            started,
            domain,
        ));
    }
    let mut csv = String::from(
        "release_public_id,title,artist,artist_id,year,release_kind,track_count,has_additional_artwork\n",
    );
    for item in &items {
        let _ = writeln!(
            csv,
            "{},{},{},{},{},{},{},{}",
            item.public_id,
            reports::csv_cell(&item.title),
            reports::csv_cell(&item.artist),
            item.artist_id,
            item.year,
            reports::csv_cell(&item.release_kind),
            item.track_count,
            item.has_additional_artwork
        );
    }
    Ok(timed(
        csv_response("releases-missing-artwork.csv", csv),
        started,
        domain,
    ))
}

/// `GET /api/v1/admin/reports/artists/missing-artwork`
pub async fn missing_artist_artwork(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Query(query): Query<MissingArtworkQuery>,
) -> Result<Response, ApiError> {
    let started = Instant::now();
    let domain = "missing-artist-artwork";
    let api = require_capability(&state, &authenticated, CAPABILITY).await?;
    let after = missing_artwork_cursor(&query)?;
    let limit = query.limit.unwrap_or(100).clamp(1, 1000);
    let items = reports::missing_artist_artwork_page(api.pool(), after, limit)
        .await
        .map_err(ApiError::from_store)?;
    let rows: Vec<MissingArtistArtworkRow> = items
        .iter()
        .map(|item| MissingArtistArtworkRow {
            public_id: item.public_id.to_string(),
            display_name: item.display_name.clone(),
            kind: item.kind.clone(),
            release_count: item.release_count,
            has_additional_artwork: item.has_additional_artwork,
        })
        .collect();
    if query.format.as_deref() != Some("csv") {
        return Ok(timed(
            Json(serde_json::json!({ "items": rows, "count": rows.len() })).into_response(),
            started,
            domain,
        ));
    }
    let mut csv =
        String::from("artist_public_id,display_name,kind,release_count,has_additional_artwork\n");
    for item in &items {
        let _ = writeln!(
            csv,
            "{},{},{},{},{}",
            item.public_id,
            reports::csv_cell(&item.display_name),
            reports::csv_cell(&item.kind),
            item.release_count,
            item.has_additional_artwork
        );
    }
    Ok(timed(
        csv_response("artists-missing-artwork.csv", csv),
        started,
        domain,
    ))
}

/// `GET /api/v1/admin/reports/storage`
pub async fn storage(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Query(query): Query<ReportQuery>,
) -> Result<Response, ApiError> {
    let started = Instant::now();
    let domain = "storage";
    let api = require_capability(&state, &authenticated, CAPABILITY).await?;
    let summary = reports::storage_summary(api.pool())
        .await
        .map_err(ApiError::from_store)?;
    if !wants_csv(&query) {
        return Ok(timed(Json(summary).into_response(), started, domain));
    }
    let mut csv = String::from("metric,key,value\n");
    for (key, value) in &summary.volumes {
        reports::push_metric_row(&mut csv, "volumes", key, value);
    }
    for (key, value) in &summary.assets_by_lifecycle {
        reports::push_metric_row(&mut csv, "assetsByLifecycle", key, value);
    }
    for (key, value) in &summary.locations_by_state {
        reports::push_metric_row(&mut csv, "locationsByState", key, value);
    }
    reports::push_metric_row(&mut csv, "availableBytes", "", summary.available_bytes);
    reports::push_metric_row(
        &mut csv,
        "retiredLocationBytes",
        "",
        summary.retired_location_bytes,
    );
    Ok(timed(
        csv_response("storage-report.csv", csv),
        started,
        domain,
    ))
}

/// `GET /api/v1/admin/reports/quality`
pub async fn quality(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Query(query): Query<ReportQuery>,
) -> Result<Response, ApiError> {
    let started = Instant::now();
    let domain = "quality";
    let api = require_capability(&state, &authenticated, CAPABILITY).await?;
    let summary = reports::quality_summary(api.pool())
        .await
        .map_err(ApiError::from_store)?;
    if !wants_csv(&query) {
        return Ok(timed(Json(summary).into_response(), started, domain));
    }
    let mut csv = String::from("metric,key,value\n");
    for (key, value) in &summary.review_by_state {
        reports::push_metric_row(&mut csv, "reviewByState", key, value);
    }
    for (key, value) in &summary.open_review_by_reason {
        reports::push_metric_row(&mut csv, "openReviewByReason", key, value);
    }
    for (key, value) in &summary.attempt_outcomes_24h {
        reports::push_metric_row(&mut csv, "attemptOutcome24h", key, value);
    }
    for (key, value) in &summary.effect_outcomes {
        reports::push_metric_row(&mut csv, "effectOutcome", key, value);
    }
    reports::push_metric_row(&mut csv, "openReviews", "", summary.open_reviews);
    reports::push_metric_row(
        &mut csv,
        "assessmentCoverage",
        "",
        &summary.assessment_coverage,
    );
    Ok(timed(
        csv_response("quality-report.csv", csv),
        started,
        domain,
    ))
}

/// `GET /api/v1/admin/reports/providers`
pub async fn providers(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Query(query): Query<ReportQuery>,
) -> Result<Response, ApiError> {
    let started = Instant::now();
    let domain = "providers";
    let api = require_capability(&state, &authenticated, CAPABILITY).await?;
    let summary = reports::provider_summary(api.pool())
        .await
        .map_err(ApiError::from_store)?;
    if !wants_csv(&query) {
        return Ok(timed(Json(summary).into_response(), started, domain));
    }
    let mut csv = String::from("metric,key,value\n");
    for (key, value) in &summary.snapshots_by_status {
        reports::push_metric_row(&mut csv, "snapshotStatus", key, value);
    }
    for (key, value) in &summary.snapshots_by_provider {
        reports::push_metric_row(&mut csv, "snapshotProvider", key, value);
    }
    for (metric, value) in [
        ("cacheEntries", summary.cache_entries),
        ("negativeCacheEntries", summary.negative_cache_entries),
        ("expiredCacheEntries", summary.expired_cache_entries),
        ("budgetWindows", summary.budget_windows),
        ("circuits", summary.circuits),
        ("openCircuits", summary.open_circuits),
    ] {
        reports::push_metric_row(&mut csv, metric, "", value);
    }
    Ok(timed(
        csv_response("provider-report.csv", csv),
        started,
        domain,
    ))
}

/// `GET /api/v1/admin/reports/jobs`
pub async fn jobs(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Query(query): Query<ReportQuery>,
) -> Result<Response, ApiError> {
    let started = Instant::now();
    let domain = "jobs";
    let api = require_capability(&state, &authenticated, CAPABILITY).await?;
    let summary = reports::job_summary(api.pool())
        .await
        .map_err(ApiError::from_store)?;
    if !wants_csv(&query) {
        return Ok(timed(Json(summary).into_response(), started, domain));
    }
    let mut csv = String::from("metric,key,value\n");
    for (key, value) in &summary.by_state {
        reports::push_metric_row(&mut csv, "byState", key, value);
    }
    for (key, value) in &summary.by_kind {
        reports::push_metric_row(&mut csv, "byKind", key, value);
    }
    for (key, value) in &summary.recent_attempt_outcomes {
        reports::push_metric_row(&mut csv, "recentAttemptOutcome", key, value);
    }
    reports::push_metric_row(
        &mut csv,
        "oldestQueuedAgeMs",
        "",
        summary.oldest_queued_age_ms.unwrap_or(0),
    );
    reports::push_metric_row(&mut csv, "retrying", "", summary.retrying);
    reports::push_metric_row(&mut csv, "failed", "", summary.failed);
    reports::push_metric_row(&mut csv, "cancelRequested", "", summary.cancel_requested);
    Ok(timed(
        csv_response("operations-report.csv", csv),
        started,
        domain,
    ))
}

/// `GET /api/v1/admin/reports/ingestion?fromMillis=&toMillis=&format=json|csv`
pub async fn ingestion(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Query(query): Query<ReportQuery>,
) -> Result<Response, ApiError> {
    let api = require_capability(&state, &authenticated, CAPABILITY).await?;
    let range = range(&query)?;
    let format = query.format.as_deref().unwrap_or("json");
    if !matches!(format, "json" | "csv") {
        return Err(ApiError::bad_request(
            "invalid_format",
            "format must be json or csv",
        ));
    }
    let timezone = query.timezone.as_deref().unwrap_or("UTC");
    let report: IngestionReport = reports::ingestion_report(
        api.pool(),
        melodee_domain::reporting::Timestamp::from_millis(range.from),
        melodee_domain::reporting::Timestamp::from_millis(range.to),
        timezone,
    )
    .await
    .map_err(ApiError::from_store)?;
    if format == "csv" {
        let csv = reports::ingestion_csv(&report);
        let mut response = (
            StatusCode::OK,
            [(header::CONTENT_TYPE, "text/csv; charset=utf-8")],
            csv,
        )
            .into_response();
        response.headers_mut().insert(
            header::CONTENT_DISPOSITION,
            header::HeaderValue::from_static("attachment; filename=ingestion-report.csv"),
        );
        Ok(response)
    } else {
        Ok(Json(report).into_response())
    }
}

/// Snapshot creation body.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SnapshotBody {
    /// `catalog`, `storage`, `quality`, `jobs` or `providers`.
    pub kind: String,
}

/// Snapshot created response.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SnapshotCreated {
    /// Public id.
    pub id: String,
}

/// Snapshot list query.
#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct SnapshotQuery {
    /// Page size (1–100).
    pub limit: Option<i64>,
}

/// `POST /api/v1/admin/reports/snapshots`
pub async fn capture_snapshot(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Json(body): Json<SnapshotBody>,
) -> Result<(StatusCode, Json<SnapshotCreated>), ApiError> {
    let api = require_capability(&state, &authenticated, CAPABILITY).await?;
    let kind = SnapshotKind::parse(&body.kind)
        .ok_or_else(|| ApiError::bad_request("invalid_snapshot_kind", "unknown snapshot kind"))?;
    let payload = match kind {
        SnapshotKind::Catalog => serde_json::to_value(
            reports::catalog_summary(api.pool())
                .await
                .map_err(ApiError::from_store)?,
        ),
        SnapshotKind::Storage => serde_json::to_value(
            reports::storage_summary(api.pool())
                .await
                .map_err(ApiError::from_store)?,
        ),
        SnapshotKind::Quality => serde_json::to_value(
            reports::quality_summary(api.pool())
                .await
                .map_err(ApiError::from_store)?,
        ),
        SnapshotKind::Jobs => serde_json::to_value(
            reports::job_summary(api.pool())
                .await
                .map_err(ApiError::from_store)?,
        ),
        SnapshotKind::Providers => serde_json::to_value(
            reports::provider_summary(api.pool())
                .await
                .map_err(ApiError::from_store)?,
        ),
    }
    .map_err(|error| ApiError::internal(format!("serialize snapshot: {error}")))?;
    let id = reports::capture_snapshot(
        api.pool(),
        kind,
        &payload,
        reports::REPORT_DICTIONARY_VERSION,
        melodee_domain::reporting::Timestamp::from_millis(super::system_now_ms()),
    )
    .await
    .map_err(ApiError::from_store)?;
    Ok((StatusCode::CREATED, Json(SnapshotCreated { id })))
}

/// `GET /api/v1/admin/reports/snapshots`
pub async fn list_snapshots(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Query(query): Query<SnapshotQuery>,
) -> Result<Json<Vec<SnapshotMeta>>, ApiError> {
    let api = require_capability(&state, &authenticated, CAPABILITY).await?;
    let snapshots = reports::list_snapshots(api.pool(), query.limit.unwrap_or(50))
        .await
        .map_err(ApiError::from_store)?;
    Ok(Json(snapshots))
}

/// `GET /api/v1/admin/reports/highlights`
pub async fn highlights(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
) -> Result<Json<reports::HighlightsReport>, ApiError> {
    let api = require_capability(&state, &authenticated, CAPABILITY).await?;
    let report = reports::highlights_report(api.pool())
        .await
        .map_err(ApiError::from_store)?;
    Ok(Json(report))
}

/// `GET /api/v1/admin/reports/snapshots/{snapshot_id}`
pub async fn get_snapshot(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    axum::extract::Path(snapshot_id): axum::extract::Path<String>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let api = require_capability(&state, &authenticated, CAPABILITY).await?;
    let id = super::path_id::<melodee_domain::public_id::kind::ReportSnapshot>(
        &snapshot_id,
        "report snapshot",
    )?;
    let snapshot = reports::get_snapshot(api.pool(), id)
        .await
        .map_err(ApiError::from_store)?
        .ok_or_else(|| ApiError::not_found("report snapshot"))?;
    Ok(Json(snapshot))
}
