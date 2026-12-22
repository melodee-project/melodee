//! Administrative local `MusicBrainz` mirror endpoints (`ADR-0104`).
//!
//! Exposes mirror status, on-demand sync triggering, and read-only artist and
//! release lookups against the separate `melodee_musicbrainz` PostgreSQL
//! database. Never exposes the mirror database URL or credentials.

use std::sync::Arc;

use axum::Json;
use axum::extract::{Extension, Path, Query, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use melodee_domain::jobs::{JobId, JobKind, ResourceClass};
use melodee_domain::reporting::Timestamp;
use serde::{Deserialize, Serialize};
use sqlx::types::Uuid;

use super::{ApiError, Authenticated, NativeApi, RequestId, system_now_ms};
use crate::http::AppState;
use crate::musicbrainz_mirror::{self, MirrorCounts, MusicbrainzMirrorSettings};
use crate::store::operations;

const CAPABILITY_JOBS: &str = "admin_jobs";
const CAPABILITY_CATALOG: &str = "admin_catalog";

/// Row counts inside the active `mb_live` schema.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct MusicbrainzMirrorCountsDto {
    /// Artists in `mb_live.artist`.
    pub artists: i64,
    /// Releases in `mb_live.release`.
    pub releases: i64,
    /// Release groups in `mb_live.release_group`.
    pub release_groups: i64,
    /// Tracks in `mb_live.track`.
    pub tracks: i64,
    /// Release covers in `mb_live.release_cover`.
    pub release_covers: i64,
    /// Release-group covers in `mb_live.release_group_cover`.
    pub release_group_covers: i64,
    /// Artist Wikidata links in `mb_live.artist_wikidata`.
    pub artist_wikidata: i64,
}

impl From<MirrorCounts> for MusicbrainzMirrorCountsDto {
    fn from(counts: MirrorCounts) -> Self {
        Self {
            artists: counts.artists,
            releases: counts.releases,
            release_groups: counts.release_groups,
            tracks: counts.tracks,
            release_covers: counts.release_covers,
            release_group_covers: counts.release_group_covers,
            artist_wikidata: counts.artist_wikidata,
        }
    }
}

/// Active or queued `musicbrainz_sync` job snapshot.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ActiveSyncJobDto {
    /// Public job identifier.
    pub job_id: String,
    /// Job state (`queued` or `running`).
    pub state: String,
    /// Current progress phase, if reported.
    pub phase: Option<String>,
    /// Current progress percentage (0-100), if reported.
    pub percent: Option<i16>,
    /// Items processed so far, if reported.
    pub items_done: Option<i64>,
    /// Job creation timestamp (ISO-8601 UTC).
    pub created_at: String,
}

/// Local `MusicBrainz` mirror status payload.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct MusicbrainzMirrorStatusDto {
    /// Whether `MELODEE_MUSICBRAINZ_DATABASE_URL` is configured.
    pub configured: bool,
    /// Whether `mb_live` has been populated by at least one import.
    pub ready: bool,
    /// Active imported snapshot identifier (for example `20261219-001001`).
    pub snapshot_id: Option<String>,
    /// ISO-8601 UTC timestamp of the last completed import.
    pub imported_at: Option<String>,
    /// Whether downloaded `.tar.bz2` archives are kept after a successful import.
    pub keep_archives: bool,
    /// Row counts when `ready` is true.
    pub counts: Option<MusicbrainzMirrorCountsDto>,
    /// Bounded diagnostic message when unconfigured, unreachable, or not yet imported.
    pub message: Option<String>,
    /// Currently queued or running `musicbrainz_sync` job, if any.
    pub active_job: Option<ActiveSyncJobDto>,
}

/// Optional request body for `POST /api/v1/admin/musicbrainz/sync`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TriggerSyncBody {
    /// Optional explicit snapshot identifier (defaults to `LATEST`).
    pub snapshot: Option<String>,
    /// Re-import even if the active snapshot matches `LATEST`.
    #[serde(default)]
    pub force: bool,
}

/// Response body for `POST /api/v1/admin/musicbrainz/sync`.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct TriggerSyncResponse {
    /// Enqueued or already-active job identifier.
    pub job_id: String,
    /// Job state (`queued` or `running`).
    pub state: String,
    /// Whether an existing queued/running sync job was returned instead of enqueueing a duplicate.
    pub already_active: bool,
}

/// Query parameters for `GET /api/v1/admin/musicbrainz/artists`.
#[derive(Debug, Clone, Deserialize)]
pub struct SearchArtistsQuery {
    /// Artist search query string.
    #[serde(default)]
    pub q: String,
    /// Maximum number of matches (1-50, default 20).
    pub limit: Option<i64>,
}

/// Query parameters for `GET /api/v1/admin/musicbrainz/artists/{artist_mbid}/releases`.
#[derive(Debug, Clone, Deserialize)]
pub struct ListArtistReleasesQuery {
    /// Maximum number of releases (1-200, default 100).
    pub limit: Option<i64>,
}

/// One artist match from the local `MusicBrainz` mirror.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct MusicbrainzArtistDto {
    /// `MusicBrainz` artist MBID.
    pub mbid: String,
    /// Artist display name.
    pub name: String,
    /// Artist sort name.
    pub sort_name: String,
    /// Disambiguation comment, if present.
    pub disambiguation: String,
    /// Number of release groups credited to this artist in the mirror.
    pub release_group_count: i64,
    /// Linked Wikidata QID (e.g. `Q1299`), if present.
    pub wikidata_id: Option<String>,
}

/// Artist search response envelope.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct MusicbrainzArtistListDto {
    /// Matching artists ordered by relevance.
    pub items: Vec<MusicbrainzArtistDto>,
}

/// One release row from the local `MusicBrainz` mirror.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct MusicbrainzReleaseDto {
    /// `MusicBrainz` release MBID.
    pub release_mbid: String,
    /// `MusicBrainz` release-group MBID.
    pub release_group_mbid: String,
    /// Release title.
    pub title: String,
    /// Earliest release date (`YYYY`, `YYYY-MM`, or `YYYY-MM-DD`).
    pub date: Option<String>,
    /// Release year parsed from release date, if present.
    pub year: Option<u16>,
    /// `MusicBrainz` primary release-group type (e.g. `Album`, `Single`, `EP`).
    pub primary_type: Option<String>,
    /// Number of tracks on this release.
    pub track_count: i64,
    /// Whether Cover Art Archive lists a front cover for this release or its release group.
    pub has_cover: bool,
    /// Direct Cover Art Archive front-cover URL, when `has_cover` is true.
    pub cover_url: Option<String>,
}

/// Artist release list response envelope.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct MusicbrainzReleaseListDto {
    /// Releases for the requested artist MBID.
    pub items: Vec<MusicbrainzReleaseDto>,
}

async fn require_any<'a>(
    state: &'a AppState,
    authenticated: &Authenticated,
    capabilities: &[&str],
) -> Result<&'a Arc<NativeApi>, ApiError> {
    let api = state
        .api()
        .ok_or_else(|| ApiError::unavailable("native API is not configured"))?;
    for capability in capabilities {
        match operations::has_capability(api.pool(), authenticated.account_key, capability).await {
            Ok(true) => return Ok(api),
            Ok(false) => {}
            Err(error) => return Err(ApiError::from_store(error)),
        }
    }
    Err(ApiError::forbidden(format!(
        "one of [{}] capabilities is required",
        capabilities.join(", ")
    )))
}

type ActiveSyncRow = (
    Uuid,
    String,
    Option<String>,
    Option<i16>,
    Option<i64>,
    String,
);

async fn active_sync_job(pool: &sqlx::PgPool) -> Result<Option<ActiveSyncJobDto>, ApiError> {
    let row: Option<ActiveSyncRow> = sqlx::query_as(
        "SELECT j.public_id, j.state, p.stage, p.percent, p.bytes_processed, \
                    to_char(j.created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"') \
             FROM job j \
             LEFT JOIN job_progress p ON p.job_id = j.id \
             WHERE j.kind = 'musicbrainz_sync' AND j.state IN ('queued', 'running') \
             ORDER BY j.created_at DESC \
             LIMIT 1",
    )
    .fetch_optional(pool)
    .await
    .map_err(|error| ApiError::from_store(crate::store::StoreError::Database(error)))?;
    Ok(row.map(
        |(public_id, state, phase, percent, items_done, created_at)| ActiveSyncJobDto {
            job_id: public_id.hyphenated().to_string(),
            state,
            phase,
            percent,
            items_done,
            created_at,
        },
    ))
}

/// `GET /api/v1/admin/musicbrainz/status`
pub async fn status(
    State(state): State<AppState>,
    Extension(auth): Extension<Authenticated>,
) -> Result<impl IntoResponse, ApiError> {
    let api = require_any(&state, &auth, &[CAPABILITY_JOBS, CAPABILITY_CATALOG]).await?;
    let settings = MusicbrainzMirrorSettings::from_env();
    let mirror = musicbrainz_mirror::inspect_status(&settings).await;
    let active_job = active_sync_job(api.pool()).await?;
    Ok(Json(MusicbrainzMirrorStatusDto {
        configured: mirror.configured,
        ready: mirror.ready,
        snapshot_id: mirror.snapshot,
        imported_at: mirror.imported_at,
        keep_archives: mirror.keep_archives,
        counts: mirror.ready.then(|| mirror.counts.into()),
        message: mirror.message,
        active_job,
    }))
}

/// `POST /api/v1/admin/musicbrainz/sync`
pub async fn trigger_sync(
    State(state): State<AppState>,
    Extension(auth): Extension<Authenticated>,
    Extension(request_id): Extension<RequestId>,
    body: Option<Json<TriggerSyncBody>>,
) -> Result<impl IntoResponse, ApiError> {
    let api = require_any(&state, &auth, &[CAPABILITY_JOBS]).await?;
    let settings = MusicbrainzMirrorSettings::from_env();
    if !settings.is_configured() {
        return Err(ApiError::conflict(
            "musicbrainz_mirror_unconfigured",
            "MELODEE_MUSICBRAINZ_DATABASE_URL is not configured on this server",
        ));
    }
    let request = body.map_or_default(|Json(value)| value);
    if let Some(snapshot) = request.snapshot.as_deref() {
        let trimmed = snapshot.trim();
        if trimmed.is_empty()
            || trimmed.len() > 64
            || !trimmed
                .chars()
                .all(|ch| ch.is_ascii_alphanumeric() || ch == '-' || ch == '_')
        {
            return Err(ApiError::bad_request(
                "invalid_snapshot",
                "snapshot must be 1..64 ASCII letters, digits, '-' or '_'",
            ));
        }
    }
    if let Some(existing) = active_sync_job(api.pool()).await? {
        return Ok((
            StatusCode::ACCEPTED,
            Json(TriggerSyncResponse {
                job_id: existing.job_id,
                state: existing.state,
                already_active: true,
            }),
        ));
    }
    let job_id = JobId::generate();
    let actor = auth.account_public();
    let payload = serde_json::json!({
        "snapshot": request.snapshot.map(|value| value.trim().to_owned()),
        "force": request.force,
        "requestedBy": actor,
        "requestId": request_id.0,
    })
    .to_string();
    let now = Timestamp::from_millis(system_now_ms());
    crate::store::jobs::enqueue_with_argument(
        api.pool(),
        job_id,
        JobKind::MusicbrainzSync,
        0,
        &[ResourceClass::Network, ResourceClass::Io],
        now,
        &payload,
    )
    .await
    .map_err(ApiError::from_store)?;
    let _ = operations::record_audit(
        api.pool(),
        &actor,
        "musicbrainz.sync.requested",
        &job_id.public_id().to_hyphenated(),
        &format!("force={}", request.force),
    )
    .await;
    Ok((
        StatusCode::ACCEPTED,
        Json(TriggerSyncResponse {
            job_id: job_id.public_id().to_hyphenated(),
            state: "queued".to_owned(),
            already_active: false,
        }),
    ))
}

/// `GET /api/v1/admin/musicbrainz/artists`
pub async fn search_artists(
    State(state): State<AppState>,
    Extension(auth): Extension<Authenticated>,
    Query(query): Query<SearchArtistsQuery>,
) -> Result<impl IntoResponse, ApiError> {
    let _api = require_any(&state, &auth, &[CAPABILITY_CATALOG]).await?;
    let Some(pool) = musicbrainz_mirror::shared_pool().await else {
        return Err(ApiError::unavailable(
            "local MusicBrainz database is not configured or not reachable",
        ));
    };
    let trimmed = query.q.trim();
    if trimmed.is_empty() {
        return Ok(Json(MusicbrainzArtistListDto { items: Vec::new() }));
    }
    if trimmed.chars().count() > 200 {
        return Err(ApiError::bad_request(
            "query_too_long",
            "search query must be at most 200 characters",
        ));
    }
    let limit = query.limit.unwrap_or(20).clamp(1, 50);
    let matches = musicbrainz_mirror::query::search_artists(&pool, trimmed, limit)
        .await
        .map_err(|_| {
            ApiError::unavailable("local MusicBrainz database is not ready yet; run a sync first")
        })?;
    Ok(Json(MusicbrainzArtistListDto {
        items: matches
            .into_iter()
            .map(|row| MusicbrainzArtistDto {
                mbid: row.mbid,
                name: row.name,
                sort_name: row.sort_name,
                disambiguation: row.disambiguation,
                release_group_count: row.release_group_count,
                wikidata_id: row.wikidata_id,
            })
            .collect(),
    }))
}

/// `GET /api/v1/admin/musicbrainz/artists/{artist_mbid}/releases`
pub async fn list_artist_releases(
    State(state): State<AppState>,
    Extension(auth): Extension<Authenticated>,
    Path(artist_mbid): Path<String>,
    Query(query): Query<ListArtistReleasesQuery>,
) -> Result<impl IntoResponse, ApiError> {
    let _api = require_any(&state, &auth, &[CAPABILITY_CATALOG]).await?;
    if Uuid::parse_str(artist_mbid.trim()).is_err() {
        return Err(ApiError::bad_request(
            "invalid_mbid",
            "artist_mbid must be a valid UUID",
        ));
    }
    let Some(pool) = musicbrainz_mirror::shared_pool().await else {
        return Err(ApiError::unavailable(
            "local MusicBrainz database is not configured or not reachable",
        ));
    };
    let limit = query.limit.unwrap_or(100).clamp(1, 200);
    let rows = musicbrainz_mirror::query::artist_releases(&pool, artist_mbid.trim(), limit)
        .await
        .map_err(|_| {
            ApiError::unavailable("local MusicBrainz database is not ready yet; run a sync first")
        })?;
    Ok(Json(MusicbrainzReleaseListDto {
        items: rows
            .into_iter()
            .map(|row| MusicbrainzReleaseDto {
                release_mbid: row.mbid,
                release_group_mbid: row.release_group_mbid,
                title: row.title,
                date: row.date,
                year: row.year.and_then(|year| u16::try_from(year).ok()),
                primary_type: row.primary_type,
                track_count: row.track_count,
                has_cover: row.has_cover,
                cover_url: row.cover_url,
            })
            .collect(),
    }))
}
