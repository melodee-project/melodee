//! Current-account community rating-sharing consent.

use axum::Json;
use axum::extract::{Extension, State};
use melodee_domain::reporting::Timestamp;
use serde::{Deserialize, Serialize};

use super::{ApiError, Authenticated, system_now_ms};
use crate::http::AppState;
use crate::store::community_sharing;

/// Consent DTO.
#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CommunitySharingDto {
    /// Whether this account contributes rating existence to community fields.
    pub share_ratings_with_community: bool,
    /// Consent revision.
    pub revision: i64,
    /// Last update epoch milliseconds.
    pub updated_at_millis: i64,
}

/// Consent update body.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CommunitySharingBody {
    /// Explicit desired state.
    pub share_ratings_with_community: bool,
    /// Expected current revision (0 for a first write).
    pub revision: i64,
}

fn api(state: &AppState) -> Result<std::sync::Arc<super::NativeApi>, ApiError> {
    state
        .api()
        .cloned()
        .ok_or_else(|| ApiError::unavailable("native API is not configured"))
}

/// `GET /api/v1/listener/community-sharing`
///
/// # Errors
/// Returns persistence failures only.
pub async fn get_sharing(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
) -> Result<Json<CommunitySharingDto>, ApiError> {
    let app = api(&state)?;
    let current = community_sharing::get(app.pool(), authenticated.account.public_id().as_uuid())
        .await
        .map_err(ApiError::from_store)?;
    Ok(Json(CommunitySharingDto {
        share_ratings_with_community: current.opted_in,
        revision: current.revision,
        updated_at_millis: current.updated_at_ms,
    }))
}

/// `PUT /api/v1/listener/community-sharing`
///
/// # Errors
/// Returns revision conflicts or persistence failures.
pub async fn set_sharing(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Json(body): Json<CommunitySharingBody>,
) -> Result<Json<CommunitySharingDto>, ApiError> {
    let app = api(&state)?;
    let now = Timestamp::from_millis(system_now_ms());
    let updated = community_sharing::set(
        app.pool(),
        authenticated.account.public_id().as_uuid(),
        body.share_ratings_with_community,
        body.revision,
        now,
    )
    .await
    .map_err(|error| match error {
        crate::store::StoreError::RevisionConflict { .. } => ApiError::conflict(
            "revision_conflict",
            "the consent changed; refresh and retry with the current revision",
        ),
        other => ApiError::from_store(other),
    })?;
    Ok(Json(CommunitySharingDto {
        share_ratings_with_community: updated.opted_in,
        revision: updated.revision,
        updated_at_millis: updated.updated_at_ms,
    }))
}
