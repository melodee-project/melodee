//! Scoped automation credentials for scripts/CLI (S3-01/S3-03).
//!
//! Only an interactive session may mint or list credentials; automation tokens
//! cannot mint another token. The raw token is returned once.

use axum::Json;
use axum::extract::{Extension, Path, State};
use axum::http::StatusCode;
use melodee_domain::public_id::kind;
use melodee_domain::reporting::Timestamp;
use serde::{Deserialize, Serialize};

use super::{ApiError, Authenticated, path_id, require_recent};
use crate::auth::AccountId;
use crate::auth::automation;
use crate::http::AppState;

/// Issue body.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IssueBody {
    /// Credential name.
    pub name: String,
    /// Purpose.
    pub purpose: String,
    /// Expiry epoch milliseconds.
    pub expires_at_millis: u64,
    /// Requested scopes.
    pub scopes: Vec<String>,
}

/// Issued credential DTO.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct IssuedDto {
    /// Public id.
    pub id: String,
    /// Raw token (returned once).
    pub token: String,
    /// Granted scopes.
    pub scopes: Vec<String>,
    /// Expiry epoch milliseconds.
    pub expires_at_millis: u64,
}

/// Credential list DTO.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct TokenDto {
    /// Public id.
    pub id: String,
    /// Name.
    pub name: String,
    /// Purpose.
    pub purpose: String,
    /// Scopes.
    pub scopes: Vec<String>,
    /// Expiry epoch milliseconds.
    pub expires_at_millis: i64,
    /// Revoked.
    pub revoked: bool,
    /// Last use epoch milliseconds.
    pub last_used_at_millis: Option<i64>,
}

fn require_session(authenticated: &Authenticated) -> Result<(), ApiError> {
    if authenticated.automation_scopes.is_some() {
        return Err(ApiError::forbidden(
            "an interactive session is required to manage automation credentials",
        ));
    }
    Ok(())
}

/// `POST /api/v1/auth/automation-tokens`
pub async fn issue(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Json(body): Json<IssueBody>,
) -> Result<(StatusCode, Json<IssuedDto>), ApiError> {
    require_recent(&authenticated)?;
    let api = state
        .api()
        .ok_or_else(|| ApiError::unavailable("native API is not configured"))?;
    let now = Timestamp::from_millis(super::system_now_ms());
    let issued = automation::issue(
        api.pool(),
        AccountId::from_public(authenticated.account.public_id()),
        &body.name,
        &body.purpose,
        &body.scopes,
        Timestamp::from_millis(body.expires_at_millis),
        &authenticated.account_public(),
        now,
    )
    .await
    .map_err(map_error)?;
    Ok((
        StatusCode::CREATED,
        Json(IssuedDto {
            id: issued.public_id.to_hyphenated(),
            token: issued.token.expose().to_owned(),
            scopes: issued.scopes,
            expires_at_millis: body.expires_at_millis,
        }),
    ))
}

/// `GET /api/v1/auth/automation-tokens`
pub async fn list(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
) -> Result<Json<Vec<TokenDto>>, ApiError> {
    require_session(&authenticated)?;
    let api = state
        .api()
        .ok_or_else(|| ApiError::unavailable("native API is not configured"))?;
    let tokens = automation::list(
        api.pool(),
        AccountId::from_public(authenticated.account.public_id()),
    )
    .await
    .map_err(map_error)?;
    Ok(Json(
        tokens
            .into_iter()
            .map(|token| TokenDto {
                id: token.public_id.to_hyphenated(),
                name: token.name,
                purpose: token.purpose,
                scopes: token.scopes,
                expires_at_millis: token.expires_at_ms,
                revoked: token.revoked,
                last_used_at_millis: token.last_used_at_ms,
            })
            .collect(),
    ))
}

/// `DELETE /api/v1/auth/automation-tokens/{token_id}`
pub async fn revoke(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(token_id): Path<String>,
) -> Result<StatusCode, ApiError> {
    require_session(&authenticated)?;
    let api = state
        .api()
        .ok_or_else(|| ApiError::unavailable("native API is not configured"))?;
    let id = path_id::<kind::Session>(&token_id, "automation token")?;
    let revoked = automation::revoke(
        api.pool(),
        AccountId::from_public(authenticated.account.public_id()),
        id,
    )
    .await
    .map_err(map_error)?;
    if !revoked {
        return Err(ApiError::not_found("automation token"));
    }
    Ok(StatusCode::NO_CONTENT)
}

fn map_error(error: automation::AutomationError) -> ApiError {
    match error {
        automation::AutomationError::Invalid(detail) => {
            ApiError::unprocessable("invalid_automation_token", detail)
        }
        automation::AutomationError::Unauthorized => {
            ApiError::unauthenticated("the credential is not valid")
        }
        automation::AutomationError::Forbidden(detail) => ApiError::forbidden(detail),
        automation::AutomationError::Store(store) => ApiError::from_store(store),
    }
}

/// `DELETE /api/v1/auth/automation-tokens/self`
///
/// Allows a scoped automation credential to revoke itself without an
/// interactive session. Other tokens still require a session.
pub async fn self_revoke(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
) -> Result<StatusCode, ApiError> {
    let api = state
        .api()
        .ok_or_else(|| ApiError::unavailable("native API is not configured"))?;
    let Some(token_id) = authenticated.automation_token else {
        return Err(ApiError::forbidden(
            "only an automation credential may self-revoke",
        ));
    };
    let revoked = automation::revoke(
        api.pool(),
        AccountId::from_public(authenticated.account.public_id()),
        token_id,
    )
    .await
    .map_err(map_error)?;
    if !revoked {
        return Err(ApiError::not_found("automation token"));
    }
    crate::store::operations::record_audit(
        api.pool(),
        &authenticated.account_public(),
        "automation_token.self_revoke",
        &token_id.to_hyphenated(),
        "self",
    )
    .await
    .map_err(ApiError::from_store)?;
    Ok(StatusCode::NO_CONTENT)
}
