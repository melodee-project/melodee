//! Installation bootstrap and public authentication capability discovery (A5).
//!
//! Completion consumes a console-issued one-time challenge and returns exactly
//! one ordinary interactive session; it creates no permanent privileged endpoint.
//! The public capability document lets a separately deployed Auth UI decide which
//! sign-in methods to offer without probing private routes.

use axum::Json;
use axum::extract::{Extension, State};
use axum::http::HeaderMap;
use axum::response::Response;
use melodee_domain::reporting::Timestamp;
use serde::{Deserialize, Serialize};

use super::{ApiError, ClientSource, require_admission, system_now_ms};
use crate::auth::{durable, management};
use crate::http::AppState;
use crate::store::bootstrap::{self, BootstrapError, BootstrapState};

/// Bootstrap completion body.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CompleteBody {
    /// One-time challenge printed by `melodee-api bootstrap`.
    pub code: String,
}

/// Passkey capability.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PasskeyCapability {
    /// Whether WebAuthn ceremonies are configured.
    pub enabled: bool,
    /// Relying-party id browsers must be served from.
    pub rp_id: Option<String>,
    /// Expected browser origin.
    pub origin: Option<String>,
    /// Whether a writable Storage Volume can hold protected credential objects.
    pub protected_storage_writable: bool,
}

/// Method capability.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct MethodCapability {
    /// Enabled.
    pub enabled: bool,
}

/// Google capability.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct GoogleCapability {
    /// Enabled.
    pub enabled: bool,
    /// Whether a browser return URL is configured for the authorization-code flow.
    pub browser_return_url: Option<String>,
}

/// Public authentication capability document.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AuthCapabilitiesDto {
    /// Magic-link sign-in requires a configured delivery.
    pub magic_link: MethodCapability,
    /// Account recovery uses the same delivery.
    pub recovery: MethodCapability,
    /// Passkey configuration and storage prerequisite.
    pub passkey: PasskeyCapability,
    /// Google identity.
    pub google: GoogleCapability,
    /// Browser sessions are delivered as `HttpOnly` cookies with CSRF protection.
    pub browser_sessions: bool,
    /// Installation bootstrap state.
    pub bootstrap: &'static str,
}

/// `GET /api/v1/auth/capabilities`
pub async fn capabilities(
    State(state): State<AppState>,
) -> Result<Json<AuthCapabilitiesDto>, ApiError> {
    let api = state
        .api()
        .ok_or_else(|| ApiError::unavailable("native API is not configured"))?;
    let bootstrap = match bootstrap::state(api.pool()).await {
        Ok(BootstrapState::Pending) => "pending",
        Ok(BootstrapState::Complete) => "complete",
        Ok(BootstrapState::Uninitialized) => "uninitialized",
        Err(error) => {
            tracing::warn!(reason = error.reason_code(), "bootstrap state unavailable");
            "unknown"
        }
    };
    let magic_link = api.magic_link_delivery().is_some();
    Ok(Json(AuthCapabilitiesDto {
        magic_link: MethodCapability {
            enabled: magic_link,
        },
        recovery: MethodCapability {
            enabled: magic_link,
        },
        passkey: PasskeyCapability {
            enabled: api.webauthn().is_some(),
            rp_id: api.webauthn_rp_id().map(ToOwned::to_owned),
            origin: api.webauthn_origin().map(ToOwned::to_owned),
            protected_storage_writable: api.volumes().writable().is_some(),
        },
        google: GoogleCapability {
            enabled: api.google().is_some(),
            browser_return_url: api.browser_return_url().map(ToOwned::to_owned),
        },
        browser_sessions: true,
        bootstrap,
    }))
}

/// `POST /api/v1/auth/bootstrap`
pub async fn complete(
    State(state): State<AppState>,
    Extension(source): Extension<ClientSource>,
    headers: HeaderMap,
    Json(body): Json<CompleteBody>,
) -> Result<Response, ApiError> {
    let api = state
        .api()
        .ok_or_else(|| ApiError::unavailable("native API is not configured"))?;
    require_admission(api.pool(), crate::auth::budget::BOOTSTRAP, &source).await?;
    let now = Timestamp::from_millis(system_now_ms());
    let account_public = bootstrap::complete(api.pool(), &body.code, now)
        .await
        .map_err(|error| match error {
            BootstrapError::InvalidChallenge => {
                ApiError::unauthenticated("the bootstrap challenge is not valid")
            }
            BootstrapError::AlreadyComplete => ApiError::conflict(
                "bootstrap_complete",
                "the installation is already bootstrapped",
            ),
            BootstrapError::Unavailable => {
                ApiError::unavailable("the bootstrap account is unavailable")
            }
            BootstrapError::Store(store) => ApiError::from_store(store),
        })?;
    let account = crate::auth::AccountId::from_public(account_public);
    let issued = durable::issue(
        api.pool(),
        account,
        "bootstrap",
        now,
        crate::auth::DEFAULT_SESSION_ROTATION_MS,
        crate::auth::DEFAULT_SESSION_ABSOLUTE_MS,
    )
    .await
    .map_err(|error| match error {
        durable::DurableAuthError::Store(store) => ApiError::from_store(store),
        durable::DurableAuthError::Auth(_) => {
            ApiError::unauthenticated("the bootstrap account is unavailable")
        }
    })?;
    let _ = management::record_event(
        api.pool(),
        Some(account),
        &account.public_id().to_hyphenated(),
        "auth.bootstrap",
        None,
        "success",
        Some("installation"),
    )
    .await;
    let secure = super::session_issue::secure_cookies(api.public_base_url());
    super::session_issue::session_response(
        &issued,
        super::session_issue::is_browser_request(&headers),
        secure,
    )
}
