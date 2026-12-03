//! Public magic-link sign-in endpoints (S3-01).
//!
//! Unknown/unverified/rate-limited addresses receive the same accepted response.
//! A raw link is handed only to the configured delivery; it is never logged or
//! returned by the request endpoint.

use axum::Json;
use axum::extract::{Extension, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use melodee_domain::reporting::Timestamp;
use serde::{Deserialize, Serialize};

use super::{ApiError, ClientSource, require_admission, system_now_ms};
use crate::auth::durable;
use crate::auth::magic_link::{self, MagicLinkPolicy, MagicLinkPurpose};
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
    /// Always `accepted`; no account enumeration.
    pub status: String,
}

/// Confirm body.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConfirmBody {
    /// Raw one-time link token.
    pub token: String,
    /// Optional client binding that must match the request.
    pub binding: Option<String>,
}

/// `POST /api/v1/auth/magic-links`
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
    match magic_link::request_sign_in(api.pool(), &body.email, None, &policy, now).await {
        Ok(Some((email, token, expires))) => {
            // Delivery happens after the response decision and off the request
            // path, so a slow or failed SMTP transaction cannot become an
            // account-existence timing signal.
            tokio::spawn(async move {
                if let Err(error) = delivery(email, token, MagicLinkPurpose::SignIn, expires).await
                {
                    tracing::warn!(%error, "magic-link delivery failed");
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
        Err(error) => {
            tracing::warn!(reason = error.reason_code(), "magic-link request declined");
        }
    }
    Ok((
        StatusCode::ACCEPTED,
        Json(AcceptedDto {
            status: "accepted".to_owned(),
        }),
    ))
}

/// `POST /api/v1/auth/magic-links/confirm`
pub async fn confirm(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<ConfirmBody>,
) -> Result<Response, ApiError> {
    let api = state
        .api()
        .ok_or_else(|| ApiError::unavailable("native API is not configured"))?;
    let now = Timestamp::from_millis(system_now_ms());
    // Consumption and issuance share one transaction: a disabled account or a
    // failed grant rolls the consumption back, and a committed grant cannot be
    // produced twice from the same link.
    let mut tx = api
        .pool()
        .begin()
        .await
        .map_err(|error| ApiError::from_store(crate::store::StoreError::Database(error)))?;
    let account =
        magic_link::consume_sign_in_in_tx(&mut tx, &body.token, body.binding.as_deref(), now)
            .await
            .map_err(|error| match error {
                magic_link::MagicLinkError::Store(store) => ApiError::from_store(store),
                magic_link::MagicLinkError::Unauthorized
                | magic_link::MagicLinkError::Invalid(_)
                | magic_link::MagicLinkError::RateLimited => {
                    ApiError::unauthenticated("the magic link is not valid")
                }
            })?;
    let issued = durable::issue_in_tx(
        &mut tx,
        account,
        "magic_link",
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
        "auth.login",
        None,
        "success",
        Some("method=magic_link"),
    )
    .await;
    super::session_issue::session_response(
        &issued,
        super::session_issue::is_browser_request(&headers),
        super::session_issue::secure_cookies(api.public_base_url()),
    )
}
