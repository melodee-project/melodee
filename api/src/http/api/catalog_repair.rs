//! Explicit featured-artist metadata repair for one Release.

use axum::Json;
use axum::extract::{Extension, Path, State};
use melodee_domain::kind;

use super::{ApiError, Authenticated, path_id, require_capability};
use crate::http::AppState;
use crate::store::catalog_repair::{self, FeatureRepairReport};

/// `POST /api/v1/admin/releases/{release_id}/feature-repair`
pub async fn repair_release_features(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(release_id): Path<String>,
) -> Result<Json<FeatureRepairReport>, ApiError> {
    let api = require_capability(&state, &authenticated, "admin_catalog").await?;
    let release = path_id::<kind::Release>(&release_id, "release")?;
    let actor = authenticated.account.public_id().to_hyphenated();
    let report = catalog_repair::repair_release_features(api.pool(), release, &actor)
        .await
        .map_err(ApiError::from_store)?;
    Ok(Json(report))
}
