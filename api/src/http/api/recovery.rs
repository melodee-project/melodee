//! Email-based ordinary account recovery (S3-01).
//!
//! Requests never reveal whether an address is registered. Confirmation consumes
//! the one-time link, revokes every existing session family, records an audit
//! event and issues a fresh session.

use axum::Json;
use axum::extract::{Extension, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use melodee_domain::reporting::Timestamp;
use serde::{Deserialize, Serialize};

use super::{ApiError, ClientSource, require_admission, system_now_ms};
use crate::auth::magic_link::{self, MagicLinkPolicy, MagicLinkPurpose};
use crate::auth::{durable, management};
use crate::http::AppState;

/// Request body.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RequestBody {
    /// Email address.
    pub email: String,
}

/// Generic accepted response.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AcceptedDto {
    /// Always accepted.
    pub status: String,
}

/// Confirmation body.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConfirmBody {
    /// Raw one-time recovery token.
    pub token: String,
    /// Optional client binding.
    pub binding: Option<String>,
}

/// `POST /api/v1/auth/recovery`
pub async fn request(
    State(state): State<AppState>,
    Extension(source): Extension<ClientSource>,
    Json(body): Json<RequestBody>,
) -> Result<(StatusCode, Json<AcceptedDto>), ApiError> {
    let api = state
        .api()
        .ok_or_else(|| ApiError::unavailable("native API is not configured"))?;
    require_admission(api.pool(), crate::auth::budget::MAGIC_LINK_REQUEST, &source).await?;
    let delivery = api
        .magic_link_delivery()
        .cloned()
        .ok_or_else(|| ApiError::unavailable("email delivery is not configured"))?;
    let now = Timestamp::from_millis(system_now_ms());
    let policy = MagicLinkPolicy::reference();
    match magic_link::request_recovery(api.pool(), &body.email, None, &policy, now).await {
        Ok(Some((email, token, expires))) => {
            // See magic-links: delivery is off the request path so SMTP latency
            // cannot reveal whether an account exists.
            tokio::spawn(async move {
                if let Err(error) =
                    delivery(email, token, MagicLinkPurpose::Recovery, expires).await
                {
                    tracing::warn!(%error, "recovery delivery failed");
                }
            });
        }
        Ok(None) => {}
        Err(magic_link::MagicLinkError::Invalid(detail)) => {
            return Err(ApiError::bad_request("invalid_email", detail));
        }
        Err(magic_link::MagicLinkError::Store(store)) => {
            return Err(ApiError::from_store(store));
        }
        Err(error) => tracing::warn!(reason = error.reason_code(), "recovery request declined"),
    }
    Ok((
        StatusCode::ACCEPTED,
        Json(AcceptedDto {
            status: "accepted".to_owned(),
        }),
    ))
}

/// `POST /api/v1/auth/recovery/confirm`
pub async fn confirm(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<ConfirmBody>,
) -> Result<Response, ApiError> {
    let api = state
        .api()
        .ok_or_else(|| ApiError::unavailable("native API is not configured"))?;
    let now = Timestamp::from_millis(system_now_ms());
    // One transaction owns the whole finalization: active-account eligibility,
    // one-time link consumption, revocation of prior families, the replacement
    // session and its durable metadata. Any failure rolls every effect back, so
    // an ambiguous outcome can never consume twice or revive a revoked family.
    let mut tx = api
        .pool()
        .begin()
        .await
        .map_err(|error| ApiError::from_store(crate::store::StoreError::Database(error)))?;
    let account =
        magic_link::consume_recovery_in_tx(&mut tx, &body.token, body.binding.as_deref(), now)
            .await
            .map_err(|error| match error {
                magic_link::MagicLinkError::Store(store) => ApiError::from_store(store),
                magic_link::MagicLinkError::Unauthorized
                | magic_link::MagicLinkError::Invalid(_)
                | magic_link::MagicLinkError::RateLimited => {
                    ApiError::unauthenticated("the recovery link is not valid")
                }
            })?;
    let revoked = management::revoke_all_in_tx(&mut tx, account, now)
        .await
        .map_err(ApiError::from_store)?;
    let issued = durable::issue_in_tx(
        &mut tx,
        account,
        "recovery",
        now,
        crate::auth::DEFAULT_SESSION_ROTATION_MS,
        crate::auth::DEFAULT_SESSION_ABSOLUTE_MS,
    )
    .await
    .map_err(|error| match error {
        durable::DurableAuthError::Store(store) => ApiError::from_store(store),
        durable::DurableAuthError::Auth(_) => {
            ApiError::unauthenticated("the account is not available")
        }
    })?;
    tx.commit()
        .await
        .map_err(|error| ApiError::from_store(crate::store::StoreError::Database(error)))?;
    let _ = crate::auth::management::record_event(
        api.pool(),
        Some(account),
        &account.public_id().to_hyphenated(),
        "auth.recovery",
        None,
        "success",
        Some(&format!("families={revoked}")),
    )
    .await;
    let _ = crate::auth::management::record_event(
        api.pool(),
        Some(account),
        &account.public_id().to_hyphenated(),
        "auth.login",
        None,
        "success",
        Some("method=recovery"),
    )
    .await;
    super::session_issue::session_response(
        &issued,
        super::session_issue::is_browser_request(&headers),
        super::session_issue::secure_cookies(api.public_base_url()),
    )
}
