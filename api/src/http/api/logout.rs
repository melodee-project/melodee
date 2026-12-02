//! Current-session logout.

use axum::extract::{Extension, State};
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use melodee_domain::reporting::Timestamp;

use super::{ApiError, Authenticated, system_now_ms};

/// `POST /api/v1/auth/logout`
pub async fn logout(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
) -> Result<Response, ApiError> {
    let api = state
        .api()
        .ok_or_else(|| ApiError::unavailable("native API is not configured"))?;
    let Some(family) = authenticated.family_id else {
        return Err(ApiError::forbidden(
            "only an interactive session can log out here",
        ));
    };
    crate::auth::durable::revoke_family(
        api.pool(),
        family,
        Timestamp::from_millis(system_now_ms()),
    )
    .await
    .map_err(|error| match error {
        crate::auth::durable::DurableAuthError::Store(store) => ApiError::from_store(store),
        crate::auth::durable::DurableAuthError::Auth(_) => {
            ApiError::unauthenticated("the session is no longer active")
        }
    })?;
    let _ = crate::auth::management::record_event(
        api.pool(),
        Some(authenticated.account),
        &authenticated.account_public(),
        "auth.logout",
        None,
        "success",
        Some("interactive logout"),
    )
    .await;
    let mut response = StatusCode::NO_CONTENT.into_response();
    for value in super::cookies::clear_cookies(api.public_base_url().starts_with("https://")) {
        if let Ok(value) = header::HeaderValue::from_str(&value) {
            response.headers_mut().append(header::SET_COOKIE, value);
        }
    }
    Ok(response)
}

use crate::http::AppState;
