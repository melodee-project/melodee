//! Supported account provisioning (PROD-01).
//!
//! An authorized administrator creates an additional account with an explicit
//! initial capability set and receives a one-time enrollment token exactly once.
//! The recipient accepts the token through the public enrollment endpoint, which
//! consumes it and returns one ordinary interactive session; the recipient then
//! enrolls a passkey or verified contact with the existing sign-in methods. No
//! shared password exists in transit, in logs or in the database.
//!
//! All administrative calls are capability-gated by `admin_accounts`, require a
//! recent interactive authentication, and are audit-recorded. The public accept
//! call is deliberately identical for unknown, expired, consumed and cancelled
//! tokens.

use axum::Json;
use axum::extract::{Extension, Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use melodee_domain::reporting::Timestamp;
use serde::{Deserialize, Serialize};

use super::{
    ApiError, Authenticated, ClientSource, ListResponse, require_admission, require_capability,
    require_recent, system_now_ms,
};
use crate::auth::{AccountId, durable};
use crate::http::AppState;
use crate::store::invitations::{self, InvitationError};

/// One invitation projection.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct InvitationDto {
    /// Invitation public id.
    pub id: String,
    /// Provisioned account public id.
    pub account_id: String,
    /// Provisioned display name.
    pub display_name: String,
    /// Account status.
    pub account_status: String,
    /// Initial capability grants.
    pub capabilities: Vec<String>,
    /// Inviting administrator actor.
    pub invited_by: String,
    /// Creation epoch milliseconds.
    pub created_at_millis: i64,
    /// Expiry epoch milliseconds.
    pub expires_at_millis: i64,
    /// `pending`, `expired`, `consumed` or `cancelled`.
    pub status: String,
    /// Whether the account has a verified sign-in method.
    pub sign_in_ready: bool,
}

impl From<invitations::InvitationRow> for InvitationDto {
    fn from(row: invitations::InvitationRow) -> Self {
        Self {
            id: row.public_id.to_hyphenated(),
            account_id: row.account_id.to_hyphenated(),
            display_name: row.display_name,
            account_status: row.account_status,
            capabilities: row.capabilities,
            invited_by: row.invited_by,
            created_at_millis: row.created_at_ms,
            expires_at_millis: row.expires_at_ms,
            status: row.status.to_owned(),
            sign_in_ready: row.sign_in_ready,
        }
    }
}

/// A created invitation including the one-time enrollment token.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CreatedInvitationDto {
    /// Invitation projection.
    #[serde(flatten)]
    pub invitation: InvitationDto,
    /// One-time enrollment token. Returned exactly once and never stored.
    pub enrollment_token: String,
    /// Same-origin Auth UI enrollment path for the recipient.
    pub enrollment_path: String,
}

/// Create invitation body.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateInvitationBody {
    /// New account display name.
    pub display_name: String,
    /// Initial capability grants; empty for a listener.
    #[serde(default)]
    pub capabilities: Vec<String>,
    /// Invitation lifetime in hours (1-720, default 168).
    pub expires_in_hours: Option<u32>,
}

/// Replacement invitation body.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReissueInvitationBody {
    /// Invitation lifetime in hours (1-720, default 168).
    pub expires_in_hours: Option<u32>,
}

/// Invitation list query.
#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct InvitationListQuery {
    /// Page size (1-100, default 25).
    pub limit: Option<u32>,
    /// Opaque cursor (invitation public id).
    pub cursor: Option<String>,
}

/// Accept invitation body.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AcceptInvitationBody {
    /// One-time enrollment token.
    pub token: String,
}

const CAPABILITY: &str = "admin_accounts";
const DEFAULT_TTL_HOURS: u32 = 168;
const MAX_TTL_HOURS: u32 = 720;

/// `POST /api/v1/admin/accounts/invitations`
pub async fn create_invitation(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Json(body): Json<CreateInvitationBody>,
) -> Result<(StatusCode, Json<CreatedInvitationDto>), ApiError> {
    let api = require_capability(&state, &authenticated, CAPABILITY).await?;
    require_recent(&authenticated)?;
    let hours = body.expires_in_hours.unwrap_or(DEFAULT_TTL_HOURS);
    if hours == 0 || hours > MAX_TTL_HOURS {
        return Err(ApiError::bad_request(
            "invalid_expiry",
            format!("expiresInHours must be between 1 and {MAX_TTL_HOURS}"),
        ));
    }
    let ttl_ms = u64::from(hours) * 60 * 60 * 1_000;
    let created = invitations::create(
        api.pool(),
        &body.display_name,
        &body.capabilities,
        &authenticated.account_public(),
        Timestamp::from_millis(system_now_ms()),
        ttl_ms,
    )
    .await
    .map_err(ApiError::from_store)?;
    let invitation = InvitationDto::from(created.invitation);
    Ok((
        StatusCode::CREATED,
        Json(CreatedInvitationDto {
            enrollment_path: format!("/auth/invite?token={}", created.token),
            invitation,
            enrollment_token: created.token,
        }),
    ))
}

/// `POST /api/v1/admin/accounts/{account_id}/invitations`
///
/// Issues a replacement one-time enrollment token for an account that was
/// provisioned but never enrolled a sign-in method. The account, its profile
/// and its capability grants are unchanged; only the enrollment secret is
/// replaced.
pub async fn reissue_invitation(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(account_id): Path<String>,
    Json(body): Json<ReissueInvitationBody>,
) -> Result<(StatusCode, Json<CreatedInvitationDto>), ApiError> {
    let api = require_capability(&state, &authenticated, CAPABILITY).await?;
    require_recent(&authenticated)?;
    let hours = body.expires_in_hours.unwrap_or(DEFAULT_TTL_HOURS);
    if hours == 0 || hours > MAX_TTL_HOURS {
        return Err(ApiError::bad_request(
            "invalid_expiry",
            format!("expiresInHours must be between 1 and {MAX_TTL_HOURS}"),
        ));
    }
    let ttl_ms = u64::from(hours) * 60 * 60 * 1_000;
    let account =
        super::path_id::<melodee_domain::public_id::kind::Account>(&account_id, "account")?;
    let created = invitations::reissue(
        api.pool(),
        account,
        &authenticated.account_public(),
        Timestamp::from_millis(system_now_ms()),
        ttl_ms,
    )
    .await
    .map_err(|error| match error {
        invitations::ReissueError::UnknownAccount => ApiError::not_found("account"),
        invitations::ReissueError::AlreadyEnrolled => ApiError::conflict(
            "sign_in_path_exists",
            "the account already has a verified contact, passkey or linked identity; \
             use account recovery or the recipient's existing sign-in method",
        ),
        invitations::ReissueError::NotActive => ApiError::conflict(
            "account_not_active",
            "the account is not active; enable it before issuing an invitation",
        ),
        invitations::ReissueError::Store(error) => ApiError::from_store(error),
    })?;
    Ok((
        StatusCode::CREATED,
        Json(CreatedInvitationDto {
            enrollment_path: format!("/auth/invite?token={}", created.token),
            invitation: InvitationDto::from(created.invitation),
            enrollment_token: created.token,
        }),
    ))
}

/// `GET /api/v1/admin/accounts/invitations`
pub async fn list_invitations(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Query(query): Query<InvitationListQuery>,
) -> Result<Json<ListResponse<InvitationDto>>, ApiError> {
    let api = require_capability(&state, &authenticated, CAPABILITY).await?;
    let max_limit = super::max_page_size();
    let limit = query.limit.unwrap_or_else(super::default_page_size);
    if limit == 0 || limit > max_limit {
        return Err(ApiError::bad_request(
            "invalid_page",
            format!("limit must be between 1 and {max_limit}"),
        ));
    }
    let after = query
        .cursor
        .as_deref()
        .map(|value| super::path_id::<melodee_domain::public_id::kind::Account>(value, "cursor"))
        .transpose()?;
    let mut rows = invitations::list(
        api.pool(),
        i64::from(limit) + 1,
        after,
        Timestamp::from_millis(system_now_ms()),
    )
    .await
    .map_err(ApiError::from_store)?;
    let next_cursor = if u32::try_from(rows.len()).unwrap_or(0) > limit {
        rows.truncate(limit as usize);
        rows.last().map(|row| row.public_id.to_hyphenated())
    } else {
        None
    };
    Ok(Json(ListResponse {
        items: rows.into_iter().map(InvitationDto::from).collect(),
        next_cursor,
    }))
}

/// `DELETE /api/v1/admin/accounts/invitations/{invitation_id}`
pub async fn cancel_invitation(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(invitation_id): Path<String>,
) -> Result<StatusCode, ApiError> {
    let api = require_capability(&state, &authenticated, CAPABILITY).await?;
    require_recent(&authenticated)?;
    let id =
        super::path_id::<melodee_domain::public_id::kind::Account>(&invitation_id, "invitation")?;
    let cancelled = invitations::cancel(api.pool(), id, &authenticated.account_public())
        .await
        .map_err(ApiError::from_store)?;
    if !cancelled {
        return Err(ApiError::not_found("invitation"));
    }
    Ok(StatusCode::NO_CONTENT)
}

/// `POST /api/v1/auth/invitations/accept`
pub async fn accept_invitation(
    State(state): State<AppState>,
    Extension(source): Extension<ClientSource>,
    headers: HeaderMap,
    Json(body): Json<AcceptInvitationBody>,
) -> Result<Response, ApiError> {
    let api = state
        .api()
        .ok_or_else(|| ApiError::unavailable("native API is not configured"))?;
    require_admission(api.pool(), crate::auth::budget::INVITATION_ACCEPT, &source).await?;
    let now = Timestamp::from_millis(system_now_ms());
    // Enrollment-token consumption and the initial session commit together; a
    // failed grant rolls consumption back and a committed grant is unique.
    let mut tx = api
        .pool()
        .begin()
        .await
        .map_err(|error| ApiError::from_store(crate::store::StoreError::Database(error)))?;
    let account = invitations::consume_in_tx(&mut tx, &body.token, now)
        .await
        .map_err(|error| match error {
            InvitationError::Invalid => {
                ApiError::unauthenticated("the enrollment token is not valid")
            }
            InvitationError::AccountUnavailable => {
                ApiError::unauthenticated("the provisioned account is unavailable")
            }
            InvitationError::Store => ApiError::unavailable("account provisioning is unavailable"),
        })?;
    let issued = durable::issue_in_tx(
        &mut tx,
        AccountId::from_public(account),
        "invitation",
        now,
        crate::auth::DEFAULT_SESSION_ROTATION_MS,
        crate::auth::DEFAULT_SESSION_ABSOLUTE_MS,
    )
    .await
    .map_err(|error| match error {
        durable::DurableAuthError::Store(store) => ApiError::from_store(store),
        durable::DurableAuthError::Auth(_) => {
            ApiError::unauthenticated("the provisioned account is unavailable")
        }
    })?;
    tx.commit()
        .await
        .map_err(|error| ApiError::from_store(crate::store::StoreError::Database(error)))?;
    let _ = crate::auth::management::record_event(
        api.pool(),
        Some(AccountId::from_public(account)),
        &account.to_hyphenated(),
        "auth.login",
        None,
        "success",
        Some("method=invitation"),
    )
    .await;
    super::session_issue::session_response(
        &issued,
        super::session_issue::is_browser_request(&headers),
        super::session_issue::secure_cookies(api.public_base_url()),
    )
}
