//! Provider circuit administration (S2-03).

use axum::Json;
use axum::extract::{Extension, Path, State};
use axum::http::StatusCode;

use super::{ApiError, Authenticated, require_capability};
use crate::http::AppState;

const CAPABILITY: &str = "admin_providers";

/// `GET /api/v1/admin/providers/circuits`
pub async fn list(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
) -> Result<Json<Vec<crate::store::provider_circuit::CircuitInfo>>, ApiError> {
    let api = require_capability(&state, &authenticated, CAPABILITY).await?;
    crate::store::provider_circuit::list(api.pool())
        .await
        .map(Json)
        .map_err(ApiError::from_store)
}

/// `DELETE /api/v1/admin/providers/circuits/{host}`
pub async fn reset(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(host): Path<String>,
) -> Result<StatusCode, ApiError> {
    let api = require_capability(&state, &authenticated, CAPABILITY).await?;
    if host.is_empty() || host.len() > 255 {
        return Err(ApiError::bad_request("invalid_host", "host is invalid"));
    }
    let reset = crate::store::provider_circuit::reset(api.pool(), &host)
        .await
        .map_err(ApiError::from_store)?;
    if !reset {
        return Err(ApiError::not_found("provider circuit"));
    }
    crate::store::operations::record_audit(
        api.pool(),
        &authenticated.account_public(),
        "provider.circuit.reset",
        &host,
        "admin reset",
    )
    .await
    .map_err(ApiError::from_store)?;
    Ok(StatusCode::NO_CONTENT)
}
