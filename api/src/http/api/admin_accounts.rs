//! Administrative account lifecycle API (A4).
//!
//! Capability-gated by `admin_accounts`. The surface is intentionally limited to
//! lifecycle metadata: listing, inspection, enable/disable, capability grant and
//! revocation and cross-account session revocation. It never exposes protected
//! objects, token digests, contact addresses or listener state.

use axum::Json;
use axum::extract::{Extension, Path, Query, State};
use axum::http::StatusCode;
use melodee_domain::public_id::kind;
use melodee_domain::reporting::Timestamp;
use serde::{Deserialize, Serialize};

use super::{ApiError, Authenticated, path_id, require_capability, system_now_ms};
use crate::http::AppState;
use crate::store::accounts::{self, AccountSummary};
use crate::store::operations;

/// Account DTO.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AccountDto {
    /// Public id.
    pub id: String,
    /// Display name.
    pub display_name: String,
    /// `active` or `disabled`.
    pub status: String,
    /// Creation epoch milliseconds.
    pub created_at_millis: i64,
    /// Unexpired session families.
    pub active_sessions: i64,
    /// Verified contacts.
    pub verified_contacts: i64,
    /// Active passkeys.
    pub passkeys: i64,
    /// Active capabilities.
    pub capabilities: Vec<String>,
}

impl From<AccountSummary> for AccountDto {
    fn from(summary: AccountSummary) -> Self {
        Self {
            id: summary.public_id.to_hyphenated(),
            display_name: summary.display_name,
            status: summary.status,
            created_at_millis: summary.created_at_ms,
            active_sessions: summary.active_sessions,
            verified_contacts: summary.verified_contacts,
            passkeys: summary.passkeys,
            capabilities: summary.capabilities,
        }
    }
}

/// Account page.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AccountPage {
    /// Accounts.
    pub items: Vec<AccountDto>,
    /// Opaque cursor for the next page.
    pub next_cursor: Option<String>,
}

/// List query.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ListQuery {
    /// Display-name substring.
    pub q: Option<String>,
    /// Page size.
    pub limit: Option<u32>,
    /// Opaque cursor.
    pub cursor: Option<String>,
}

/// Status body.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StatusBody {
    /// `active` or `disabled`.
    pub status: String,
}

/// Revocation result.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RevokedSessionsDto {
    /// Families revoked.
    pub revoked: u64,
}

const DEFAULT_LIMIT: u32 = 25;
const MAX_LIMIT: u32 = 100;

/// `GET /api/v1/admin/accounts`
pub async fn list(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Query(query): Query<ListQuery>,
) -> Result<Json<AccountPage>, ApiError> {
    let api = require_capability(&state, &authenticated, "admin_accounts").await?;
    let limit = query.limit.unwrap_or(DEFAULT_LIMIT);
    if limit == 0 || limit > MAX_LIMIT {
        return Err(ApiError::bad_request(
            "invalid_limit",
            format!("limit must be 1-{MAX_LIMIT}"),
        ));
    }
    if query
        .q
        .as_ref()
        .is_some_and(|value| value.chars().count() > 100)
    {
        return Err(ApiError::bad_request(
            "invalid_query",
            "q must be at most 100 characters",
        ));
    }
    let after = match query.cursor.as_deref() {
        None => None,
        Some(value) => Some(path_id::<kind::Account>(value, "cursor")?),
    };
    let mut items: Vec<AccountSummary> =
        accounts::list(api.pool(), query.q.as_deref(), limit + 1, after)
            .await
            .map_err(ApiError::from_store)?;
    let next_cursor = if u32::try_from(items.len()).unwrap_or(0) > limit {
        items.truncate(limit as usize);
        items.last().map(|item| item.public_id.to_hyphenated())
    } else {
        None
    };
    Ok(Json(AccountPage {
        items: items.into_iter().map(AccountDto::from).collect(),
        next_cursor,
    }))
}

/// `GET /api/v1/admin/accounts/{account_id}`
pub async fn detail(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(account_id): Path<String>,
) -> Result<Json<AccountDto>, ApiError> {
    let api = require_capability(&state, &authenticated, "admin_accounts").await?;
    let account = path_id::<kind::Account>(&account_id, "account")?;
    let found = accounts::detail(api.pool(), account)
        .await
        .map_err(ApiError::from_store)?
        .ok_or_else(|| ApiError::not_found("account"))?;
    Ok(Json(AccountDto::from(found)))
}

/// `PUT /api/v1/admin/accounts/{account_id}/status`
pub async fn set_status(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(account_id): Path<String>,
    Json(body): Json<StatusBody>,
) -> Result<Json<AccountDto>, ApiError> {
    let api = require_capability(&state, &authenticated, "admin_accounts").await?;
    let account = path_id::<kind::Account>(&account_id, "account")?;
    if account == authenticated.account.public_id() {
        return Err(ApiError::conflict(
            "cannot_change_own_status",
            "administrators cannot change their own account status",
        ));
    }
    let actor = authenticated.account.public_id().to_hyphenated();
    accounts::set_status(api.pool(), account, &body.status, &actor)
        .await
        .map_err(|error| match error {
            crate::store::StoreError::NotFound => ApiError::not_found("account"),
            crate::store::StoreError::InvalidInput(message) => {
                ApiError::bad_request("invalid_status", message)
            }
            other => ApiError::from_store(other),
        })?;
    if body.status == "disabled" {
        crate::auth::management::revoke_all(
            api.pool(),
            crate::auth::AccountId::from_public(account),
            Timestamp::from_millis(system_now_ms()),
        )
        .await
        .map_err(ApiError::from_store)?;
    }
    let found = accounts::detail(api.pool(), account)
        .await
        .map_err(ApiError::from_store)?
        .ok_or_else(|| ApiError::not_found("account"))?;
    Ok(Json(AccountDto::from(found)))
}

/// `PUT /api/v1/admin/accounts/{account_id}/capabilities/{capability}`
pub async fn grant_capability(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path((account_id, capability)): Path<(String, String)>,
) -> Result<StatusCode, ApiError> {
    let api = require_capability(&state, &authenticated, "admin_accounts").await?;
    let account = path_id::<kind::Account>(&account_id, "account")?;
    accounts::require_active(api.pool(), account)
        .await
        .map_err(|_| ApiError::not_found("account"))?;
    let actor = authenticated.account.public_id().to_hyphenated();
    operations::grant_capability(api.pool(), account, &capability, &actor)
        .await
        .map_err(|error| match error {
            crate::store::StoreError::InvalidInput(message) => {
                ApiError::bad_request("invalid_capability", message)
            }
            crate::store::StoreError::NotFound => ApiError::not_found("account"),
            other => ApiError::from_store(other),
        })?;
    Ok(StatusCode::NO_CONTENT)
}

/// `DELETE /api/v1/admin/accounts/{account_id}/capabilities/{capability}`
pub async fn revoke_capability(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path((account_id, capability)): Path<(String, String)>,
) -> Result<StatusCode, ApiError> {
    let api = require_capability(&state, &authenticated, "admin_accounts").await?;
    let account = path_id::<kind::Account>(&account_id, "account")?;
    if capability == "admin_accounts"
        && accounts::count_with_capability(api.pool(), &capability).await? <= 1
    {
        return Err(ApiError::conflict(
            "last_account_administrator",
            "revoking the last administrative capability grant would remove account administration",
        ));
    }
    let actor = authenticated.account.public_id().to_hyphenated();
    let revoked = operations::revoke_capability(api.pool(), account, &capability, &actor)
        .await
        .map_err(|error| match error {
            crate::store::StoreError::InvalidInput(message) => {
                ApiError::bad_request("invalid_capability", message)
            }
            other => ApiError::from_store(other),
        })?;
    if !revoked {
        return Err(ApiError::not_found("capability"));
    }
    Ok(StatusCode::NO_CONTENT)
}

/// `DELETE /api/v1/admin/accounts/{account_id}/sessions`
pub async fn revoke_sessions(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(account_id): Path<String>,
) -> Result<Json<RevokedSessionsDto>, ApiError> {
    let api = require_capability(&state, &authenticated, "admin_accounts").await?;
    let account = path_id::<kind::Account>(&account_id, "account")?;
    let revoked = crate::auth::management::revoke_all(
        api.pool(),
        crate::auth::AccountId::from_public(account),
        Timestamp::from_millis(system_now_ms()),
    )
    .await
    .map_err(ApiError::from_store)?;
    Ok(Json(RevokedSessionsDto { revoked }))
}
