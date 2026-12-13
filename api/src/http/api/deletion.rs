//! Administrative catalog deletion (ADR-0048).
//!
//! The three operations share one contract shape: an explicit query flag selects
//! the optional cascade, the store performs an ordered transactional delete, and
//! the handler removes storage objects that no surviving row references. A
//! missing volume never turns a committed catalog deletion into an error.

use axum::Json;
use axum::extract::{Extension, Path, Query, State};
use melodee_domain::public_id::kind;
use serde::{Deserialize, Serialize};

use super::{ApiError, Authenticated, NativeApi, path_id, require_capability};
use crate::artwork;
use crate::http::AppState;
use crate::store::deletion::{self, DeletionOutcome, DeletionReport};

const CAPABILITY: &str = "admin_catalog";

/// Artist deletion options.
#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ArtistDeleteQuery {
    /// Delete every Release whose main Artist is this Artist first.
    pub delete_releases: Option<bool>,
}

/// Release deletion options.
#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ReleaseDeleteQuery {
    /// Delete the Release's exclusive Tracks; shared Tracks are detached.
    pub delete_tracks: Option<bool>,
}

/// Deletion result.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DeletionReportDto {
    /// Releases deleted.
    pub releases_deleted: i64,
    /// Tracks deleted.
    pub tracks_deleted: i64,
    /// Shared Tracks detached from a deleted Release.
    pub tracks_detached: i64,
    /// Release membership rows deleted.
    pub memberships_deleted: i64,
    /// Credit rows deleted.
    pub credits_deleted: i64,
    /// Listener-state rows deleted.
    pub listener_rows_deleted: i64,
    /// Media asset rows deleted.
    pub assets_deleted: i64,
    /// Artwork revisions deleted.
    pub artwork_rows_deleted: i64,
    /// Redirect and merge-journal rows deleted.
    pub redirects_deleted: i64,
    /// Track merge rows deleted.
    pub merge_rows_deleted: i64,
    /// Public shares deleted.
    pub shares_deleted: i64,
    /// Storage objects left for bounded cleanup because the volume was absent.
    pub storage_cleanup_pending: i64,
}

impl From<DeletionReport> for DeletionReportDto {
    fn from(report: DeletionReport) -> Self {
        Self {
            releases_deleted: report.releases_deleted,
            tracks_deleted: report.tracks_deleted,
            tracks_detached: report.tracks_detached,
            memberships_deleted: report.memberships_deleted,
            credits_deleted: report.credits_deleted,
            listener_rows_deleted: report.listener_rows_deleted,
            assets_deleted: report.assets_deleted,
            artwork_rows_deleted: report.artwork_rows_deleted,
            redirects_deleted: report.redirects_deleted,
            merge_rows_deleted: report.merge_rows_deleted,
            shares_deleted: report.shares_deleted,
            storage_cleanup_pending: report.storage_cleanup_pending,
        }
    }
}

/// Remove storage objects whose database references are gone.
///
/// Shared content-addressed objects are retained. A volume that is not mounted
/// leaves the object for a later cleanup and is reported, not treated as a
/// failed catalog operation.
pub(crate) async fn clean_storage(api: &NativeApi, outcome: &mut DeletionOutcome) {
    let mut pending = 0_i64;
    for (volume_id, relative_path) in &outcome.asset_paths {
        let referenced: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM asset_location \
             WHERE volume_id = $1 AND relative_path = $2)",
        )
        .bind(volume_id)
        .bind(relative_path)
        .fetch_one(api.pool())
        .await
        .unwrap_or(true);
        if referenced {
            continue;
        }
        match api.volumes().get(*volume_id) {
            Some(volume) => {
                if let Err(error) = volume.remove_object(relative_path) {
                    tracing::warn!(%error, volume_id, path = %relative_path, "asset file cleanup failed");
                    pending = pending.saturating_add(1);
                }
            }
            None => pending = pending.saturating_add(1),
        }
    }
    for (volume_id, relative_path) in &outcome.artwork_paths {
        match artwork::path_referenced_any(api.pool(), *volume_id, relative_path).await {
            Ok(true) => {}
            Ok(false) => match api.volumes().get(*volume_id) {
                Some(volume) => {
                    if let Err(error) = volume.remove_object(relative_path) {
                        tracing::warn!(%error, volume_id, path = %relative_path, "artwork file cleanup failed");
                        pending = pending.saturating_add(1);
                    }
                }
                None => pending = pending.saturating_add(1),
            },
            Err(error) => {
                tracing::warn!(%error, volume_id, path = %relative_path, "artwork reference check failed");
                pending = pending.saturating_add(1);
            }
        }
    }
    for relative_path in &outcome.fingerprint_paths {
        let referenced: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM media_fingerprint \
             WHERE payload_relative_path = $1)",
        )
        .bind(relative_path)
        .fetch_one(api.pool())
        .await
        .unwrap_or(true);
        if referenced {
            continue;
        }
        let mut any_volume = false;
        let mut removed = false;
        for (_id, volume) in api.volumes().handles() {
            any_volume = true;
            if volume.remove_object(relative_path).unwrap_or(false) {
                removed = true;
                break;
            }
        }
        if !any_volume {
            pending = pending.saturating_add(1);
        } else if !removed {
            // An absent object is already clean.
        }
    }
    outcome.report.storage_cleanup_pending = pending;
}

/// `DELETE /api/v1/admin/artists/{artist_id}`
pub async fn delete_artist(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(artist_id): Path<String>,
    Query(query): Query<ArtistDeleteQuery>,
) -> Result<Json<DeletionReportDto>, ApiError> {
    let api = require_capability(&state, &authenticated, CAPABILITY).await?;
    let artist = path_id::<kind::Artist>(&artist_id, "artist")?;
    let actor = authenticated.account.public_id().to_hyphenated();
    let mut outcome = deletion::delete_artist(
        api.pool(),
        artist,
        query.delete_releases.unwrap_or(false),
        &actor,
    )
    .await
    .map_err(ApiError::from_store)?;
    clean_storage(&api, &mut outcome).await;
    Ok(Json(DeletionReportDto::from(outcome.report)))
}

/// `DELETE /api/v1/admin/releases/{release_id}`
pub async fn delete_release(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(release_id): Path<String>,
    Query(query): Query<ReleaseDeleteQuery>,
) -> Result<Json<DeletionReportDto>, ApiError> {
    let api = require_capability(&state, &authenticated, CAPABILITY).await?;
    let release = path_id::<kind::Release>(&release_id, "release")?;
    let actor = authenticated.account.public_id().to_hyphenated();
    let mut outcome = deletion::delete_release(
        api.pool(),
        release,
        query.delete_tracks.unwrap_or(false),
        &actor,
    )
    .await
    .map_err(ApiError::from_store)?;
    clean_storage(&api, &mut outcome).await;
    Ok(Json(DeletionReportDto::from(outcome.report)))
}

/// `DELETE /api/v1/admin/tracks/{track_id}`
pub async fn delete_track(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(track_id): Path<String>,
) -> Result<Json<DeletionReportDto>, ApiError> {
    let api = require_capability(&state, &authenticated, CAPABILITY).await?;
    let track = path_id::<kind::Track>(&track_id, "track")?;
    let actor = authenticated.account.public_id().to_hyphenated();
    let mut outcome = deletion::delete_track(api.pool(), track, &actor)
        .await
        .map_err(ApiError::from_store)?;
    clean_storage(&api, &mut outcome).await;
    Ok(Json(DeletionReportDto::from(outcome.report)))
}
