//! Google identity linking endpoints (S3-01).

use axum::Json;
use axum::extract::{Extension, Query, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use melodee_domain::reporting::Timestamp;
use serde::{Deserialize, Serialize};

use super::{
    ApiError, Authenticated, ClientSource, require_admission, require_recent, system_now_ms,
};
use crate::auth::{google, linking};
use crate::http::AppState;

/// Nonce response.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct NonceDto {
    /// One-time nonce to supply to Google.
    pub nonce: String,
    /// Expiry epoch milliseconds.
    pub expires_at_millis: u64,
}

/// Link body.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LinkBody {
    /// Google ID token.
    pub id_token: String,
}

/// Linked identity response.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LinkedDto {
    /// Provider.
    pub provider: String,
    /// Issuer.
    pub issuer: String,
    /// Subject.
    pub subject: String,
}

/// `POST /api/v1/auth/google/nonce`
pub async fn nonce(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
) -> Result<Json<NonceDto>, ApiError> {
    if authenticated.session_id.is_none() {
        return Err(ApiError::forbidden("an interactive session is required"));
    }
    require_recent(&authenticated)?;
    let api = state
        .api()
        .ok_or_else(|| ApiError::unavailable("native API is not configured"))?;
    if api.google().is_none() {
        return Err(ApiError::unavailable("Google identity is not configured"));
    }
    let now = Timestamp::from_millis(system_now_ms());
    let (nonce, expires) =
        google::create_nonce(api.pool(), authenticated.account, now, 10 * 60 * 1_000)
            .await
            .map_err(map_error)?;
    Ok(Json(NonceDto {
        nonce,
        expires_at_millis: expires.as_millis(),
    }))
}

/// `POST /api/v1/auth/google/link`
pub async fn link(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Json(body): Json<LinkBody>,
) -> Result<Json<LinkedDto>, ApiError> {
    if authenticated.session_id.is_none() {
        return Err(ApiError::forbidden("an interactive session is required"));
    }
    require_recent(&authenticated)?;
    let api = state
        .api()
        .ok_or_else(|| ApiError::unavailable("native API is not configured"))?;
    let settings = api
        .google()
        .ok_or_else(|| ApiError::unavailable("Google identity is not configured"))?;
    let identity = google::verify(settings, &body.id_token)
        .await
        .map_err(map_error)?;
    let now = Timestamp::from_millis(system_now_ms());
    if !google::consume_nonce(api.pool(), authenticated.account, &identity.nonce, now)
        .await
        .map_err(map_error)?
    {
        return Err(ApiError::unauthenticated("the Google nonce is not valid"));
    }
    let linked = linking::link_verified(
        api.pool(),
        authenticated.account,
        "google",
        &identity.issuer,
        &identity.subject,
        now,
    )
    .await
    .map_err(|error| match error {
        linking::LinkError::Store(store) => ApiError::from_store(store),
        linking::LinkError::Conflict => ApiError::conflict(
            "identity_conflict",
            "this Google identity is already linked to another account",
        ),
        linking::LinkError::LastUsablePath | linking::LinkError::NotFound => {
            ApiError::unprocessable("identity_link_failed", "identity could not be linked")
        }
    })?;
    Ok(Json(LinkedDto {
        provider: linked.provider,
        issuer: linked.issuer,
        subject: linked.subject,
    }))
}

fn map_error(error: google::GoogleError) -> ApiError {
    match error {
        google::GoogleError::Store(store) => ApiError::from_store(store),
        google::GoogleError::Nonce => ApiError::unauthenticated("the Google nonce is not valid"),
        google::GoogleError::Invalid(detail) => {
            ApiError::unauthenticated(format!("Google token is not valid: {detail}"))
        }
        google::GoogleError::Jwks(detail) => {
            ApiError::unavailable(format!("Google verification unavailable: {detail}"))
        }
    }
}

/// Native Google sign-in nonce response.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SignInNonceDto {
    /// One-time nonce to pass to Google.
    pub nonce: String,
    /// Expiry epoch milliseconds.
    pub expires_at_millis: u64,
}

/// Native Google sign-in body.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SignInTokenBody {
    /// Google ID token.
    pub id_token: String,
}

/// `POST /api/v1/auth/google/sign-in/nonce`
pub async fn sign_in_nonce(
    State(state): State<AppState>,
    Extension(source): Extension<ClientSource>,
) -> Result<Json<SignInNonceDto>, ApiError> {
    let api = state
        .api()
        .ok_or_else(|| ApiError::unavailable("native API is not configured"))?;
    require_admission(api.pool(), crate::auth::budget::GOOGLE_START, &source).await?;
    if api.google().is_none() {
        return Err(ApiError::unavailable("Google identity is not configured"));
    }
    let (nonce, expires) = google::create_sign_in_nonce(
        api.pool(),
        Timestamp::from_millis(system_now_ms()),
        10 * 60 * 1_000,
    )
    .await
    .map_err(map_error)?;
    Ok(Json(SignInNonceDto {
        nonce,
        expires_at_millis: expires.as_millis(),
    }))
}

/// `POST /api/v1/auth/google/sign-in/token`
///
/// Native clients exchange a verified Google ID token for a Melodee session. The
/// identity must already be linked; an unknown provider identity never creates an
/// account. A Google token is not itself a Melodee credential.
pub async fn sign_in_token(
    State(state): State<AppState>,
    Extension(source): Extension<ClientSource>,
    headers: HeaderMap,
    Json(body): Json<SignInTokenBody>,
) -> Result<Response, ApiError> {
    let api = state
        .api()
        .ok_or_else(|| ApiError::unavailable("native API is not configured"))?;
    require_admission(api.pool(), crate::auth::budget::GOOGLE_TOKEN, &source).await?;
    let settings = api
        .google()
        .ok_or_else(|| ApiError::unavailable("Google identity is not configured"))?;
    let now = Timestamp::from_millis(system_now_ms());
    let identity = google::verify(settings, &body.id_token)
        .await
        .map_err(map_error)?;
    if !google::consume_sign_in_nonce(api.pool(), &identity.nonce, now)
        .await
        .map_err(map_error)?
    {
        return Err(ApiError::unauthenticated(
            "the Google sign-in nonce is not valid",
        ));
    }
    let account = linking::find_account(api.pool(), &identity.issuer, &identity.subject)
        .await
        .map_err(|error| match error {
            linking::LinkError::Store(store) => ApiError::from_store(store),
            _ => ApiError::internal("could not resolve the linked identity"),
        })?
        .ok_or_else(|| {
            ApiError::unauthenticated("this Google identity is not linked to a Melodee account")
        })?;
    crate::store::accounts::require_active(api.pool(), account.public_id())
        .await
        .map_err(|_| ApiError::unauthenticated("the account is not available"))?;
    let issued = crate::auth::durable::issue(
        api.pool(),
        account,
        "google",
        now,
        crate::auth::DEFAULT_SESSION_ROTATION_MS,
        crate::auth::DEFAULT_SESSION_ABSOLUTE_MS,
    )
    .await
    .map_err(|error| match error {
        crate::auth::durable::DurableAuthError::Store(store) => ApiError::from_store(store),
        crate::auth::durable::DurableAuthError::Auth(_) => {
            ApiError::unauthenticated("the account is not available")
        }
    })?;
    let _ = crate::auth::management::record_event(
        api.pool(),
        Some(account),
        &account.public_id().to_hyphenated(),
        "auth.login",
        None,
        "success",
        Some("method=google_native"),
    )
    .await;
    super::session_issue::session_response(
        &issued,
        super::session_issue::is_browser_request(&headers),
        super::session_issue::secure_cookies(api.public_base_url()),
    )
}

/// Start response.
#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct CallbackQuery {
    /// Authorization code.
    pub code: Option<String>,
    /// Opaque state.
    pub state: Option<String>,
}

/// `GET /api/v1/auth/google/start`
pub async fn start(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
) -> Result<Response, ApiError> {
    if authenticated.session_id.is_none() {
        return Err(ApiError::forbidden("an interactive session is required"));
    }
    require_recent(&authenticated)?;
    let api = state
        .api()
        .ok_or_else(|| ApiError::unavailable("native API is not configured"))?;
    let settings = api
        .google()
        .ok_or_else(|| ApiError::unavailable("Google identity is not configured"))?;
    let flow = google::create_flow(
        api.pool(),
        settings,
        authenticated.account,
        Timestamp::from_millis(system_now_ms()),
        10 * 60 * 1_000,
    )
    .await
    .map_err(map_error)?;
    let secure = settings
        .redirect_uri
        .as_deref()
        .is_some_and(|uri| uri.starts_with("https://"));
    let cookie = format!(
        "melodee_google_verifier={}; HttpOnly; SameSite=Lax; Path=/api/v1/auth/google; Max-Age=600{}",
        flow.verifier,
        if secure { "; Secure" } else { "" }
    );
    let mut response = StatusCode::SEE_OTHER.into_response();
    let headers = response.headers_mut();
    headers.insert(
        header::LOCATION,
        header::HeaderValue::from_str(&flow.authorization_url)
            .map_err(|_| ApiError::internal("invalid authorization URL"))?,
    );
    headers.insert(
        header::SET_COOKIE,
        header::HeaderValue::from_str(&cookie)
            .map_err(|_| ApiError::internal("invalid flow cookie"))?,
    );
    Ok(response)
}

/// `GET /api/v1/auth/google/callback`
pub async fn callback(
    State(state): State<AppState>,
    Query(query): Query<CallbackQuery>,
    headers: axum::http::HeaderMap,
) -> Result<Json<LinkedDto>, ApiError> {
    let api = state
        .api()
        .ok_or_else(|| ApiError::unavailable("native API is not configured"))?;
    let settings = api
        .google()
        .ok_or_else(|| ApiError::unavailable("Google identity is not configured"))?;
    let code = query
        .code
        .as_deref()
        .filter(|value| !value.is_empty())
        .ok_or_else(|| ApiError::bad_request("invalid_callback", "code is required"))?;
    let state_value = query
        .state
        .as_deref()
        .filter(|value| !value.is_empty())
        .ok_or_else(|| ApiError::bad_request("invalid_callback", "state is required"))?;
    let verifier = headers
        .get(header::COOKIE)
        .and_then(|value| value.to_str().ok())
        .and_then(cookie_value)
        .ok_or_else(|| ApiError::unauthenticated("the Google flow cookie is missing"))?;
    let now = Timestamp::from_millis(system_now_ms());
    let (account, identity) =
        google::complete_flow(api.pool(), settings, code, state_value, &verifier, now)
            .await
            .map_err(map_error)?;
    let linked = linking::link_verified(
        api.pool(),
        account,
        "google",
        &identity.issuer,
        &identity.subject,
        now,
    )
    .await
    .map_err(|error| match error {
        linking::LinkError::Store(store) => ApiError::from_store(store),
        linking::LinkError::Conflict => ApiError::conflict(
            "identity_conflict",
            "this Google identity is already linked to another account",
        ),
        linking::LinkError::LastUsablePath | linking::LinkError::NotFound => {
            ApiError::unprocessable("identity_link_failed", "identity could not be linked")
        }
    })?;
    Ok(Json(LinkedDto {
        provider: linked.provider,
        issuer: linked.issuer,
        subject: linked.subject,
    }))
}

fn cookie_value(header_value: &str) -> Option<String> {
    header_value.split(';').find_map(|part| {
        let (name, value) = part.trim().split_once('=')?;
        (name == "melodee_google_verifier").then(|| value.to_owned())
    })
}

/// `GET /api/v1/auth/google/sign-in/start`
pub async fn start_sign_in(
    State(state): State<AppState>,
    Extension(source): Extension<ClientSource>,
) -> Result<Response, ApiError> {
    let api = state
        .api()
        .ok_or_else(|| ApiError::unavailable("native API is not configured"))?;
    require_admission(api.pool(), crate::auth::budget::GOOGLE_START, &source).await?;
    let settings = api
        .google()
        .ok_or_else(|| ApiError::unavailable("Google identity is not configured"))?;
    let flow = google::create_sign_in_flow(
        api.pool(),
        settings,
        Timestamp::from_millis(system_now_ms()),
        10 * 60 * 1_000,
    )
    .await
    .map_err(map_error)?;
    let secure = settings
        .redirect_uri
        .as_deref()
        .is_some_and(|uri| uri.starts_with("https://"));
    let cookie = format!(
        "melodee_google_verifier={}; HttpOnly; SameSite=Lax; Path=/api/v1/auth/google; Max-Age=600{}",
        flow.verifier,
        if secure { "; Secure" } else { "" }
    );
    let mut response = StatusCode::SEE_OTHER.into_response();
    let headers = response.headers_mut();
    headers.insert(
        header::LOCATION,
        header::HeaderValue::from_str(&flow.authorization_url)
            .map_err(|_| ApiError::internal("invalid authorization URL"))?,
    );
    headers.insert(
        header::SET_COOKIE,
        header::HeaderValue::from_str(&cookie)
            .map_err(|_| ApiError::internal("invalid flow cookie"))?,
    );
    Ok(response)
}

/// `GET /api/v1/auth/google/sign-in/callback`
pub async fn callback_sign_in(
    State(state): State<AppState>,
    Query(query): Query<CallbackQuery>,
    headers: axum::http::HeaderMap,
) -> Result<Response, ApiError> {
    let api = state
        .api()
        .ok_or_else(|| ApiError::unavailable("native API is not configured"))?;
    let settings = api
        .google()
        .ok_or_else(|| ApiError::unavailable("Google identity is not configured"))?;
    let code = query
        .code
        .as_deref()
        .filter(|value| !value.is_empty())
        .ok_or_else(|| ApiError::bad_request("invalid_callback", "code is required"))?;
    let state_value = query
        .state
        .as_deref()
        .filter(|value| !value.is_empty())
        .ok_or_else(|| ApiError::bad_request("invalid_callback", "state is required"))?;
    let verifier = headers
        .get(header::COOKIE)
        .and_then(|value| value.to_str().ok())
        .and_then(cookie_value)
        .ok_or_else(|| ApiError::unauthenticated("the Google flow cookie is missing"))?;
    let now = Timestamp::from_millis(system_now_ms());
    let (account, _identity) =
        google::complete_sign_in_flow(api.pool(), settings, code, state_value, &verifier, now)
            .await
            .map_err(map_error)?;
    let issued = crate::auth::durable::issue(
        api.pool(),
        account,
        "google",
        now,
        crate::auth::DEFAULT_SESSION_ROTATION_MS,
        crate::auth::DEFAULT_SESSION_ABSOLUTE_MS,
    )
    .await
    .map_err(|error| match error {
        crate::auth::durable::DurableAuthError::Store(store) => ApiError::from_store(store),
        crate::auth::durable::DurableAuthError::Auth(_) => {
            ApiError::unauthenticated("the account is not available")
        }
    })?;
    let _ = crate::auth::management::record_event(
        api.pool(),
        Some(account),
        &account.public_id().to_hyphenated(),
        "auth.login",
        None,
        "success",
        Some("method=google"),
    )
    .await;
    let browser = super::session_issue::is_browser_request(&headers);
    let secure = super::session_issue::secure_cookies(api.public_base_url());
    // Exactly one owner emits the session/CSRF cookie pair: either the browser
    // return redirect or the ordinary browser session response, never both.
    let mut response = super::session_issue::browser_callback_response(
        &issued,
        browser,
        api.browser_return_url(),
        secure,
    )?;
    super::session_issue::append_cookie(
        &mut response,
        &super::cookies::expired_cookie("melodee_google_verifier", "/api/v1/auth/google", secure),
    )?;
    Ok(response)
}
