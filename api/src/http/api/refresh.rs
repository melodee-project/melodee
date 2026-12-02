//! Long-lived session refresh.
//!
//! The opaque session credential is short-lived for normal API authentication
//! (`rotate_at`) but remains a refresh credential until the family absolute
//! expiry. Refreshing rotates it atomically; replay of the consumed credential
//! revokes the family through the durable session engine.
//!
//! Browser clients present the `HttpOnly` session cookie and receive the rotated
//! credential only as a replacement cookie — the token never enters JSON, so an
//! XSS cannot capture the long-lived credential. Native clients present the
//! bearer in the JSON body and receive the rotated bearer in JSON.

use axum::body::Bytes;
use axum::extract::State;
use axum::http::HeaderMap;
use axum::response::Response;
use melodee_domain::reporting::Timestamp;
use serde::Deserialize;

use super::ApiError;
use crate::auth::durable;
use crate::http::AppState;

/// Refresh request. `refresh_token` may be omitted by a browser, which presents
/// the `HttpOnly` session cookie instead.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RefreshBody {
    /// Current or expired access credential; never placed in a URL.
    pub refresh_token: Option<String>,
}

/// `POST /api/v1/auth/refresh`
pub async fn refresh(
    State(state): State<AppState>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<Response, ApiError> {
    let api = state
        .api()
        .ok_or_else(|| ApiError::unavailable("native API is not configured"))?;
    let browser = super::session_issue::is_browser_request(&headers);
    let mut supplied = None;
    if !body.is_empty() {
        let parsed: RefreshBody = serde_json::from_slice(&body)
            .map_err(|_| ApiError::bad_request("invalid_request", "body is not valid JSON"))?;
        supplied = parsed.refresh_token;
    }
    let cookie_token = if browser {
        super::cookies::cookie(&headers, super::cookies::SESSION_COOKIE)
    } else {
        None
    };
    let from_cookie = supplied
        .as_deref()
        .map_or_else(|| cookie_token.is_some(), |_| false);
    let token = match supplied.filter(|value| !value.trim().is_empty()) {
        Some(token) => token,
        None => cookie_token.ok_or_else(|| {
            ApiError::unauthenticated("a refresh credential or session cookie is required")
        })?,
    };
    if token.len() > 512 {
        return Err(ApiError::unauthenticated(
            "the refresh credential is invalid",
        ));
    }
    if from_cookie {
        // A cookie is ambient authority: same-origin alone does not prove the
        // request was issued by the application, so the double-submit CSRF proof
        // is mandatory in addition to the origin check.
        if !super::cookies::csrf_matches(&headers) {
            return Err(ApiError::forbidden(
                "cookie-authenticated refresh requires the CSRF token",
            ));
        }
        if !super::cookies::same_origin(&headers, api.public_base_url()) {
            return Err(ApiError::forbidden(
                "cookie-authenticated refresh requires the configured origin",
            ));
        }
    }
    let now = Timestamp::from_millis(super::system_now_ms());
    let issued = durable::rotate(
        api.pool(),
        &token,
        now,
        crate::auth::DEFAULT_SESSION_ROTATION_MS,
    )
    .await
    .map_err(|error| match error {
        durable::DurableAuthError::Auth(crate::auth::AuthError::ReplayDetected) => {
            ApiError::unauthenticated(
                "the refresh credential was replayed; the session family is revoked",
            )
        }
        durable::DurableAuthError::Auth(crate::auth::AuthError::Expired) => {
            ApiError::unauthenticated("the refresh session has expired")
        }
        durable::DurableAuthError::Auth(_) => {
            ApiError::unauthenticated("the refresh credential is invalid or revoked")
        }
        durable::DurableAuthError::Store(store) => ApiError::from_store(store),
    })?;
    let _ = crate::auth::management::record_event(
        api.pool(),
        Some(issued.session.account),
        &issued.session.account.public_id().to_hyphenated(),
        "auth.refresh",
        None,
        "success",
        Some(if browser {
            "rotation=browser"
        } else {
            "rotation=native"
        }),
    )
    .await;
    super::session_issue::refresh_response(
        &issued,
        browser,
        super::session_issue::secure_cookies(api.public_base_url()),
    )
}
