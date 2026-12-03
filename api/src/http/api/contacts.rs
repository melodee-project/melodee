//! Account contact enrollment and verification (S3-01).

use axum::Json;
use axum::extract::{Extension, Path, State};
use axum::http::StatusCode;
use melodee_domain::public_id::kind;
use melodee_domain::reporting::Timestamp;
use serde::{Deserialize, Serialize};

use super::{ApiError, Authenticated, path_id, require_recent, system_now_ms};
use crate::auth::AccountId;
use crate::auth::magic_link::{self, MagicLinkPolicy, MagicLinkPurpose, RetireError};
use crate::http::AppState;

/// Enroll body.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EnrollBody {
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

/// Contact DTO.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ContactDto {
    /// Public id.
    pub id: String,
    /// Normalized email.
    pub email: String,
    /// Verified.
    pub verified: bool,
}

/// Verify body.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VerifyBody {
    /// Raw verification token.
    pub token: String,
}

/// `POST /api/v1/auth/contacts`
pub async fn enroll(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Json(body): Json<EnrollBody>,
) -> Result<(StatusCode, Json<AcceptedDto>), ApiError> {
    require_recent(&authenticated)?;
    let api = state
        .api()
        .ok_or_else(|| ApiError::unavailable("native API is not configured"))?;
    let delivery = api
        .magic_link_delivery()
        .ok_or_else(|| ApiError::unavailable("email delivery is not configured"))?;
    let now = Timestamp::from_millis(system_now_ms());
    let policy = MagicLinkPolicy::reference();
    match magic_link::request_contact_verification(
        api.pool(),
        AccountId::from_public(authenticated.account.public_id()),
        &body.email,
        &policy,
        now,
    )
    .await
    {
        Ok(Some((email, token, expires))) => {
            if let Err(error) =
                delivery(email, token, MagicLinkPurpose::VerifyContact, expires).await
            {
                tracing::warn!(%error, "contact-verification delivery failed");
            }
        }
        Ok(None) => {}
        Err(magic_link::MagicLinkError::Invalid(detail)) => {
            return Err(ApiError::conflict("contact_unavailable", detail));
        }
        Err(magic_link::MagicLinkError::Store(store)) => {
            return Err(ApiError::from_store(store));
        }
        Err(error) => {
            tracing::warn!(
                reason = error.reason_code(),
                "contact verification declined"
            );
        }
    }
    Ok((
        StatusCode::ACCEPTED,
        Json(AcceptedDto {
            status: "accepted".to_owned(),
        }),
    ))
}

/// `GET /api/v1/auth/contacts`
pub async fn list(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
) -> Result<Json<Vec<ContactDto>>, ApiError> {
    if authenticated.automation_scopes.is_some() {
        return Err(ApiError::forbidden(
            "an interactive session is required to list contacts",
        ));
    }
    let api = state
        .api()
        .ok_or_else(|| ApiError::unavailable("native API is not configured"))?;
    let contacts = magic_link::contacts(
        api.pool(),
        AccountId::from_public(authenticated.account.public_id()),
    )
    .await
    .map_err(map_error)?;
    Ok(Json(
        contacts
            .into_iter()
            .map(|contact| ContactDto {
                id: contact.public_id.to_hyphenated(),
                email: contact.email,
                verified: contact.verified,
            })
            .collect(),
    ))
}

/// `DELETE /api/v1/auth/contacts/{contact_id}`
///
/// Retires one of the caller's own contacts. Requires a recent interactive
/// authentication and refuses to remove the last usable sign-in/recovery path.
/// Pending one-time links for the retired contact are invalidated in the same
/// transaction. Another account's contact is indistinguishable from an unknown
/// id (`404`).
pub async fn retire(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(contact_id): Path<String>,
) -> Result<StatusCode, ApiError> {
    if authenticated.automation_scopes.is_some() || authenticated.session_id.is_none() {
        return Err(ApiError::forbidden(
            "an interactive session is required to manage contacts",
        ));
    }
    require_recent(&authenticated)?;
    let api = state
        .api()
        .ok_or_else(|| ApiError::unavailable("native API is not configured"))?;
    let id = path_id::<kind::Account>(&contact_id, "contact")?;
    magic_link::retire_contact(
        api.pool(),
        AccountId::from_public(authenticated.account.public_id()),
        id,
        Timestamp::from_millis(system_now_ms()),
    )
    .await
    .map_err(map_retire_error)?;
    Ok(StatusCode::NO_CONTENT)
}

fn map_retire_error(error: RetireError) -> ApiError {
    match error {
        RetireError::Store(store) => ApiError::from_store(store),
        RetireError::NotFound => ApiError::not_found("contact"),
        RetireError::LastUsablePath => ApiError::conflict(
            "last_usable_path",
            "retiring this contact would remove the last usable sign-in path",
        ),
    }
}

/// `POST /api/v1/auth/contacts/verify`
pub async fn verify(
    State(state): State<AppState>,
    Json(body): Json<VerifyBody>,
) -> Result<StatusCode, ApiError> {
    let api = state
        .api()
        .ok_or_else(|| ApiError::unavailable("native API is not configured"))?;
    magic_link::confirm_contact_verification(
        api.pool(),
        &body.token,
        Timestamp::from_millis(system_now_ms()),
    )
    .await
    .map_err(map_error)?;
    Ok(StatusCode::NO_CONTENT)
}

fn map_error(error: magic_link::MagicLinkError) -> ApiError {
    match error {
        magic_link::MagicLinkError::Store(store) => ApiError::from_store(store),
        magic_link::MagicLinkError::Invalid(detail) => {
            ApiError::conflict("contact_unavailable", detail)
        }
        magic_link::MagicLinkError::Unauthorized | magic_link::MagicLinkError::RateLimited => {
            ApiError::unauthenticated("the verification link is not valid")
        }
    }
}
