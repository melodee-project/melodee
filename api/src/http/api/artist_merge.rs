//! Administrative Artist merge endpoints (ADR-0074).

use axum::Json;
use axum::extract::{Extension, Path, Query, State};
use serde::{Deserialize, Serialize};

use super::{ApiError, Authenticated, PageQuery, path_id, require_capability};
use crate::http::AppState;
use crate::store::artist_merge::{
    self, ArtistMergePreview, ArtistMergeReport, ArtistMergeReportMeta, ReleaseMappingInput,
};

const CAPABILITY: &str = "admin_catalog";
const MAX_MAPPINGS: usize = artist_merge::MAX_MERGE_RELEASES;

/// Preview body.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ArtistMergePreviewBody {
    /// Target Artist public id.
    pub target_artist_id: String,
}

/// One explicit Release mapping.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ArtistMergeMappingBody {
    /// Source Release public id.
    pub source_release_id: String,
    /// Target Release public id, or `null` to move under the target Artist.
    pub target_release_id: Option<String>,
}

/// Merge body.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ArtistMergeBody {
    /// Target Artist public id.
    pub target_artist_id: String,
    /// Optional audit reason. A generated audit value is recorded when omitted.
    #[serde(default)]
    pub reason: Option<String>,
    /// One mapping for every live source Release.
    pub mappings: Vec<ArtistMergeMappingBody>,
}

/// Report page.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ArtistMergeReportPage {
    /// Reports, newest first.
    pub items: Vec<ArtistMergeReportMeta>,
    /// Cursor for the next page.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next_cursor: Option<String>,
}

/// `POST /api/v1/admin/artists/{artist_id}/merge/preview`
pub async fn preview(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(artist_id): Path<String>,
    Json(body): Json<ArtistMergePreviewBody>,
) -> Result<Json<ArtistMergePreview>, ApiError> {
    let api = require_capability(&state, &authenticated, CAPABILITY).await?;
    let source = path_id::<kind::Artist>(&artist_id, "artist")?;
    let target = path_id::<kind::Artist>(&body.target_artist_id, "target artist")?;
    let preview = artist_merge::preview(api.pool(), source, target)
        .await
        .map_err(ApiError::from_store)?;
    Ok(Json(preview))
}

/// `POST /api/v1/admin/artists/{artist_id}/merge`
pub async fn merge(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(artist_id): Path<String>,
    Json(body): Json<ArtistMergeBody>,
) -> Result<Json<ArtistMergeReport>, ApiError> {
    let api = require_capability(&state, &authenticated, CAPABILITY).await?;
    let source = path_id::<kind::Artist>(&artist_id, "artist")?;
    let target = path_id::<kind::Artist>(&body.target_artist_id, "target artist")?;
    if body.mappings.len() > MAX_MAPPINGS {
        return Err(ApiError::unprocessable(
            "invalid_mappings",
            format!("at most {MAX_MAPPINGS} Release mappings are accepted"),
        ));
    }
    let mut mappings = Vec::with_capacity(body.mappings.len());
    for mapping in &body.mappings {
        let source_release =
            path_id::<kind::Release>(&mapping.source_release_id, "source release")?;
        let target_release = mapping
            .target_release_id
            .as_deref()
            .map(|value| path_id::<kind::Release>(value, "target release"))
            .transpose()?;
        mappings.push(ReleaseMappingInput {
            source_release_id: source_release,
            target_release_id: target_release,
        });
    }
    let actor = authenticated.account.public_id().to_hyphenated();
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
            generated_reason = "No reason supplied for the administrative Artist merge".to_owned();
            generated_reason.as_str()
        }
    };
    let mut outcome = artist_merge::merge(
        api.pool(),
        &artist_merge::ArtistMergeRequest {
            source,
            target,
            actor: &actor,
            reason,
            mappings: &mappings,
        },
    )
    .await
    .map_err(ApiError::from_store)?;
    super::deletion::clean_storage(&api, &mut outcome.cleanup).await;
    Ok(Json(outcome.report))
}

/// `GET /api/v1/admin/artist-merges`
pub async fn list(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Query(page): Query<PageQuery>,
) -> Result<Json<ArtistMergeReportPage>, ApiError> {
    let api = require_capability(&state, &authenticated, CAPABILITY).await?;
    let page = page.parse()?;
    let items = artist_merge::list_reports(
        api.pool(),
        page.limit,
        page.after.map(|id| {
            // `PageQuery` already parses the cursor as a UUID; the report public id
            // uses the same UUID shape.
            melodee_domain::public_id::PublicId::<melodee_domain::kind::Merge>::from_uuid(id)
        }),
    )
    .await
    .map_err(ApiError::from_store)?;
    let next_cursor = (i64::try_from(items.len()).unwrap_or(i64::MAX) >= page.limit)
        .then(|| items.last().map(|item| item.id.clone()))
        .flatten();
    Ok(Json(ArtistMergeReportPage { items, next_cursor }))
}

/// `GET /api/v1/admin/artist-merges/{merge_id}`
pub async fn report(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(merge_id): Path<String>,
) -> Result<Json<ArtistMergeReport>, ApiError> {
    let api = require_capability(&state, &authenticated, CAPABILITY).await?;
    let id = path_id::<kind::Merge>(&merge_id, "merge")?;
    let report = artist_merge::report(api.pool(), id)
        .await
        .map_err(ApiError::from_store)?
        .ok_or_else(|| ApiError::not_found("merge report"))?;
    Ok(Json(report))
}

use melodee_domain::kind;
