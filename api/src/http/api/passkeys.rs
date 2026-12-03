//! Passkey credential management API (S3-01).

use axum::Json;
use axum::extract::{Extension, Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use melodee_domain::public_id::kind;
use melodee_domain::reporting::Timestamp;
use serde::{Deserialize, Serialize};

use super::{
    ApiError, Authenticated, ClientSource, path_id, require_admission, require_recent,
    system_now_ms,
};
use crate::auth::passkey;
use crate::http::AppState;

/// Passkey DTO.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PasskeyDto {
    /// Public id, the only identifier the browser needs.
    pub id: String,
    /// Account-supplied label.
    pub label: Option<String>,
    /// Creation epoch milliseconds.
    pub created_at_millis: i64,
    /// Last successful assertion epoch milliseconds.
    pub last_used_at_millis: Option<i64>,
    /// Signature counter.
    pub sign_count: i64,
    /// Transports.
    pub transports: Option<String>,
    /// Backup state.
    pub backed_up: bool,
}

fn require_session(authenticated: &Authenticated) -> Result<(), ApiError> {
    if authenticated.session_id.is_none() {
        return Err(ApiError::forbidden(
            "an interactive session is required to manage passkeys",
        ));
    }
    Ok(())
}

/// `POST /api/v1/auth/passkeys/register/start`
pub async fn register_start(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
) -> Result<Json<serde_json::Value>, ApiError> {
    require_session(&authenticated)?;
    require_recent(&authenticated)?;
    let api = state
        .api()
        .ok_or_else(|| ApiError::unavailable("native API is not configured"))?;
    let webauthn = api
        .webauthn()
        .ok_or_else(|| ApiError::unavailable("WebAuthn is not configured"))?;
    let existing = passkey::webauthn_credentials(api.pool(), authenticated.account, |id| {
        api.volumes().get(id).cloned()
    })
    .await
    .map_err(map_error)?;
    let ids: Vec<_> = existing
        .iter()
        .map(|credential| credential.id.clone())
        .collect();
    let account_id = authenticated.account.public_id().to_hyphenated();
    let user_handle = authenticated.account.public_id().as_uuid();
    let (challenge, registration_state) =
        webauthn.start_registration(user_handle.as_bytes(), &account_id, "Melodee Account", &ids);
    let encoded = serde_json::to_string(&registration_state)
        .map_err(|error| ApiError::internal(error.to_string()))?;
    passkey::store_ceremony(
        api.pool(),
        authenticated.account,
        "register",
        &encoded,
        Timestamp::from_millis(system_now_ms()),
        5 * 60 * 1_000,
    )
    .await
    .map_err(map_error)?;
    serde_json::to_value(challenge)
        .map(Json)
        .map_err(|error| ApiError::internal(error.to_string()))
}

/// `POST /api/v1/auth/passkeys/authenticate/start`
pub async fn authenticate_start(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
) -> Result<Json<serde_json::Value>, ApiError> {
    require_session(&authenticated)?;
    require_recent(&authenticated)?;
    let api = state
        .api()
        .ok_or_else(|| ApiError::unavailable("native API is not configured"))?;
    let webauthn = api
        .webauthn()
        .ok_or_else(|| ApiError::unavailable("WebAuthn is not configured"))?;
    let credentials = passkey::webauthn_credentials(api.pool(), authenticated.account, |id| {
        api.volumes().get(id).cloned()
    })
    .await
    .map_err(map_error)?;
    if credentials.is_empty() {
        return Err(ApiError::conflict(
            "no_passkeys",
            "no passkey is registered for this account",
        ));
    }
    let user_handle = authenticated.account.public_id().as_uuid();
    let (challenge, authentication_state) =
        webauthn.start_authentication_with_creds_for_user(user_handle.as_bytes(), &credentials);
    let encoded = serde_json::to_string(&authentication_state)
        .map_err(|error| ApiError::internal(error.to_string()))?;
    passkey::store_ceremony(
        api.pool(),
        authenticated.account,
        "authenticate",
        &encoded,
        Timestamp::from_millis(system_now_ms()),
        5 * 60 * 1_000,
    )
    .await
    .map_err(map_error)?;
    serde_json::to_value(challenge)
        .map(Json)
        .map_err(|error| ApiError::internal(error.to_string()))
}

/// `GET /api/v1/auth/passkeys`
pub async fn list(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
) -> Result<Json<Vec<PasskeyDto>>, ApiError> {
    require_session(&authenticated)?;
    let api = state
        .api()
        .ok_or_else(|| ApiError::unavailable("native API is not configured"))?;
    let keys = passkey::list(api.pool(), authenticated.account)
        .await
        .map_err(map_error)?;
    Ok(Json(
        keys.into_iter()
            .map(|key| PasskeyDto {
                id: key.public_id.to_hyphenated(),
                label: key.label,
                created_at_millis: key.created_at_ms,
                last_used_at_millis: key.last_used_at_ms,
                sign_count: key.sign_count,
                transports: key.transports,
                backed_up: key.backed_up,
            })
            .collect(),
    ))
}

/// `DELETE /api/v1/auth/passkeys/{passkey_id}`
pub async fn revoke(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(passkey_id): Path<String>,
) -> Result<StatusCode, ApiError> {
    require_session(&authenticated)?;
    require_recent(&authenticated)?;
    let api = state
        .api()
        .ok_or_else(|| ApiError::unavailable("native API is not configured"))?;
    let id = path_id::<kind::PasskeyCredential>(&passkey_id, "passkey")?;
    // The last-usable-path invariant is enforced inside the revocation
    // transaction, serialized with contact retirement and identity unlinking.
    passkey::revoke(
        api.pool(),
        authenticated.account,
        id,
        Timestamp::from_millis(system_now_ms()),
    )
    .await
    .map_err(map_error)?;
    Ok(StatusCode::NO_CONTENT)
}

fn map_error(error: passkey::PasskeyError) -> ApiError {
    match error {
        passkey::PasskeyError::Store(store) => ApiError::from_store(store),
        passkey::PasskeyError::Invalid(detail) => {
            ApiError::unprocessable("invalid_passkey", detail)
        }
        passkey::PasskeyError::NotFound => ApiError::not_found("passkey"),
        passkey::PasskeyError::Conflict => {
            ApiError::conflict("passkey_conflict", "credential is unavailable")
        }
        passkey::PasskeyError::LastUsablePath => ApiError::conflict(
            "last_usable_path",
            "revoking the last passkey would remove the final sign-in path",
        ),
    }
}

/// Registration finish result.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RegistrationResult {
    /// Credential public id.
    pub id: String,
    /// Wire credential id.
    pub credential_id: String,
    /// Initial signature counter.
    pub sign_count: i64,
    /// Backup state.
    pub backed_up: bool,
}

/// Authentication finish result.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AuthenticationResult {
    /// User verification flag from the assertion.
    pub user_verified: bool,
    /// New signature counter.
    pub new_counter: u32,
    /// Backup state.
    pub backed_up: bool,
}

/// `POST /api/v1/auth/passkeys/register/finish`
pub async fn register_finish(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Json(body): Json<passkey_auth::RegistrationResponse>,
) -> Result<Json<RegistrationResult>, ApiError> {
    require_session(&authenticated)?;
    require_recent(&authenticated)?;
    let api = state
        .api()
        .ok_or_else(|| ApiError::unavailable("native API is not configured"))?;
    let webauthn = api
        .webauthn()
        .ok_or_else(|| ApiError::unavailable("WebAuthn is not configured"))?;
    let now = Timestamp::from_millis(system_now_ms());
    let encoded = passkey::consume_ceremony(api.pool(), authenticated.account, "register", now)
        .await
        .map_err(map_error)?
        .ok_or_else(|| ApiError::conflict("ceremony_missing", "no active registration ceremony"))?;
    let ceremony: passkey_auth::RegistrationState = serde_json::from_str(&encoded)
        .map_err(|_| ApiError::internal("stored registration ceremony is invalid"))?;
    let credential = webauthn
        .finish_registration(&ceremony, &body)
        .map_err(|error| {
            ApiError::unprocessable("passkey_verification_failed", error.to_string())
        })?;
    // Reject a disallowed authenticator before any protected object is written.
    let mut aaguid = String::with_capacity(32);
    for byte in credential.aaguid {
        use std::fmt::Write;
        let _ = write!(aaguid, "{byte:02x}");
    }
    if !api.webauthn_allows_aaguid(&aaguid) {
        return Err(ApiError::unprocessable(
            "passkey_attestation_not_allowed",
            "the authenticator AAGUID is not in the configured allowlist",
        ));
    }
    let credential_id = credential.id.to_b64url();
    let transports = (!credential.transports.is_empty()).then(|| credential.transports.join(","));
    let backed_up = credential
        .backup_state
        .or(credential.backup_eligible)
        .unwrap_or(false);
    let (volume_id, volume) = api
        .volumes()
        .writable()
        .ok_or_else(|| ApiError::unavailable("no writable storage volume is registered"))?;
    let object = passkey::store_object(
        api.pool(),
        volume,
        volume_id,
        authenticated.account,
        credential.public_key_cose.as_bytes(),
        now,
    )
    .await
    .map_err(map_error)?;
    let info = match passkey::register(
        api.pool(),
        authenticated.account,
        &credential_id,
        object.public_id,
        transports.as_deref(),
        Some(&aaguid),
        backed_up,
        i64::from(credential.counter),
        now,
    )
    .await
    {
        Ok(info) => info,
        Err(error) => {
            // The object was already published; retire its reference so a
            // failed registration cannot leave a usable orphan.
            let _ = passkey::retire_object(api.pool(), object.public_id, now).await;
            return Err(map_error(error));
        }
    };
    Ok(Json(RegistrationResult {
        id: info.public_id.to_hyphenated(),
        credential_id: info.credential_id,
        sign_count: info.sign_count,
        backed_up: info.backed_up,
    }))
}

/// `POST /api/v1/auth/passkeys/authenticate/finish`
pub async fn authenticate_finish(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Json(body): Json<passkey_auth::AuthenticationResponse>,
) -> Result<Json<AuthenticationResult>, ApiError> {
    require_session(&authenticated)?;
    require_recent(&authenticated)?;
    let api = state
        .api()
        .ok_or_else(|| ApiError::unavailable("native API is not configured"))?;
    let webauthn = api
        .webauthn()
        .ok_or_else(|| ApiError::unavailable("WebAuthn is not configured"))?;
    let now = Timestamp::from_millis(system_now_ms());
    let encoded = passkey::consume_ceremony(api.pool(), authenticated.account, "authenticate", now)
        .await
        .map_err(map_error)?
        .ok_or_else(|| {
            ApiError::conflict("ceremony_missing", "no active authentication ceremony")
        })?;
    let ceremony: passkey_auth::AuthenticationState = serde_json::from_str(&encoded)
        .map_err(|_| ApiError::internal("stored authentication ceremony is invalid"))?;
    let credentials = passkey::webauthn_credentials(api.pool(), authenticated.account, |id| {
        api.volumes().get(id).cloned()
    })
    .await
    .map_err(map_error)?;
    let asserted = passkey_auth::CredentialId::from_b64url(&body.id)
        .map_err(|_| ApiError::bad_request("invalid_credential", "credential id is malformed"))?;
    let stored = credentials
        .iter()
        .find(|credential| credential.id == asserted)
        .ok_or_else(|| ApiError::not_found("passkey"))?;
    let outcome = webauthn
        .finish_authentication(&ceremony, &body, stored)
        .map_err(|error| {
            ApiError::unprocessable("passkey_verification_failed", error.to_string())
        })?;
    passkey::update_authentication(
        api.pool(),
        authenticated.account,
        &outcome.credential_id.to_b64url(),
        i64::from(outcome.new_counter),
        outcome.backup_state,
        now,
    )
    .await
    .map_err(map_error)?;
    Ok(Json(AuthenticationResult {
        user_verified: outcome.user_verified,
        new_counter: outcome.new_counter,
        backed_up: outcome.backup_state,
    }))
}

/// Step-up result.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct StepUpResult {
    /// Fresh authentication instant epoch milliseconds.
    pub authenticated_at_millis: u64,
    /// Assertion user-verification flag.
    pub user_verified: bool,
}

/// Label update body.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LabelBody {
    /// New label; `null` clears it.
    pub label: Option<String>,
}

/// `PUT /api/v1/auth/passkeys/{passkey_id}`
pub async fn update(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(passkey_id): Path<String>,
    Json(body): Json<LabelBody>,
) -> Result<StatusCode, ApiError> {
    require_session(&authenticated)?;
    require_recent(&authenticated)?;
    let api = state
        .api()
        .ok_or_else(|| ApiError::unavailable("native API is not configured"))?;
    let id = path_id::<kind::PasskeyCredential>(&passkey_id, "passkey")?;
    passkey::set_label(api.pool(), authenticated.account, id, body.label.as_deref())
        .await
        .map_err(map_error)?;
    Ok(StatusCode::NO_CONTENT)
}

/// `POST /api/v1/auth/passkeys/step-up/start`
///
/// A stale-but-valid interactive session may begin a step-up ceremony: the
/// protection against a stolen session is the authenticator assertion itself,
/// which requires user verification.
pub async fn step_up_start(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
) -> Result<Json<serde_json::Value>, ApiError> {
    require_session(&authenticated)?;
    let api = state
        .api()
        .ok_or_else(|| ApiError::unavailable("native API is not configured"))?;
    let webauthn = api
        .webauthn()
        .ok_or_else(|| ApiError::unavailable("WebAuthn is not configured"))?;
    let credentials = passkey::webauthn_credentials(api.pool(), authenticated.account, |id| {
        api.volumes().get(id).cloned()
    })
    .await
    .map_err(map_error)?;
    if credentials.is_empty() {
        return Err(ApiError::conflict(
            "no_passkeys",
            "no passkey is registered for this account",
        ));
    }
    let user_handle = authenticated.account.public_id().as_uuid();
    let (challenge, authentication_state) =
        webauthn.start_authentication_with_creds_for_user(user_handle.as_bytes(), &credentials);
    let encoded = serde_json::to_string(&authentication_state)
        .map_err(|error| ApiError::internal(error.to_string()))?;
    passkey::store_ceremony(
        api.pool(),
        authenticated.account,
        "step_up",
        &encoded,
        Timestamp::from_millis(system_now_ms()),
        5 * 60 * 1_000,
    )
    .await
    .map_err(map_error)?;
    serde_json::to_value(challenge)
        .map(Json)
        .map_err(|error| ApiError::internal(error.to_string()))
}

/// `POST /api/v1/auth/passkeys/step-up/finish`
pub async fn step_up_finish(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Json(body): Json<passkey_auth::AuthenticationResponse>,
) -> Result<Json<StepUpResult>, ApiError> {
    require_session(&authenticated)?;
    let api = state
        .api()
        .ok_or_else(|| ApiError::unavailable("native API is not configured"))?;
    let webauthn = api
        .webauthn()
        .ok_or_else(|| ApiError::unavailable("WebAuthn is not configured"))?;
    let session = authenticated
        .session_id
        .ok_or_else(|| ApiError::forbidden("an interactive session is required to step up"))?;
    let now = Timestamp::from_millis(system_now_ms());
    let encoded = passkey::consume_ceremony(api.pool(), authenticated.account, "step_up", now)
        .await
        .map_err(map_error)?
        .ok_or_else(|| ApiError::conflict("ceremony_missing", "no active step-up ceremony"))?;
    let ceremony: passkey_auth::AuthenticationState = serde_json::from_str(&encoded)
        .map_err(|_| ApiError::internal("stored step-up ceremony is invalid"))?;
    let credentials = passkey::webauthn_credentials(api.pool(), authenticated.account, |id| {
        api.volumes().get(id).cloned()
    })
    .await
    .map_err(map_error)?;
    let asserted = passkey_auth::CredentialId::from_b64url(&body.id)
        .map_err(|_| ApiError::bad_request("invalid_credential", "credential id is malformed"))?;
    let stored = credentials
        .iter()
        .find(|credential| credential.id == asserted)
        .ok_or_else(|| ApiError::not_found("passkey"))?;
    let outcome = webauthn
        .finish_authentication(&ceremony, &body, stored)
        .map_err(|error| {
            ApiError::unprocessable("passkey_verification_failed", error.to_string())
        })?;
    passkey::update_authentication(
        api.pool(),
        authenticated.account,
        &outcome.credential_id.to_b64url(),
        i64::from(outcome.new_counter),
        outcome.backup_state,
        now,
    )
    .await
    .map_err(map_error)?;
    crate::auth::durable::reauthenticate(
        api.pool(),
        session,
        now,
        crate::auth::DEFAULT_SESSION_ROTATION_MS,
    )
    .await
    .map_err(|error| match error {
        crate::auth::durable::DurableAuthError::Store(store) => ApiError::from_store(store),
        crate::auth::durable::DurableAuthError::Auth(_) => {
            ApiError::unauthenticated("the session is no longer available")
        }
    })?;
    let _ = crate::auth::management::record_event(
        api.pool(),
        Some(authenticated.account),
        &authenticated.account.public_id().to_hyphenated(),
        "auth.step_up",
        Some(session.public_id().to_hyphenated().as_str()),
        "success",
        Some("method=passkey"),
    )
    .await;
    Ok(Json(StepUpResult {
        authenticated_at_millis: now.as_millis(),
        user_verified: outcome.user_verified,
    }))
}

const PASSKEY_FLOW_COOKIE: &str = "melodee_passkey_flow";

fn cookie_value(header_value: &str, name: &str) -> Option<String> {
    header_value.split(';').find_map(|part| {
        let (cookie_name, value) = part.trim().split_once('=')?;
        (cookie_name == name).then(|| value.to_owned())
    })
}

fn flow_cookie(token: &str, secure: bool) -> String {
    format!(
        "{PASSKEY_FLOW_COOKIE}={token}; HttpOnly; SameSite=Lax; \
         Path=/api/v1/auth/passkeys/sign-in; Max-Age=300{}",
        if secure { "; Secure" } else { "" }
    )
}

/// `GET /api/v1/auth/passkeys/sign-in/start`
pub async fn sign_in_start(
    State(state): State<AppState>,
    Extension(source): Extension<ClientSource>,
) -> Result<Response, ApiError> {
    let api = state
        .api()
        .ok_or_else(|| ApiError::unavailable("native API is not configured"))?;
    require_admission(api.pool(), crate::auth::budget::PASSKEY_START, &source).await?;
    let webauthn = api
        .webauthn()
        .ok_or_else(|| ApiError::unavailable("WebAuthn is not configured"))?;
    let (challenge, authentication_state) = webauthn.start_authentication(&[]);
    let encoded = serde_json::to_string(&authentication_state)
        .map_err(|error| ApiError::internal(error.to_string()))?;
    let token = crate::auth::SessionToken::generate()
        .map_err(|error| ApiError::internal(error.to_string()))?;
    passkey::store_sign_in_ceremony(
        api.pool(),
        token.expose(),
        &encoded,
        Timestamp::from_millis(system_now_ms()),
        5 * 60 * 1_000,
    )
    .await
    .map_err(map_error)?;
    let challenge =
        serde_json::to_value(challenge).map_err(|error| ApiError::internal(error.to_string()))?;
    let secure = api
        .webauthn_origin()
        .is_some_and(|origin| origin.starts_with("https://"));
    let mut response = Json(challenge).into_response();
    response.headers_mut().insert(
        axum::http::header::SET_COOKIE,
        axum::http::HeaderValue::from_str(&flow_cookie(token.expose(), secure))
            .map_err(|_| ApiError::internal("invalid flow cookie"))?,
    );
    Ok(response)
}

/// `POST /api/v1/auth/passkeys/sign-in/finish`
#[allow(clippy::too_many_lines)] // one ceremony verification and issuance flow
pub async fn sign_in_finish(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<passkey_auth::AuthenticationResponse>,
) -> Result<Response, ApiError> {
    let api = state
        .api()
        .ok_or_else(|| ApiError::unavailable("native API is not configured"))?;
    let webauthn = api
        .webauthn()
        .ok_or_else(|| ApiError::unavailable("WebAuthn is not configured"))?;
    let token = headers
        .get(axum::http::header::COOKIE)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| cookie_value(value, PASSKEY_FLOW_COOKIE))
        .ok_or_else(|| ApiError::unauthenticated("the passkey flow cookie is missing"))?;
    let now = Timestamp::from_millis(system_now_ms());
    let encoded = passkey::consume_sign_in_ceremony(api.pool(), &token, now)
        .await
        .map_err(map_error)?
        .ok_or_else(|| {
            ApiError::conflict("ceremony_missing", "no active passkey sign-in ceremony")
        })?;
    let ceremony: passkey_auth::AuthenticationState = serde_json::from_str(&encoded)
        .map_err(|_| ApiError::internal("stored passkey sign-in ceremony is invalid"))?;
    let (account, stored) = passkey::webauthn_credential_by_id(api.pool(), &body.id, |id| {
        api.volumes().get(id).cloned()
    })
    .await
    .map_err(map_error)?
    .ok_or_else(|| ApiError::not_found("passkey"))?;
    let outcome = webauthn
        .finish_authentication(&ceremony, &body, &stored)
        .map_err(|error| {
            ApiError::unprocessable("passkey_verification_failed", error.to_string())
        })?;
    let asserted_user = body
        .user_handle
        .as_deref()
        .and_then(|value| passkey_auth::CredentialId::from_b64url(value).ok())
        .ok_or_else(|| {
            ApiError::unprocessable("passkey_verification_failed", "user handle is required")
        })?;
    if asserted_user.as_bytes() != account.public_id().as_uuid().as_bytes() {
        return Err(ApiError::unprocessable(
            "passkey_verification_failed",
            "user handle does not match the credential owner",
        ));
    }
    // Counter advancement and the replacement session commit atomically: a
    // failed grant leaves the counter untouched, and a committed grant cannot
    // exist without the counter update that proves this assertion was consumed.
    let mut tx = api
        .pool()
        .begin()
        .await
        .map_err(|error| ApiError::from_store(crate::store::StoreError::Database(error)))?;
    passkey::update_authentication_in_tx(
        &mut tx,
        account,
        &outcome.credential_id.to_b64url(),
        i64::from(outcome.new_counter),
        outcome.backup_state,
        now,
    )
    .await
    .map_err(map_error)?;
    let issued = crate::auth::durable::issue_in_tx(
        &mut tx,
        account,
        "passkey",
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
        Some("method=passkey"),
    )
    .await;
    let browser = super::session_issue::is_browser_request(&headers);
    let secure = super::session_issue::secure_cookies(api.public_base_url());
    let mut response = super::session_issue::session_response(&issued, browser, secure)?;
    super::session_issue::append_cookie(
        &mut response,
        &super::cookies::expired_cookie(
            PASSKEY_FLOW_COOKIE,
            "/api/v1/auth/passkeys/sign-in",
            secure,
        ),
    )?;
    Ok(response)
}
