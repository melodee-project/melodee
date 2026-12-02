//! Account session/device management (S3-01).

use axum::Json;
use axum::extract::{Extension, Path, State};
use axum::http::StatusCode;
use melodee_domain::public_id::kind;
use melodee_domain::reporting::Timestamp;
use serde::Serialize;

use super::{ApiError, Authenticated, path_id, system_now_ms};
use crate::http::AppState;

/// Session DTO.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SessionDto {
    /// Public id.
    pub id: String,
    /// Method.
    pub method: String,
    /// Issued epoch milliseconds.
    pub issued_at_millis: i64,
    /// Rotation deadline epoch milliseconds.
    pub rotate_at_millis: i64,
    /// Absolute expiry epoch milliseconds.
    pub absolute_expiry_millis: i64,
    /// `active` while the access token is current, `awaiting_refresh` once only
    /// the refresh credential remains valid. Both are live, revocable families.
    pub state: String,
    /// Whether this is the caller's session.
    pub current: bool,
}

/// Revocation count.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RevokedDto {
    /// Families revoked.
    pub revoked: u64,
}

fn require_session(authenticated: &Authenticated) -> Result<(), ApiError> {
    if authenticated.session_id.is_none() {
        return Err(ApiError::forbidden(
            "an interactive session is required to manage devices",
        ));
    }
    Ok(())
}

/// `GET /api/v1/auth/sessions`
pub async fn list(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
) -> Result<Json<Vec<SessionDto>>, ApiError> {
    require_session(&authenticated)?;
    let api = state
        .api()
        .ok_or_else(|| ApiError::unavailable("native API is not configured"))?;
    let sessions = crate::auth::management::list_sessions(
        api.pool(),
        authenticated.account,
        authenticated.session_id,
        Timestamp::from_millis(system_now_ms()),
    )
    .await
    .map_err(ApiError::from_store)?;
    Ok(Json(
        sessions
            .into_iter()
            .map(|session| SessionDto {
                id: session.public_id.to_hyphenated(),
                method: session.method,
                issued_at_millis: session.issued_at_ms,
                rotate_at_millis: session.rotate_at_ms,
                absolute_expiry_millis: session.absolute_expiry_ms,
                state: if session.access_valid {
                    "active".to_owned()
                } else {
                    "awaiting_refresh".to_owned()
                },
                current: session.current,
            })
            .collect(),
    ))
}

/// `DELETE /api/v1/auth/sessions/{session_id}`
pub async fn revoke(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(session_id): Path<String>,
) -> Result<StatusCode, ApiError> {
    require_session(&authenticated)?;
    let api = state
        .api()
        .ok_or_else(|| ApiError::unavailable("native API is not configured"))?;
    let id = path_id::<kind::Session>(&session_id, "session")?;
    let revoked = crate::auth::management::revoke_session(
        api.pool(),
        authenticated.account,
        id,
        Timestamp::from_millis(system_now_ms()),
    )
    .await
    .map_err(ApiError::from_store)?;
    if !revoked {
        return Err(ApiError::not_found("session"));
    }
    Ok(StatusCode::NO_CONTENT)
}

/// `DELETE /api/v1/auth/sessions` — revoke every other device.
pub async fn revoke_others(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
) -> Result<Json<RevokedDto>, ApiError> {
    require_session(&authenticated)?;
    let api = state
        .api()
        .ok_or_else(|| ApiError::unavailable("native API is not configured"))?;
    let family = authenticated
        .family_id
        .ok_or_else(|| ApiError::forbidden("an interactive session is required"))?;
    let revoked = crate::auth::management::revoke_others(
        api.pool(),
        authenticated.account,
        family,
        Timestamp::from_millis(system_now_ms()),
    )
    .await
    .map_err(ApiError::from_store)?;
    Ok(Json(RevokedDto { revoked }))
}
