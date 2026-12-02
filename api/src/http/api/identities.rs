//! Linked external identity management (S3-01).

use axum::Json;
use axum::extract::{Extension, Path, State};
use axum::http::StatusCode;
use melodee_domain::public_id::kind;
use melodee_domain::reporting::Timestamp;
use serde::Serialize;

use super::{ApiError, Authenticated, path_id, require_recent, system_now_ms};
use crate::auth::linking::{self, LinkError};
use crate::http::AppState;

/// Linked identity DTO.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct IdentityDto {
    /// Public id.
    pub id: String,
    /// Provider.
    pub provider: String,
    /// Issuer.
    pub issuer: String,
    /// Subject.
    pub subject: String,
    /// Linked epoch milliseconds.
    pub linked_at_millis: i64,
}

fn require_session(authenticated: &Authenticated) -> Result<(), ApiError> {
    if authenticated.session_id.is_none() {
        return Err(ApiError::forbidden(
            "an interactive session is required to manage linked identities",
        ));
    }
    Ok(())
}

/// `GET /api/v1/auth/identities`
pub async fn list(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
) -> Result<Json<Vec<IdentityDto>>, ApiError> {
    require_session(&authenticated)?;
    let api = state
        .api()
        .ok_or_else(|| ApiError::unavailable("native API is not configured"))?;
    let identities = linking::list(api.pool(), authenticated.account)
        .await
        .map_err(map_error)?;
    Ok(Json(
        identities
            .into_iter()
            .map(|identity| IdentityDto {
                id: identity.public_id.to_hyphenated(),
                provider: identity.provider,
                issuer: identity.issuer,
                subject: identity.subject,
                linked_at_millis: identity.linked_at_ms,
            })
            .collect(),
    ))
}

/// `DELETE /api/v1/auth/identities/{identity_id}`
pub async fn unlink(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(identity_id): Path<String>,
) -> Result<StatusCode, ApiError> {
    require_session(&authenticated)?;
    require_recent(&authenticated)?;
    let api = state
        .api()
        .ok_or_else(|| ApiError::unavailable("native API is not configured"))?;
    let id = path_id::<kind::Account>(&identity_id, "identity")?;
    linking::unlink(
        api.pool(),
        authenticated.account,
        id,
        Timestamp::from_millis(system_now_ms()),
    )
    .await
    .map_err(map_error)?;
    Ok(StatusCode::NO_CONTENT)
}

fn map_error(error: LinkError) -> ApiError {
    match error {
        LinkError::Store(store) => ApiError::from_store(store),
        LinkError::Conflict => ApiError::conflict(
            "identity_conflict",
            "identity is already linked to another account",
        ),
        LinkError::LastUsablePath => ApiError::conflict(
            "last_usable_path",
            "unlinking would remove the last usable sign-in path",
        ),
        LinkError::NotFound => ApiError::not_found("identity"),
    }
}
