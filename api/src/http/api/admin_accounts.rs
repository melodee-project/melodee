//! Administrative account lifecycle API (A4).
//!
//! Capability-gated by `admin_accounts`. The surface is intentionally limited to
//! lifecycle metadata: listing, inspection, enable/disable, capability grant and
//! revocation and cross-account session revocation. It never exposes protected
//! objects, token digests, contact addresses or listener state.

use axum::Json;
use axum::body::Bytes;
use axum::extract::{Extension, Path, Query, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use melodee_domain::public_id::kind;
use melodee_domain::reporting::Timestamp;
use serde::{Deserialize, Serialize};

use super::{ApiError, Authenticated, path_id, require_capability, require_recent, system_now_ms};
use crate::artwork::{self, ArtworkError, OwnerKind};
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
    /// Current custom avatar revision, or `null` when the account has none.
    pub avatar_revision: Option<i32>,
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
            avatar_revision: summary.avatar_revision,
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

/// `GET /api/v1/admin/accounts`
pub async fn list(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Query(query): Query<ListQuery>,
) -> Result<Json<AccountPage>, ApiError> {
    let api = require_capability(&state, &authenticated, "admin_accounts").await?;
    let max_limit = super::max_page_size();
    let limit = query.limit.unwrap_or_else(super::default_page_size);
    if limit == 0 || limit > max_limit {
        return Err(ApiError::bad_request(
            "invalid_limit",
            format!("limit must be 1-{max_limit}"),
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
    require_recent(&authenticated)?;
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
    require_recent(&authenticated)?;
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
    notify_capability_change(api.pool(), "granted", &account, &capability).await;
    Ok(StatusCode::NO_CONTENT)
}

/// `DELETE /api/v1/admin/accounts/{account_id}/capabilities/{capability}`
pub async fn revoke_capability(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path((account_id, capability)): Path<(String, String)>,
) -> Result<StatusCode, ApiError> {
    let api = require_capability(&state, &authenticated, "admin_accounts").await?;
    require_recent(&authenticated)?;
    let account = path_id::<kind::Account>(&account_id, "account")?;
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
    notify_capability_change(api.pool(), "revoked", &account, &capability).await;
    Ok(StatusCode::NO_CONTENT)
}

/// Best-effort administrative notification for a capability change.
async fn notify_capability_change(
    pool: &sqlx::PgPool,
    action: &str,
    account: &melodee_domain::public_id::PublicId<kind::Account>,
    capability: &str,
) {
    let summary = format!(
        "Capability {capability} {action} for account {}",
        account.to_hyphenated()
    );
    let dedupe = format!("security:capability:{account}:{capability}:{action}");
    let _ = crate::notify::emit_security(
        pool,
        "security.capability_changed",
        "warning",
        &summary,
        &dedupe,
    )
    .await;
}

/// `DELETE /api/v1/admin/accounts/{account_id}/sessions`
pub async fn revoke_sessions(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(account_id): Path<String>,
) -> Result<Json<RevokedSessionsDto>, ApiError> {
    let api = require_capability(&state, &authenticated, "admin_accounts").await?;
    require_recent(&authenticated)?;
    let account = path_id::<kind::Account>(&account_id, "account")?;
    let revoked = crate::auth::management::revoke_all(
        api.pool(),
        crate::auth::AccountId::from_public(account),
        Timestamp::from_millis(system_now_ms()),
    )
    .await
    .map_err(ApiError::from_store)?;
    if revoked > 0 {
        let summary = format!(
            "All sessions revoked for account {} (administrator action)",
            account.to_hyphenated()
        );
        let dedupe = format!("security:sessions-revoked:{account}");
        let _ = crate::notify::emit_security(
            api.pool(),
            "security.auth_event",
            "critical",
            &summary,
            &dedupe,
        )
        .await;
    }
    Ok(Json(RevokedSessionsDto { revoked }))
}

/// Profile update body.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateProfileBody {
    /// New display name (1-200 characters).
    pub display_name: String,
}

/// `PUT /api/v1/admin/accounts/{account_id}` — edit an account profile.
pub async fn update_profile(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(account_id): Path<String>,
    Json(body): Json<UpdateProfileBody>,
) -> Result<Json<AccountDto>, ApiError> {
    let api = require_capability(&state, &authenticated, "admin_accounts").await?;
    require_recent(&authenticated)?;
    let account = path_id::<kind::Account>(&account_id, "account")?;
    let actor = authenticated.account.public_id().to_hyphenated();
    accounts::update_display_name(api.pool(), account, &body.display_name, &actor)
        .await
        .map_err(|error| match error {
            crate::store::StoreError::InvalidInput(message) => {
                ApiError::bad_request("invalid_display_name", message)
            }
            crate::store::StoreError::AccountExists { .. } => ApiError::conflict(
                "display_name_taken",
                "an active account already uses that display name",
            ),
            crate::store::StoreError::NotFound => ApiError::not_found("account"),
            other => ApiError::from_store(other),
        })?;
    let found = accounts::detail(api.pool(), account)
        .await
        .map_err(ApiError::from_store)?
        .ok_or_else(|| ApiError::not_found("account"))?;
    Ok(Json(AccountDto::from(found)))
}

/// Account avatar metadata.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AccountAvatarDto {
    /// Artwork revision.
    pub revision: i32,
    /// Source width.
    pub width: u32,
    /// Source height.
    pub height: u32,
    /// Stored source media type.
    pub media_type: String,
}

fn avatar_error(error: ArtworkError) -> ApiError {
    match error {
        ArtworkError::Invalid(detail) => ApiError::bad_request("invalid_avatar", detail),
        ArtworkError::NotFound => ApiError::not_found("account"),
        ArtworkError::Store(error) => ApiError::from_store(error),
        ArtworkError::Storage(error) => ApiError::unavailable(format!("storage: {error}")),
        ArtworkError::Process(detail) => ApiError::internal(detail),
    }
}

/// `POST /api/v1/admin/accounts/{account_id}/avatar` — upload a custom avatar.
pub async fn upload_avatar(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(account_id): Path<String>,
    headers: HeaderMap,
    bytes: Bytes,
) -> Result<(StatusCode, Json<AccountAvatarDto>), ApiError> {
    let api = require_capability(&state, &authenticated, "admin_accounts").await?;
    require_recent(&authenticated)?;
    let account = path_id::<kind::Account>(&account_id, "account")?;
    accounts::require_active(api.pool(), account)
        .await
        .map_err(|_| ApiError::not_found("account"))?;
    let max_avatar = api.max_artwork_bytes();
    if bytes.is_empty() || bytes.len() > max_avatar {
        return Err(ApiError::bad_request(
            "invalid_avatar",
            format!("avatar body must be between 1 byte and {max_avatar} bytes"),
        ));
    }
    let media_type = headers
        .get(header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .unwrap_or("")
        .to_owned();
    let prepared =
        tokio::task::spawn_blocking(move || artwork::prepare_avatar(bytes.as_ref(), &media_type))
            .await
            .map_err(|error| ApiError::internal(format!("avatar worker failed: {error}")))?
            .map_err(avatar_error)?;
    let (volume_id, volume) = api
        .volumes()
        .writable()
        .ok_or_else(|| ApiError::unavailable("no writable storage volume is mounted"))?;
    let volume = volume.clone();
    let record = artwork::import(
        api.pool(),
        &volume,
        volume_id,
        OwnerKind::Account,
        account.as_uuid(),
        &prepared,
        "upload",
        artwork::ArtworkRole::Primary,
        Timestamp::from_millis(system_now_ms()),
    )
    .await
    .map_err(avatar_error)?;
    Ok((
        StatusCode::CREATED,
        Json(AccountAvatarDto {
            revision: record.revision,
            width: record.width,
            height: record.height,
            media_type: prepared.media_type,
        }),
    ))
}

/// `GET /api/v1/admin/accounts/{account_id}/avatar` — serve the custom avatar.
pub async fn avatar(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(account_id): Path<String>,
) -> Result<Response, ApiError> {
    let api = require_capability(&state, &authenticated, "admin_accounts").await?;
    let account = path_id::<kind::Account>(&account_id, "account")?;
    let source = artwork::current_source(api.pool(), OwnerKind::Account, account.as_uuid())
        .await
        .map_err(avatar_error)?
        .ok_or_else(|| ApiError::not_found("avatar"))?;
    let volume = api
        .volumes()
        .get(source.volume_id)
        .ok_or_else(|| ApiError::unavailable("avatar storage volume is not mounted"))?;
    let bytes = volume
        .read_object(&source.relative_path)
        .map_err(|error| ApiError::unavailable(format!("avatar bytes: {error}")))?;
    let mut response = (StatusCode::OK, bytes).into_response();
    response.headers_mut().insert(
        header::CONTENT_TYPE,
        header::HeaderValue::from_str(&source.media_type)
            .unwrap_or_else(|_| header::HeaderValue::from_static("application/octet-stream")),
    );
    response.headers_mut().insert(
        header::CACHE_CONTROL,
        header::HeaderValue::from_static("private, max-age=60"),
    );
    Ok(response)
}

/// `DELETE /api/v1/admin/accounts/{account_id}/avatar` — remove a custom avatar.
pub async fn delete_avatar(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(account_id): Path<String>,
) -> Result<StatusCode, ApiError> {
    let api = require_capability(&state, &authenticated, "admin_accounts").await?;
    require_recent(&authenticated)?;
    let account = path_id::<kind::Account>(&account_id, "account")?;
    accounts::require_active(api.pool(), account)
        .await
        .map_err(|_| ApiError::not_found("account"))?;
    let paths = artwork::delete_owner(api.pool(), OwnerKind::Account, account.as_uuid())
        .await
        .map_err(avatar_error)?;
    if paths.is_empty() {
        return Err(ApiError::not_found("avatar"));
    }
    // File removal follows the committed row deletion. A shared content-addressed
    // object is retained, and a missing volume leaves unreferenced bytes for later
    // cleanup rather than failing the catalog operation.
    for (volume_id, relative_path) in paths {
        if artwork::path_referenced_any(api.pool(), volume_id, &relative_path)
            .await
            .map_err(avatar_error)?
        {
            continue;
        }
        if let Some(volume) = api.volumes().get(volume_id)
            && let Err(error) = volume.remove_object(&relative_path)
        {
            tracing::warn!(%error, volume_id, path = %relative_path, "avatar file cleanup failed");
        }
    }
    Ok(StatusCode::NO_CONTENT)
}
