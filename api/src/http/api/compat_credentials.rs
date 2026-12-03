//! Per-device compatibility credentials for `OpenSubsonic` and Jellyfin adapters.

use axum::Json;
use axum::extract::{Extension, Path, Query, State};
use axum::http::StatusCode;
use melodee_domain::public_id::kind;
use melodee_domain::reporting::Timestamp;
use serde::{Deserialize, Serialize};

use super::{ApiError, Authenticated, path_id, require_recent, system_now_ms};
use crate::http::AppState;
use crate::store::compat;

/// Creation body.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CreateBody {
    /// `subsonic` or `jellyfin`.
    pub protocol: String,
    /// Human-readable device label.
    pub label: String,
}

/// Created credential (secret returned once).
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CreatedDto {
    /// Public id.
    pub id: String,
    /// Protocol.
    pub protocol: String,
    /// Label.
    pub label: String,
    /// Username to present to the client.
    pub username: String,
    /// One-time secret.
    pub secret: String,
    /// Created epoch milliseconds.
    pub created_at_millis: i64,
}

/// Inventory row.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CredentialDto {
    /// Public id.
    pub id: String,
    /// Protocol.
    pub protocol: String,
    /// Label.
    pub label: String,
    /// Created epoch milliseconds.
    pub created_at_millis: i64,
    /// Last used epoch milliseconds.
    pub last_used_millis: Option<i64>,
    /// Revoked.
    pub revoked: bool,
}

/// Inventory page.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CredentialList {
    /// Credentials.
    pub items: Vec<CredentialDto>,
}

/// List query.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ListQuery {
    /// Optional protocol filter.
    pub protocol: Option<String>,
}

fn api(state: &AppState) -> Result<std::sync::Arc<super::NativeApi>, ApiError> {
    state
        .api()
        .cloned()
        .ok_or_else(|| ApiError::unavailable("native API is not configured"))
}

fn require_interactive(authenticated: &Authenticated) -> Result<(), ApiError> {
    if authenticated.automation_scopes.is_some() {
        return Err(ApiError::forbidden(
            "an interactive session is required to manage compatibility credentials",
        ));
    }
    Ok(())
}

fn now() -> Timestamp {
    Timestamp::from_millis(system_now_ms())
}

fn map(error: crate::store::StoreError) -> ApiError {
    match error {
        crate::store::StoreError::InvalidInput(message) => {
            ApiError::bad_request("invalid_credential", message)
        }
        crate::store::StoreError::NotFound => ApiError::not_found("credential"),
        other => ApiError::from_store(other),
    }
}

/// `POST /api/v1/auth/compatibility-credentials`
pub async fn create(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Json(body): Json<CreateBody>,
) -> Result<(StatusCode, Json<CreatedDto>), ApiError> {
    require_interactive(&authenticated)?;
    require_recent(&authenticated)?;
    let api = api(&state)?;
    let created = compat::create(
        api.pool(),
        authenticated.account.public_id().as_uuid(),
        &body.protocol,
        &body.label,
        now(),
    )
    .await
    .map_err(map)?;
    Ok((
        StatusCode::CREATED,
        Json(CreatedDto {
            id: created.public_id.to_hyphenated(),
            protocol: created.protocol,
            label: created.label,
            username: created.username,
            secret: created.secret,
            created_at_millis: created.created_at_ms,
        }),
    ))
}

/// `GET /api/v1/auth/compatibility-credentials`
pub async fn list(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Query(query): Query<ListQuery>,
) -> Result<Json<CredentialList>, ApiError> {
    require_interactive(&authenticated)?;
    let api = api(&state)?;
    if let Some(protocol) = query.protocol.as_deref()
        && !matches!(protocol, "subsonic" | "jellyfin")
    {
        return Err(ApiError::bad_request(
            "invalid_protocol",
            "protocol must be subsonic or jellyfin",
        ));
    }
    let items = compat::list(
        api.pool(),
        authenticated.account.public_id().as_uuid(),
        query.protocol.as_deref(),
    )
    .await
    .map_err(map)?;
    Ok(Json(CredentialList {
        items: items
            .into_iter()
            .map(|item| CredentialDto {
                id: item.public_id.to_hyphenated(),
                protocol: item.protocol,
                label: item.label,
                created_at_millis: item.created_at_ms,
                last_used_millis: item.last_used_ms,
                revoked: item.revoked,
            })
            .collect(),
    }))
}

/// `DELETE /api/v1/auth/compatibility-credentials/{credential_id}`
///
/// Revocation deliberately does not require step-up: a user must be able to
/// withdraw a leaked long-lived credential with any valid session.
pub async fn revoke(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(credential_id): Path<String>,
) -> Result<StatusCode, ApiError> {
    require_interactive(&authenticated)?;
    let api = api(&state)?;
    let credential = path_id::<kind::Operation>(&credential_id, "credential")?;
    compat::revoke(
        api.pool(),
        authenticated.account.public_id().as_uuid(),
        credential,
        now(),
    )
    .await
    .map_err(|error| match error {
        crate::store::StoreError::NotFound => ApiError::not_found("credential"),
        other => ApiError::from_store(other),
    })?;
    Ok(StatusCode::NO_CONTENT)
}
