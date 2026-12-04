//! Device authorization grant endpoints (S3-03).

use axum::Json;
use axum::extract::{Extension, State};
use serde::{Deserialize, Serialize};

use super::{
    ApiError, Authenticated, ClientSource, require_admission, require_recent, system_now_ms,
};
use crate::auth::device::{self, Poll};
use crate::http::AppState;

/// Start request.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StartRequest {
    /// Registered public client id.
    pub client_id: String,
    /// Requested scopes.
    pub scopes: Vec<String>,
}

/// Start response.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct StartResponse {
    /// Polling code.
    pub device_code: String,
    /// Human-entered code.
    pub user_code: String,
    /// Relative approval URI.
    pub verification_uri: String,
    /// Lifetime seconds.
    pub expires_in: u64,
    /// Poll interval seconds.
    pub interval: u32,
}

/// Approval request.
///
/// The approver submits exactly what the consent screen displayed: the client
/// and scope set are re-checked against the stored grant so changing either
/// after review invalidates the approval.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ApproveRequest {
    /// Human-entered code.
    pub user_code: String,
    /// Registered public client id shown to the approver. Optional for
    /// compatibility; when omitted the stored grant is used and never widened.
    pub client_id: Option<String>,
    /// Scopes shown to the approver. Optional for compatibility; when supplied
    /// they must exactly match the stored grant.
    pub scopes: Option<Vec<String>>,
}

/// Denial request. Denial needs only the code; it grants nothing.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DenyRequest {
    /// Human-entered code.
    pub user_code: String,
}

/// Approval response.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ApproveResponse {
    /// Approved scopes.
    pub scopes: Vec<String>,
}

/// Token request.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TokenRequest {
    /// Registered public client id.
    pub client_id: String,
    /// Polling code.
    pub device_code: String,
}

/// Token response.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct TokenResponse {
    /// Raw automation token.
    pub access_token: String,
    /// Bearer.
    pub token_type: String,
    /// Lifetime seconds.
    pub expires_in: u64,
    /// Granted scopes.
    pub scopes: Vec<String>,
}

fn check_client(api: &crate::http::api::NativeApi, client_id: &str) -> Result<(), ApiError> {
    if !api.is_device_client_registered(client_id) {
        return Err(ApiError::bad_request(
            "invalid_client",
            "client id is not registered for device authorization",
        ));
    }
    Ok(())
}

/// Approval lookup query.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ApprovalQuery {
    /// Human-entered code.
    pub user_code: String,
}

/// Approval details shown before consent.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ApprovalDto {
    /// Authenticated account id.
    pub account_id: String,
    /// Registered client id.
    pub client_id: String,
    /// Requested scopes.
    pub scopes: Vec<String>,
    /// Expiry epoch milliseconds.
    pub expires_at_ms: i64,
}

/// `GET /api/v1/auth/device/approval?userCode=`
pub async fn approval(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    axum::extract::Query(query): axum::extract::Query<ApprovalQuery>,
) -> Result<Json<ApprovalDto>, ApiError> {
    if authenticated.session_id.is_none() {
        return Err(ApiError::forbidden("an interactive session is required"));
    }
    let api = state
        .api()
        .ok_or_else(|| ApiError::unavailable("native API is not configured"))?;
    let now = Timestamp::from_millis(system_now_ms());
    device::reserve_attempt(api.pool(), authenticated.account, now)
        .await
        .map_err(map_error)?;
    let info = device::describe(api.pool(), &query.user_code, now)
        .await
        .map_err(map_error)?
        .ok_or_else(|| ApiError::not_found("device code"))?;
    Ok(Json(ApprovalDto {
        account_id: authenticated.account_public(),
        client_id: info.client_id,
        scopes: info.scopes,
        expires_at_ms: info.expires_at_ms,
    }))
}

/// `POST /api/v1/auth/device/code`
pub async fn code(
    State(state): State<AppState>,
    Extension(source): Extension<ClientSource>,
    Json(body): Json<StartRequest>,
) -> Result<Json<StartResponse>, ApiError> {
    let api = state
        .api()
        .ok_or_else(|| ApiError::unavailable("native API is not configured"))?;
    check_client(api, &body.client_id)?;
    require_admission(api.pool(), crate::auth::budget::DEVICE_CODE_START, &source).await?;
    let started = device::start(
        api.pool(),
        &body.client_id,
        &body.scopes,
        Timestamp::from_millis(system_now_ms()),
        10 * 60 * 1_000,
    )
    .await
    .map_err(map_error)?;
    Ok(Json(StartResponse {
        device_code: started.device_code,
        user_code: started.user_code,
        verification_uri: format!("{}/auth/device", api.public_base_url()),
        expires_in: started.expires_in,
        interval: started.interval,
    }))
}

/// `POST /api/v1/auth/device/approve`
pub async fn approve(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Json(body): Json<ApproveRequest>,
) -> Result<Json<ApproveResponse>, ApiError> {
    if authenticated.session_id.is_none() {
        return Err(ApiError::forbidden("an interactive session is required"));
    }
    require_recent(&authenticated)?;
    let api = state
        .api()
        .ok_or_else(|| ApiError::unavailable("native API is not configured"))?;
    let scopes = device::approve(
        api.pool(),
        &body.user_code,
        body.client_id.as_deref(),
        body.scopes.as_deref(),
        authenticated.account,
        Timestamp::from_millis(system_now_ms()),
    )
    .await
    .map_err(map_error)?;
    Ok(Json(ApproveResponse { scopes }))
}

/// `POST /api/v1/auth/device/deny`
pub async fn deny(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Json(body): Json<DenyRequest>,
) -> Result<axum::http::StatusCode, ApiError> {
    if authenticated.session_id.is_none() {
        return Err(ApiError::forbidden("an interactive session is required"));
    }
    require_recent(&authenticated)?;
    let api = state
        .api()
        .ok_or_else(|| ApiError::unavailable("native API is not configured"))?;
    device::deny(
        api.pool(),
        &body.user_code,
        authenticated.account,
        Timestamp::from_millis(system_now_ms()),
    )
    .await
    .map_err(map_error)?;
    Ok(axum::http::StatusCode::NO_CONTENT)
}

/// `POST /api/v1/auth/device/token`
pub async fn token(
    State(state): State<AppState>,
    Extension(source): Extension<ClientSource>,
    Json(body): Json<TokenRequest>,
) -> Result<Json<TokenResponse>, ApiError> {
    let api = state
        .api()
        .ok_or_else(|| ApiError::unavailable("native API is not configured"))?;
    check_client(api, &body.client_id)?;
    require_admission(api.pool(), crate::auth::budget::DEVICE_TOKEN, &source).await?;
    let now = Timestamp::from_millis(system_now_ms());
    // Approval consumption and credential issuance share one transaction. A
    // failure rolls the approval back atomically; there is no post-hoc restore
    // that could re-enable a grant whose credential may already exist.
    let mut tx = api
        .pool()
        .begin()
        .await
        .map_err(|error| ApiError::from_store(crate::store::StoreError::Database(error)))?;
    let poll = device::poll_in_tx(&mut tx, &body.device_code, now)
        .await
        .map_err(map_error)?;
    match poll {
        Poll::Approved { account, scopes } => {
            let issued = crate::auth::automation::issue_in_tx(
                &mut tx,
                account,
                "cli-device",
                "device authorization grant",
                &scopes,
                Timestamp::from_millis(
                    now.as_millis()
                        .saturating_add(crate::auth::DEVICE_CREDENTIAL_LIFETIME_MS),
                ),
                "device-grant",
                now,
            )
            .await
            .map_err(|error| match error {
                crate::auth::automation::AutomationError::Store(store) => {
                    ApiError::from_store(store)
                }
                other => ApiError::unprocessable("device_token_failed", other.to_string()),
            })?;
            tx.commit()
                .await
                .map_err(|error| ApiError::from_store(crate::store::StoreError::Database(error)))?;
            let _ = crate::auth::management::record_event(
                api.pool(),
                Some(account),
                &account.public_id().to_hyphenated(),
                "auth.login",
                None,
                "success",
                Some("method=device"),
            )
            .await;
            Ok(Json(TokenResponse {
                access_token: issued.token.expose().to_owned(),
                token_type: "Bearer".to_owned(),
                expires_in: crate::auth::DEVICE_CREDENTIAL_LIFETIME_MS / 1_000,
                scopes: issued.scopes,
            }))
        }
        other => {
            // Persist interval/status observations even when this poll is not the
            // one that completes the grant.
            tx.commit()
                .await
                .map_err(|error| ApiError::from_store(crate::store::StoreError::Database(error)))?;
            match other {
                Poll::Pending => Err(ApiError::bad_request(
                    "authorization_pending",
                    "the user has not approved this device yet",
                )),
                Poll::SlowDown => Err(ApiError::bad_request(
                    "slow_down",
                    "polling faster than the advertised interval",
                )),
                Poll::Denied => Err(ApiError::bad_request(
                    "access_denied",
                    "the user denied this device",
                )),
                Poll::Expired => Err(ApiError::bad_request(
                    "expired_token",
                    "the device code is expired or consumed",
                )),
                Poll::Approved { .. } => unreachable!("approved handled above"),
            }
        }
    }
}

fn map_error(error: device::DeviceError) -> ApiError {
    match error {
        device::DeviceError::Store(store) => ApiError::from_store(store),
        device::DeviceError::Invalid(detail) => {
            ApiError::unprocessable("invalid_device_request", detail)
        }
        device::DeviceError::NotFound => {
            ApiError::bad_request("invalid_user_code", "user code is unknown or expired")
        }
        device::DeviceError::Unavailable => {
            ApiError::conflict("device_unavailable", "device code is unavailable")
        }
        device::DeviceError::RateLimited => ApiError::rate_limited(
            "too_many_device_attempts",
            "too many device approval attempts; try again later",
        ),
        device::DeviceError::Forbidden(detail) => ApiError::forbidden(detail),
    }
}

use melodee_domain::reporting::Timestamp;
