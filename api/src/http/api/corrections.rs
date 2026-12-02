//! Versioned correction export/import endpoints (S2-01).

use axum::Json;
use axum::extract::{Extension, Query, State};
use melodee_domain::reporting::Timestamp;
use serde::Deserialize;

use super::{ApiError, Authenticated, require_capability, system_now_ms};
use crate::corrections::{self, CorrectionDocument, ImportReport};
use crate::http::AppState;

const CAPABILITY: &str = "admin_catalog";

/// Import query.
#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ImportQuery {
    /// Validate and count without writing.
    pub dry_run: Option<bool>,
}

/// `GET /api/v1/admin/corrections/export`
pub async fn export(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
) -> Result<Json<CorrectionDocument>, ApiError> {
    let api = require_capability(&state, &authenticated, CAPABILITY).await?;
    let document = corrections::export(api.pool(), Timestamp::from_millis(system_now_ms()))
        .await
        .map_err(ApiError::from_store)?;
    Ok(Json(document))
}

/// `POST /api/v1/admin/corrections/import?dryRun=true|false`
pub async fn import(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Query(query): Query<ImportQuery>,
    Json(document): Json<CorrectionDocument>,
) -> Result<Json<ImportReport>, ApiError> {
    let api = require_capability(&state, &authenticated, CAPABILITY).await?;
    let report = corrections::import(
        api.pool(),
        &document,
        &authenticated.account_public(),
        query.dry_run.unwrap_or(false),
    )
    .await
    .map_err(|error| match error {
        crate::StoreError::InvalidInput(detail) => {
            ApiError::bad_request("invalid_correction_document", detail)
        }
        other => ApiError::from_store(other),
    })?;
    Ok(Json(report))
}
