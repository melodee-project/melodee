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

use super::{ApiError, Authenticated, NativeApi, RequestId, path_id, system_now_ms};
use crate::artwork::{self, ArtworkRole, OwnerKind};
use crate::http::AppState;
use crate::musicbrainz_mirror::{self, MirrorCounts, MusicbrainzMirrorSettings};
use crate::store::editing::{self, ReleaseExternalIds};
use crate::store::{operations, query};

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
    let limit = query.limit.unwrap_or(500).clamp(1, 2000);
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

/// Request body for `POST /api/v1/admin/releases/{release_id}/musicbrainz`.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LinkMusicbrainzReleaseBody {
    /// Expected catalog Release revision for optimistic concurrency.
    pub revision: i64,
    /// Selected `MusicBrainz` Release UUID.
    pub release_mbid: String,
    /// Optional `MusicBrainz` Release Group UUID (resolved from local mirror when omitted).
    pub release_group_mbid: Option<String>,
}

/// Response body for `POST /api/v1/admin/releases/{release_id}/musicbrainz`.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LinkMusicbrainzReleaseResponse {
    /// Updated Release revision.
    pub revision: i64,
    /// Stored `MusicBrainz` Release UUID.
    pub release_mbid: String,
    /// Stored `MusicBrainz` Release Group UUID, when known.
    pub release_group_mbid: Option<String>,
    /// Release metadata fields filled from `MusicBrainz`.
    pub updated_fields: Vec<String>,
    /// Number of placeholder/missing Track titles filled from `MusicBrainz`.
    pub updated_tracks: u32,
    /// Whether a missing cover was fetched and attached from Cover Art Archive.
    pub cover_fetched: bool,
    /// Optional status note when cover fetch was skipped or unavailable.
    pub cover_message: Option<String>,
}

fn is_placeholder_track_title(title: &str) -> bool {
    let trimmed = title.trim();
    if trimmed.is_empty() || trimmed.chars().all(|ch| ch.is_ascii_digit()) {
        return true;
    }
    let lower = trimmed.to_ascii_lowercase();
    for prefix in ["track ", "track_", "track-", "audio track ", "untitled"] {
        if let Some(rest) = lower.strip_prefix(prefix)
            && (rest.trim().is_empty() || rest.trim().chars().all(|ch| ch.is_ascii_digit()))
        {
            return true;
        }
    }
    false
}

/// `POST /api/v1/admin/releases/{release_id}/musicbrainz`
///
/// Links a selected `MusicBrainz` release to a catalog Release, fills missing
/// Release/Track metadata from the local `MusicBrainz` mirror (respecting
/// active field locks), and fetches the front cover from Cover Art Archive when
/// the Release currently has no cover artwork.
#[allow(clippy::too_many_lines)]
pub async fn link_release(
    State(state): State<AppState>,
    Extension(auth): Extension<Authenticated>,
    Path(release_id): Path<String>,
    Json(body): Json<LinkMusicbrainzReleaseBody>,
) -> Result<impl IntoResponse, ApiError> {
    let api = require_any(&state, &auth, &[CAPABILITY_CATALOG]).await?;
    let release_pub = path_id::<melodee_domain::public_id::kind::Release>(&release_id, "release")?;
    if body.revision < 1 {
        return Err(ApiError::bad_request(
            "invalid_revision",
            "revision must be at least 1",
        ));
    }
    let release_mbid = body.release_mbid.trim().to_ascii_lowercase();
    if Uuid::parse_str(&release_mbid).is_err() {
        return Err(ApiError::bad_request(
            "invalid_mbid",
            "releaseMbid must be a valid UUID",
        ));
    }
    if let Some(group) = body.release_group_mbid.as_deref()
        && !group.trim().is_empty()
        && Uuid::parse_str(group.trim()).is_err()
    {
        return Err(ApiError::bad_request(
            "invalid_mbid",
            "releaseGroupMbid must be a valid UUID",
        ));
    }

    let detail = query::release_detail(api.pool(), release_pub.as_uuid())
        .await
        .map_err(ApiError::from_store)?
        .ok_or_else(|| ApiError::not_found("release"))?;

    let mb_match = if let Some(mb_pool) = musicbrainz_mirror::shared_pool().await {
        musicbrainz_mirror::query::release_detail_by_mbid(&mb_pool, &release_mbid)
            .await
            .ok()
            .flatten()
    } else {
        None
    };

    let release_group_mbid = body
        .release_group_mbid
        .as_deref()
        .map(|value| value.trim().to_ascii_lowercase())
        .filter(|value| !value.is_empty())
        .or_else(|| mb_match.as_ref().map(|m| m.release_group_mbid.clone()));

    let mut updated_fields: Vec<String> = Vec::new();
    let fill_year = if detail.release.original_year <= 0 {
        mb_match
            .as_ref()
            .and_then(|m| m.year)
            .filter(|year| *year > 0)
    } else {
        None
    };
    if fill_year.is_some() {
        updated_fields.push("originalYear".to_owned());
    }
    let fill_classification = if matches!(
        detail.release.classification.as_str(),
        "unknown" | "other" | ""
    ) {
        mb_match.as_ref().and_then(|m| m.classification.as_deref())
    } else {
        None
    };
    if fill_classification.is_some() {
        updated_fields.push("classification".to_owned());
    }

    let actor = auth.account_public();
    let edit_result = editing::update_release(
        api.pool(),
        release_pub,
        body.revision,
        None,
        fill_year,
        None,
        fill_classification,
        None,
        ReleaseExternalIds {
            musicbrainz_release_id: Some(&release_mbid),
            musicbrainz_release_group_id: release_group_mbid.as_deref(),
        },
        &actor,
        "linked MusicBrainz release from local mirror",
    )
    .await
    .map_err(ApiError::from_store)?;

    let mut updated_tracks = 0u32;
    if let Some(mb) = &mb_match {
        let mb_title = mb.title.trim();
        if !mb_title.is_empty()
            && !mb_title.eq_ignore_ascii_case(detail.release.title.trim())
            && let Ok(Some(release_key)) =
                crate::store::query::release_key(api.pool(), release_pub.as_uuid()).await
            && let Ok(alias) =
                melodee_domain::release::ReleaseAlias::new(release_key, mb_title, "musicbrainz")
        {
            match crate::store::release_alias::create(api.pool(), &alias).await {
                Ok(_) => {
                    updated_fields.push("alias".to_owned());
                }
                Err(crate::store::StoreError::ReleaseAliasAlreadyExists) => {}
                Err(error) => {
                    tracing::warn!(
                        release_id = %release_pub.to_hyphenated(),
                        alias = %mb_title,
                        error = %error,
                        "could not save MusicBrainz title alias"
                    );
                }
            }
        }
    }
    if let Some(mb) = &mb_match
        && !mb.tracks.is_empty()
    {
        for membership in &detail.memberships {
            if !is_placeholder_track_title(&membership.track_title) {
                continue;
            }
            let disc_no = membership.disc_number;
            let pos = membership.position;
            let Some(mb_track) = mb
                .tracks
                .iter()
                .find(|t| t.disc_number == disc_no && t.position == pos)
            else {
                continue;
            };
            let current_rev: Option<i64> = sqlx::query_scalar(
                "SELECT revision FROM track WHERE public_id = $1 AND retired_at IS NULL",
            )
            .bind(membership.track_id.as_uuid())
            .fetch_optional(api.pool())
            .await
            .ok()
            .flatten();
            if let Some(rev) = current_rev
                && editing::update_track(
                    api.pool(),
                    membership.track_id,
                    rev,
                    &mb_track.title,
                    &actor,
                    "filled missing track title from MusicBrainz mirror",
                )
                .await
                .is_ok()
            {
                updated_tracks = updated_tracks.saturating_add(1);
            }
        }
    }

    let has_cover: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM artwork WHERE owner_kind = 'release' AND owner_public_id = $1 AND retired_at IS NULL)",
    )
    .bind(release_pub.as_uuid())
    .fetch_one(api.pool())
    .await
    .unwrap_or(true);

    let mut cover_fetched = false;
    let mut cover_message: Option<String> = None;
    if !has_cover {
        let mut urls = vec![format!(
            "https://coverartarchive.org/release/{release_mbid}/front"
        )];
        if let Some(group) = release_group_mbid.as_deref() {
            urls.push(format!(
                "https://coverartarchive.org/release-group/{group}/front"
            ));
        }
        let redirect_hosts = vec![
            "coverartarchive.org".to_owned(),
            "archive.org".to_owned(),
            "*.archive.org".to_owned(),
        ];
        let headers: Vec<(String, String)> = Vec::new();
        let policy = crate::provider_artwork::ProviderFetchPolicy {
            allowed_hosts: &[],
            redirect_hosts: &redirect_hosts,
            allow_redirects: true,
            max_bytes: api.max_artwork_bytes(),
            timeout_secs: 20,
            content_type_prefix: "image/",
            user_agent: concat!(
                "Melodee/",
                env!("CARGO_PKG_VERSION"),
                " (https://melodee.org)"
            ),
            headers: &headers,
            max_redirects: 5,
        };
        let mut last_error: Option<String> = None;
        if let Some((volume_id, volume)) = api.volumes().writable() {
            let volume = volume.clone();
            for url in urls {
                match crate::provider_artwork::fetch_for_provider(&url, &policy).await {
                    Ok((bytes, media_type)) => {
                        match tokio::task::spawn_blocking(move || {
                            artwork::prepare_catalog_upload(&bytes, &media_type)
                        })
                        .await
                        {
                            Ok(Ok(prepared)) => {
                                match artwork::import(
                                    api.pool(),
                                    &volume,
                                    volume_id,
                                    OwnerKind::Release,
                                    release_pub.as_uuid(),
                                    &prepared,
                                    "provider",
                                    ArtworkRole::Primary,
                                    Timestamp::from_millis(system_now_ms()),
                                )
                                .await
                                {
                                    Ok(_) => {
                                        cover_fetched = true;
                                        last_error = None;
                                        break;
                                    }
                                    Err(error) => {
                                        last_error = Some(format!("could not save cover: {error}"));
                                    }
                                }
                            }
                            Ok(Err(error)) => {
                                last_error = Some(format!("cover image invalid: {error}"));
                            }
                            Err(_) => {
                                last_error = Some("cover image worker failed".to_owned());
                            }
                        }
                    }
                    Err(error) => {
                        let is_not_found = matches!(
                            error,
                            crate::provider_artwork::ProviderArtworkError::Status(404)
                        );
                        if is_not_found {
                            tracing::info!(
                                release_id = %release_pub.to_hyphenated(),
                                url = %url,
                                "Cover Art Archive returned 404 (no front cover)"
                            );
                            last_error =
                                Some("No cover image available on Cover Art Archive".to_owned());
                        } else {
                            tracing::warn!(
                                release_id = %release_pub.to_hyphenated(),
                                url = %url,
                                error = %error,
                                "Cover Art Archive fetch failed"
                            );
                            last_error = Some(format!("Cover Art Archive fetch failed: {error}"));
                        }
                    }
                }
            }
        } else {
            last_error = Some("No writable storage volume is mounted".to_owned());
        }
        if !cover_fetched {
            cover_message = last_error;
        }
    }

    Ok((
        StatusCode::OK,
        Json(LinkMusicbrainzReleaseResponse {
            revision: edit_result.revision,
            release_mbid,
            release_group_mbid,
            updated_fields,
            updated_tracks,
            cover_fetched,
            cover_message,
        }),
    ))
}
