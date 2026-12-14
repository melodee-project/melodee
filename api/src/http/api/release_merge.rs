//! Standalone administrative Release merge endpoints.

use axum::Json;
use axum::extract::{Extension, Path, Query, State};
use melodee_domain::public_id::{PublicId, kind};
use serde::{Deserialize, Serialize};

use super::{ApiError, Authenticated, PageQuery, path_id, require_capability};
use crate::http::AppState;
use crate::store::artist_merge::{self, ReleaseMergeRequest};
use crate::store::query;

const CAPABILITY: &str = "admin_catalog";
const NO_REASON: &str = "No reason supplied for the administrative Release merge";

/// Preview request.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ReleaseMergePreviewBody {
    /// Target Release public id.
    pub target_release_id: String,
}

/// Merge request.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ReleaseMergeBody {
    /// Target Release public id.
    pub target_release_id: String,
    /// Optional audit reason.
    #[serde(default)]
    pub reason: Option<String>,
    /// Preview fingerprint the operator reviewed.
    pub preview_fingerprint: String,
}

/// Minimal Track reference for preview and merge results.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReleaseMergeTrackDto {
    /// Membership public id.
    pub id: String,
    /// Disc number.
    pub disc_number: i16,
    /// Position.
    pub position: i16,
    /// Whether this membership is an accepted addition.
    pub is_addition: bool,
    /// Display title override.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub display_title: Option<String>,
    /// Canonical Track public id.
    pub track_id: String,
    /// Canonical Track title.
    pub track_title: String,
}

/// One side of a Release merge preview.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReleaseMergeReleaseDto {
    /// Release public id.
    pub id: String,
    /// Release title.
    pub title: String,
    /// Release kind.
    pub kind: String,
    /// Release classification.
    pub classification: String,
    /// Canonical original year.
    pub original_year: i16,
    /// Main Artist public id.
    pub main_artist_id: String,
    /// Main Artist name.
    pub main_artist_name: String,
    /// Optimistic Release revision at preview time.
    pub revision: i64,
    /// Membership count.
    pub track_count: i64,
    /// Ordered memberships.
    pub tracks: Vec<ReleaseMergeTrackDto>,
}

/// Non-mutating Release merge preview.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReleaseMergePreviewDto {
    /// Source Release.
    pub source: ReleaseMergeReleaseDto,
    /// Surviving target Release.
    pub target: ReleaseMergeReleaseDto,
    /// Fingerprint that Confirm must return to prove it reviewed this state.
    pub preview_fingerprint: String,
}

/// Merge result.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReleaseMergeResultDto {
    /// Source Release that was removed.
    pub source_release_id: String,
    /// Source title snapshot.
    pub source_title: String,
    /// Target Release.
    pub target_release_id: String,
    /// Target title snapshot.
    pub target_title: String,
    /// Target optimistic revision after the merge.
    pub target_revision: i64,
    /// Saved merge report public id.
    pub report_id: String,
    /// Memberships moved at a free position.
    pub tracks_moved: i64,
    /// Same-title/same-position Tracks consolidated.
    pub tracks_merged: i64,
    /// Different-title conflicts appended.
    pub tracks_appended: i64,
    /// Duplicate memberships removed.
    pub tracks_deduplicated: i64,
}

async fn load_side(
    pool: &sqlx::PgPool,
    id: &str,
    label: &'static str,
) -> Result<ReleaseMergeReleaseDto, ApiError> {
    let release = path_id::<melodee_domain::kind::Release>(id, label)?;
    let detail = query::release_detail(pool, release.as_uuid())
        .await
        .map_err(ApiError::from_store)?
        .ok_or_else(|| ApiError::not_found("release"))?;
    let main_artist_id = detail.release.main_artist_id.to_hyphenated();
    Ok(ReleaseMergeReleaseDto {
        id: detail.release.public_id.to_hyphenated(),
        title: detail.release.title,
        kind: detail.release.kind,
        classification: detail.release.classification,
        original_year: detail.release.original_year,
        main_artist_id,
        main_artist_name: detail.release.main_artist,
        revision: detail.release.revision,
        track_count: i64::try_from(detail.memberships.len()).unwrap_or(i64::MAX),
        tracks: detail
            .memberships
            .into_iter()
            .map(|membership| ReleaseMergeTrackDto {
                id: membership.public_id.to_hyphenated(),
                disc_number: membership.disc_number,
                position: membership.position,
                is_addition: membership.is_addition,
                display_title: membership.display_title,
                track_id: membership.track_id.to_hyphenated(),
                track_title: membership.track_title,
            })
            .collect(),
    })
}

/// `POST /api/v1/admin/releases/{release_id}/merge/preview`
pub async fn preview(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(release_id): Path<String>,
    Json(body): Json<ReleaseMergePreviewBody>,
) -> Result<Json<ReleaseMergePreviewDto>, ApiError> {
    let api = require_capability(&state, &authenticated, CAPABILITY).await?;
    if release_id == body.target_release_id {
        return Err(ApiError::unprocessable(
            "invalid_merge",
            "a Release cannot be merged into itself",
        ));
    }
    let source_id = path_id::<melodee_domain::kind::Release>(&release_id, "source release")?;
    let target_id =
        path_id::<melodee_domain::kind::Release>(&body.target_release_id, "target release")?;
    let source = load_side(api.pool(), &release_id, "source release").await?;
    let target = load_side(api.pool(), &body.target_release_id, "target release").await?;
    let preview_fingerprint =
        crate::store::release_merge::fingerprint(api.pool(), source_id, target_id)
            .await
            .map_err(ApiError::from_store)?
            .ok_or_else(|| ApiError::not_found("release"))?;
    Ok(Json(ReleaseMergePreviewDto {
        source,
        target,
        preview_fingerprint,
    }))
}

/// `POST /api/v1/admin/releases/{release_id}/merge`
pub async fn merge(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(release_id): Path<String>,
    Json(body): Json<ReleaseMergeBody>,
) -> Result<Json<ReleaseMergeResultDto>, ApiError> {
    let api = require_capability(&state, &authenticated, CAPABILITY).await?;
    let source = path_id::<melodee_domain::kind::Release>(&release_id, "source release")?;
    let target =
        path_id::<melodee_domain::kind::Release>(&body.target_release_id, "target release")?;
    let generated_reason;
    let reason = match body.reason.as_deref().map(str::trim) {
        Some(value) if value.len() >= 3 => value,
        Some(value) if !value.is_empty() => {
            return Err(ApiError::unprocessable(
                "invalid_reason",
                "reason must be at least three characters when supplied",
            ));
        }
        _ => {
            generated_reason = NO_REASON.to_owned();
            generated_reason.as_str()
        }
    };
    let actor = authenticated.account.public_id().to_hyphenated();
    let mut outcome = artist_merge::merge_release_pair(
        api.pool(),
        &ReleaseMergeRequest {
            source,
            target,
            actor: &actor,
            reason,
            preview_fingerprint: &body.preview_fingerprint,
        },
    )
    .await
    .map_err(ApiError::from_store)?;
    super::deletion::clean_storage(&api, &mut outcome.cleanup).await;
    let report = outcome.report;
    Ok(Json(ReleaseMergeResultDto {
        source_release_id: report.source_release_id,
        source_title: report.source_title,
        target_release_id: outcome.target_release_id,
        target_title: outcome.target_release_title,
        target_revision: outcome.target_revision,
        report_id: outcome.report_id,
        tracks_moved: report.tracks_moved,
        tracks_merged: report.tracks_merged,
        tracks_appended: report.tracks_appended,
        tracks_deduplicated: report.tracks_deduplicated,
    }))
}

/// Saved Release merge report page.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReleaseMergeReportPage {
    /// Reports, newest first.
    pub items: Vec<artist_merge::ReleaseMergeReportMeta>,
    /// Cursor for the next page.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next_cursor: Option<String>,
}

/// `GET /api/v1/admin/release-merges`
pub async fn list_reports(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Query(page): Query<PageQuery>,
) -> Result<Json<ReleaseMergeReportPage>, ApiError> {
    let api = require_capability(&state, &authenticated, CAPABILITY).await?;
    let page = page.parse()?;
    let items = artist_merge::list_release_merge_reports(
        api.pool(),
        page.limit,
        page.after.map(PublicId::<kind::Merge>::from_uuid),
    )
    .await
    .map_err(ApiError::from_store)?;
    let next_cursor = (i64::try_from(items.len()).unwrap_or(i64::MAX) >= page.limit)
        .then(|| items.last().map(|item| item.id.clone()))
        .flatten();
    Ok(Json(ReleaseMergeReportPage { items, next_cursor }))
}

/// `GET /api/v1/admin/release-merges/{merge_id}`
pub async fn report(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(merge_id): Path<String>,
) -> Result<Json<artist_merge::StandaloneReleaseMergeReport>, ApiError> {
    let api = require_capability(&state, &authenticated, CAPABILITY).await?;
    let id = path_id::<kind::Merge>(&merge_id, "merge")?;
    let report = artist_merge::release_merge_report(api.pool(), id)
        .await
        .map_err(ApiError::from_store)?
        .ok_or_else(|| ApiError::not_found("release merge report"))?;
    Ok(Json(report))
}
