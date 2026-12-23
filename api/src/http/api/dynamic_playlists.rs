//! Dynamic playlist definition DTOs and catalog-administration endpoints.
//!
//! Every route uses the shared application service; handlers only translate the
//! HTTP contract and never reimplement authorization or MQL.

use axum::Json;
use axum::extract::{Extension, Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use melodee_domain::public_id::kind;
use melodee_domain::reporting::Timestamp;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use sqlx::types::Uuid;

use super::{ApiError, Authenticated, default_page_size, max_page_size, path_id, system_now_ms};
use crate::http::AppState;
use crate::playlist::authorization::{Actor, DefinitionPermissions, ResolvedDefinition};
use crate::playlist::definition::{self as definition_service, DefinitionInput};
use crate::playlist::evaluation::{self as evaluation_service, SessionError};
use crate::store::playlists::{
    self, DefinitionFilter, DefinitionSort, DefinitionView, ManagementScope, PlaylistSummary,
    ResultOrder, ResultPolicy, Visibility,
};

/// Result policy DTO.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ResultPolicyDto {
    /// Allowed order name.
    pub order: String,
    /// Whole-evaluation cap.
    pub max_tracks: i32,
}

/// Server-derived resource permissions DTO.
#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
#[allow(clippy::struct_excessive_bools)]
pub struct PlaylistPermissionsDto {
    /// Edit metadata/query.
    pub can_edit: bool,
    /// Retire.
    pub can_delete: bool,
    /// Change active state.
    pub can_activate: bool,
    /// Begin an evaluation.
    pub can_evaluate: bool,
    /// Preview an unsaved/inactive draft.
    pub can_preview_draft: bool,
    /// Export the portable definition.
    pub can_export_definition: bool,
    /// Export a snapshot of the caller's own evaluation.
    pub can_export_snapshot: bool,
    /// Copy into a new identity.
    pub can_copy: bool,
    /// Manage cover artwork.
    pub can_manage_artwork: bool,
}

impl From<DefinitionPermissions> for PlaylistPermissionsDto {
    fn from(value: DefinitionPermissions) -> Self {
        Self {
            can_edit: value.can_edit,
            can_delete: value.can_delete,
            can_activate: value.can_activate,
            can_evaluate: value.can_evaluate,
            can_preview_draft: value.can_preview_draft,
            can_export_definition: value.can_export_definition,
            can_export_snapshot: value.can_export_snapshot,
            can_copy: value.can_copy,
            can_manage_artwork: value.can_manage_artwork,
        }
    }
}

/// Definition metadata DTO.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DefinitionMetadataDto {
    /// Public id.
    pub id: String,
    /// Owner (creation attribution) public id.
    pub owner_id: String,
    /// `personal` or `catalog`.
    pub management_scope: &'static str,
    /// Title.
    pub title: String,
    /// Description.
    pub description: Option<String>,
    /// Dynamic kind.
    pub kind: &'static str,
    /// Visibility.
    pub visibility: &'static str,
    /// Lifecycle state.
    pub is_active: bool,
    /// MQL version.
    pub mql_version: &'static str,
    /// MQL source.
    pub mql_query: Option<String>,
    /// Explicit policy; `null` only for a legacy definition.
    pub result_policy: Option<ResultPolicyDto>,
    /// Revision.
    pub revision: i64,
    /// Last update epoch milliseconds.
    pub updated_at_millis: i64,
    /// Current artwork URL.
    pub artwork_url: Option<String>,
    /// Server-derived permissions.
    pub permissions: PlaylistPermissionsDto,
}

impl DefinitionMetadataDto {
    /// Build from a summary plus permissions.
    #[must_use]
    pub fn from_summary(summary: &PlaylistSummary, permissions: DefinitionPermissions) -> Self {
        Self {
            id: summary.public_id.to_hyphenated(),
            owner_id: summary.owner.to_hyphenated(),
            management_scope: summary.management_scope.as_str(),
            title: summary.title.clone(),
            description: summary.description.clone(),
            kind: summary.kind.as_str(),
            visibility: summary.visibility.as_str(),
            is_active: summary.is_active,
            mql_version: "mql/1",
            mql_query: summary.mql_query.clone(),
            result_policy: summary.result_policy.map(|policy| ResultPolicyDto {
                order: policy.order.as_str().to_owned(),
                max_tracks: policy.max_tracks,
            }),
            revision: summary.revision,
            updated_at_millis: summary.updated_at_ms,
            artwork_url: summary.artwork.map(|(id, revision)| {
                format!("/api/v1/artworks/{}/{revision}/500", id.to_hyphenated())
            }),
            permissions: permissions.into(),
        }
    }

    /// Build from a resolved definition.
    #[must_use]
    pub fn from_resolved(resolved: &ResolvedDefinition) -> Self {
        Self::from_summary(&resolved.summary, resolved.permissions)
    }
}

/// Editable definition body.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DefinitionBody {
    /// Title.
    pub title: String,
    /// Description; `null` clears.
    pub description: Option<String>,
    /// `private` or `public`.
    pub visibility: Option<String>,
    /// New-definition lifecycle state (create only; defaults true).
    pub is_active: Option<bool>,
    /// Claimed MQL version.
    pub mql_version: Option<String>,
    /// MQL source.
    pub mql_query: String,
    /// Explicit bounded policy.
    pub result_policy: ResultPolicyDto,
}

impl DefinitionBody {
    /// Convert to the validated application input.
    ///
    /// # Errors
    /// Returns a validation error for an unsupported visibility or policy.
    pub fn input(&self) -> Result<DefinitionInput, ApiError> {
        let visibility = match self.visibility.as_deref().unwrap_or("private") {
            "private" => Visibility::Private,
            "public" => Visibility::Public,
            _ => {
                return Err(ApiError::bad_request(
                    "invalid_visibility",
                    "visibility must be private or public",
                ));
            }
        };
        let policy = ResultPolicy::parse(
            &self.result_policy.order,
            i64::from(self.result_policy.max_tracks),
        )
        .map_err(|_| {
            ApiError::bad_request(
                "invalid_result_policy",
                "resultPolicy requires a known order and maxTracks 1-1000",
            )
        })?;
        Ok(DefinitionInput {
            title: self.title.clone(),
            description: self.description.clone(),
            visibility,
            mql_version: self
                .mql_version
                .clone()
                .unwrap_or_else(|| "mql/1".to_owned()),
            mql_query: self.mql_query.clone(),
            result_policy: policy,
        })
    }
}

/// Paginated definition list response.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DefinitionPageDto {
    /// Rows.
    pub items: Vec<DefinitionMetadataDto>,
    /// Next cursor.
    pub next_cursor: Option<String>,
}

/// Admin list query.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AdminListQuery {
    /// Literal search over title/description.
    pub q: Option<String>,
    /// `active`, `inactive` or `all` (default all).
    pub state: Option<String>,
    /// Visibility filter.
    pub visibility: Option<String>,
    /// Saved result-order filter.
    pub order: Option<String>,
    /// `title_asc` (default) or `updated_desc`.
    pub list_sort: Option<String>,
    /// Page size.
    pub limit: Option<u32>,
    /// Opaque keyset cursor.
    pub cursor: Option<String>,
}

/// Personal definitions list query.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DefinitionsListQuery {
    /// `mine` (default) or `shared`.
    pub view: Option<String>,
    /// Literal search.
    pub q: Option<String>,
    /// Active-state filter (mine only).
    pub state: Option<String>,
    /// Visibility filter (mine only).
    pub visibility: Option<String>,
    /// Result-order filter.
    pub order: Option<String>,
    /// Server sort.
    pub list_sort: Option<String>,
    /// Page size.
    pub limit: Option<u32>,
    /// Cursor.
    pub cursor: Option<String>,
}

/// Admin update body.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AdminUpdateBody {
    /// Expected current revision.
    pub revision: i64,
    /// Complete editable fields.
    #[serde(flatten)]
    pub definition: DefinitionBody,
}

/// Active-state body.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ActiveBody {
    /// Expected current revision.
    pub revision: i64,
    /// Explicit desired state.
    pub is_active: bool,
}

/// Revision-only response.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ActiveResponse {
    /// Resulting revision.
    pub revision: i64,
}

/// Revision query (DELETE).
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RevisionQuery {
    /// Required current revision.
    pub revision: i64,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct ListCursor {
    version: u8,
    sort: String,
    filter: String,
    title_key: Option<String>,
    updated_ms: Option<i64>,
    public_id: String,
}

pub(crate) fn digest(value: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(value.as_bytes());
    let mut hex = String::with_capacity(64);
    for byte in hasher.finalize() {
        use core::fmt::Write as _;
        let _ = write!(hex, "{byte:02x}");
    }
    hex
}

fn filter_digest(query: &AdminListQuery) -> String {
    digest(&format!(
        "scope=catalog|q={}|state={}|visibility={}|order={}|sort={}",
        query.q.as_deref().unwrap_or(""),
        query.state.as_deref().unwrap_or("all"),
        query.visibility.as_deref().unwrap_or(""),
        query.order.as_deref().unwrap_or(""),
        query.list_sort.as_deref().unwrap_or("title_asc"),
    ))
}

pub(crate) fn encode_list_cursor(
    sort: DefinitionSort,
    filter: &str,
    summary: &PlaylistSummary,
) -> String {
    use base64::Engine;
    let cursor = ListCursor {
        version: 1,
        sort: sort.as_str().to_owned(),
        filter: filter.to_owned(),
        title_key: (sort == DefinitionSort::TitleAsc).then(|| playlists::title_key(&summary.title)),
        updated_ms: (sort == DefinitionSort::UpdatedDesc).then_some(summary.updated_at_ms),
        public_id: summary.public_id.to_hyphenated(),
    };
    base64::engine::general_purpose::URL_SAFE_NO_PAD
        .encode(serde_json::to_vec(&cursor).expect("cursor serializes"))
}

pub(crate) struct CursorPosition {
    pub title_key: String,
    pub updated_ms: i64,
    pub public_id: Uuid,
}

pub(crate) fn decode_list_cursor(
    value: &str,
    sort: DefinitionSort,
    filter: &str,
) -> Result<CursorPosition, ApiError> {
    use base64::Engine;
    let bytes = base64::engine::general_purpose::URL_SAFE_NO_PAD
        .decode(value)
        .map_err(|_| ApiError::bad_request("invalid_cursor", "the cursor is not valid"))?;
    let cursor: ListCursor = serde_json::from_slice(&bytes)
        .map_err(|_| ApiError::bad_request("invalid_cursor", "the cursor is not valid"))?;
    if cursor.version != 1 || cursor.sort != sort.as_str() || cursor.filter != filter {
        return Err(ApiError::bad_request(
            "invalid_cursor",
            "the cursor does not match the current filters or sort",
        ));
    }
    let public_id = melodee_domain::public_id::PublicId::<kind::Playlist>::parse(&cursor.public_id)
        .map_err(|_| ApiError::bad_request("invalid_cursor", "the cursor is not valid"))?
        .as_uuid();
    Ok(CursorPosition {
        title_key: cursor.title_key.unwrap_or_default(),
        updated_ms: cursor.updated_ms.unwrap_or_default(),
        public_id,
    })
}

/// Resolve the actor for a playlist request, including the live catalog capability.
///
/// # Errors
/// Returns an unavailable error when the native API or capability store fails.
pub(crate) async fn playlist_actor(
    state: &AppState,
    authenticated: &Authenticated,
) -> Result<Actor, ApiError> {
    let api = native_api(state)?;
    let admin_catalog = crate::store::operations::has_capability(
        api.pool(),
        authenticated.account_key,
        "admin_catalog",
    )
    .await
    .map_err(ApiError::from_store)?;
    Ok(Actor {
        account: authenticated.account.public_id(),
        account_key: authenticated.account_key,
        admin_catalog,
        scopes: authenticated.automation_scopes.clone(),
    })
}

fn native_api(state: &AppState) -> Result<std::sync::Arc<super::NativeApi>, ApiError> {
    state
        .api()
        .cloned()
        .ok_or_else(|| ApiError::unavailable("native API is not configured"))
}

fn now() -> Timestamp {
    Timestamp::from_millis(system_now_ms())
}

/// Map a definition-operation failure onto the stable error envelope.
#[must_use]
pub(crate) fn map_definition_error(
    error: crate::playlist::definition::DefinitionError,
) -> ApiError {
    use crate::playlist::definition::DefinitionError;
    match error {
        DefinitionError::Invalid { code, message } => ApiError::bad_request(code, message),
        DefinitionError::Mql(errors) => ApiError::mql(errors),
        DefinitionError::NotFound => ApiError::not_found("playlist"),
        DefinitionError::Forbidden => ApiError::forbidden("catalog administration is required"),
        DefinitionError::RevisionConflict => ApiError::conflict(
            "revision_conflict",
            "the playlist changed; refresh and retry with the current revision",
        ),
        DefinitionError::PolicyRequired => ApiError::conflict(
            "result_policy_required",
            "save an explicit result policy before using this operation",
        ),
        DefinitionError::Inactive => ApiError::conflict(
            "playlist_inactive",
            "the definition is inactive; activate it before starting an evaluation",
        ),
        DefinitionError::Store(error) => map_store(error),
    }
}

/// Map a persistence failure.
#[must_use]
pub(crate) fn map_store(error: crate::store::StoreError) -> ApiError {
    match error {
        crate::store::StoreError::RevisionConflict { .. } => ApiError::conflict(
            "revision_conflict",
            "the playlist changed; refresh and retry with the current revision",
        ),
        crate::store::StoreError::NotFound => ApiError::not_found("playlist"),
        crate::store::StoreError::InvalidInput(message) => {
            ApiError::bad_request("invalid_input", message)
        }
        other => ApiError::from_store(other),
    }
}

/// Map a session failure, including specific invalidation and quota codes.
#[must_use]
pub(crate) fn map_session_error(error: SessionError) -> ApiError {
    use axum::http::StatusCode;
    let code = evaluation_service::error_code(&error);
    match error {
        SessionError::NotFound => ApiError::not_found("playlist evaluation"),
        SessionError::Forbidden => ApiError::forbidden("playlist authority is required"),
        SessionError::Invalid(_, message) => ApiError::bad_request(code, message),
        SessionError::Mql(errors) => ApiError::mql(errors),
        SessionError::Expired => ApiError::with_status(
            StatusCode::GONE,
            "evaluation_expired",
            "the evaluation expired",
        ),
        SessionError::Quota => ApiError::rate_limited(
            "evaluation_limit",
            "too many live evaluations; retry after the current ones expire",
        ),
        SessionError::StorageBusy => {
            ApiError::unavailable("evaluation storage is saturated; retry after cleanup")
        }
        SessionError::Timeout => ApiError::unavailable("the evaluation timed out; retry"),
        SessionError::Store(store) => map_store(store),
        _ => ApiError::conflict(code, "the evaluation is not readable in its current state"),
    }
}

fn visibility_param(value: Option<&str>) -> Result<Option<Visibility>, ApiError> {
    match value {
        None | Some("") => Ok(None),
        Some("private") => Ok(Some(Visibility::Private)),
        Some("public") => Ok(Some(Visibility::Public)),
        Some(_) => Err(ApiError::bad_request(
            "invalid_visibility",
            "visibility must be private or public",
        )),
    }
}

fn active_param(value: Option<&str>) -> Result<Option<bool>, ApiError> {
    match value {
        None | Some("" | "all") => Ok(None),
        Some("active") => Ok(Some(true)),
        Some("inactive") => Ok(Some(false)),
        Some(_) => Err(ApiError::bad_request(
            "invalid_state",
            "state must be active, inactive or all",
        )),
    }
}

fn order_param(value: Option<&str>) -> Result<Option<ResultOrder>, ApiError> {
    match value {
        None | Some("") => Ok(None),
        Some(value) => ResultOrder::parse(value)
            .map(Some)
            .ok_or_else(|| ApiError::bad_request("invalid_order", "unknown result order")),
    }
}

fn sort_param(value: Option<&str>) -> Result<DefinitionSort, ApiError> {
    match value {
        None | Some("") => Ok(DefinitionSort::TitleAsc),
        Some(value) => DefinitionSort::parse(value)
            .ok_or_else(|| ApiError::bad_request("invalid_list_sort", "listSort is not supported")),
    }
}

fn page_limit(value: Option<u32>) -> Result<u32, ApiError> {
    let max_size = max_page_size();
    let limit = value.unwrap_or_else(default_page_size);
    if !(1..=max_size).contains(&limit) {
        return Err(ApiError::bad_request(
            "invalid_limit",
            format!("limit must be 1-{max_size}"),
        ));
    }
    Ok(limit)
}

/// `GET /api/v1/admin/dynamic-playlists`
///
/// # Errors
/// Returns authorization or persistence failures.
pub async fn admin_list(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Query(query): Query<AdminListQuery>,
) -> Result<Json<DefinitionPageDto>, ApiError> {
    let (api, actor) = {
        let api = native_api(&state)?;
        let actor = playlist_actor(&state, &authenticated).await?;
        (api, actor)
    };
    if !actor.admin_catalog {
        return Err(ApiError::forbidden("admin_catalog capability is required"));
    }
    let limit = page_limit(query.limit)?;
    let sort = sort_param(query.list_sort.as_deref())?;
    let filter_digest = filter_digest(&query);
    let (after_title_key, after_updated_ms, after_public_id) = match query.cursor.as_deref() {
        None => (None, None, None),
        Some(value) => {
            let position = decode_list_cursor(value, sort, &filter_digest)?;
            set_cursor_parts(position, sort)
        }
    };
    let filter = DefinitionFilter {
        view: DefinitionView::Catalog,
        q: query.q.as_deref(),
        active: active_param(query.state.as_deref())?,
        visibility: visibility_param(query.visibility.as_deref())?,
        result_order: order_param(query.order.as_deref())?,
        sort,
        after_title_key: after_title_key.as_deref(),
        after_updated_ms,
        after_public_id,
        limit,
    };
    let page = definition_service::list(api.pool(), &actor, &filter)
        .await
        .map_err(map_definition_error)?;
    let next_cursor = if page.has_more {
        page.items
            .last()
            .map(|item| encode_list_cursor(sort, &filter_digest, item))
    } else {
        None
    };
    Ok(Json(DefinitionPageDto {
        items: page
            .items
            .iter()
            .map(|summary| {
                DefinitionMetadataDto::from_summary(
                    summary,
                    crate::playlist::authorization::permissions_for(&actor, summary),
                )
            })
            .collect(),
        next_cursor,
    }))
}

pub(crate) fn set_cursor_parts(
    position: CursorPosition,
    sort: DefinitionSort,
) -> (Option<String>, Option<i64>, Option<Uuid>) {
    match sort {
        DefinitionSort::TitleAsc => (Some(position.title_key), None, Some(position.public_id)),
        DefinitionSort::UpdatedDesc => (None, Some(position.updated_ms), Some(position.public_id)),
    }
}

/// `POST /api/v1/admin/dynamic-playlists`
///
/// # Errors
/// Returns authorization, validation, idempotency or persistence failures.
pub async fn admin_create(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    headers: HeaderMap,
    Json(body): Json<DefinitionBody>,
) -> Result<(StatusCode, Json<CreatedDefinitionDto>), ApiError> {
    let api = native_api(&state)?;
    let actor = playlist_actor(&state, &authenticated).await?;
    let key = idempotency_key(&headers)?;
    let input = body.input()?;
    let digest = definition_digest(&input, "catalog");
    if let Some(receipt) = crate::store::playlist_imports::find_receipt(
        api.pool(),
        authenticated.account_key,
        "create_definition",
        &key,
    )
    .await
    .map_err(map_store)?
    {
        if receipt.semantic_digest != digest {
            return Err(ApiError::conflict(
                "idempotency_conflict",
                "the idempotency key was used for a different definition",
            ));
        }
        let playlist = melodee_domain::public_id::PublicId::<kind::Playlist>::from_uuid(
            receipt.result_public_id,
        );
        let resolved = definition_service::read(api.pool(), &actor, playlist)
            .await
            .map_err(map_definition_error)?;
        return Ok((
            StatusCode::OK,
            Json(CreatedDefinitionDto {
                playlist_id: resolved.summary.public_id.to_hyphenated(),
                revision: receipt.applied_revision,
                replayed: true,
            }),
        ));
    }
    let created = definition_service::create(
        api.pool(),
        &actor,
        now(),
        ManagementScope::Catalog,
        &input,
        body.is_active.unwrap_or(true),
    )
    .await
    .map_err(map_definition_error)?;
    crate::store::playlist_imports::insert_receipt(
        api.pool(),
        authenticated.account_key,
        "create_definition",
        &key,
        &digest,
        created.public_id.as_uuid(),
        created.revision,
    )
    .await
    .map_err(map_store)?;
    Ok((
        StatusCode::CREATED,
        Json(CreatedDefinitionDto {
            playlist_id: created.public_id.to_hyphenated(),
            revision: created.revision,
            replayed: false,
        }),
    ))
}

/// Created definition response.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CreatedDefinitionDto {
    /// New identity.
    pub playlist_id: String,
    /// Applied revision.
    pub revision: i64,
    /// Whether this was an idempotent replay.
    pub replayed: bool,
}

pub(crate) fn idempotency_key(headers: &HeaderMap) -> Result<String, ApiError> {
    let value = headers
        .get("idempotency-key")
        .and_then(|value| value.to_str().ok())
        .map(str::trim)
        .filter(|value| !value.is_empty() && value.len() <= 200)
        .ok_or_else(|| {
            ApiError::bad_request(
                "idempotency_key_required",
                "an Idempotency-Key header is required",
            )
        })?;
    Ok(value.to_owned())
}

pub(crate) fn definition_digest(input: &DefinitionInput, scope: &str) -> String {
    digest(&format!(
        "scope={scope}|title={}|description={:?}|visibility={}|version={}|query={}|order={}|max={}",
        input.title.trim(),
        input.description,
        input.visibility.as_str(),
        input.mql_version,
        input.mql_query.trim(),
        input.result_policy.order.as_str(),
        input.result_policy.max_tracks,
    ))
}

/// `GET /api/v1/admin/dynamic-playlists/{playlist_id}`
///
/// # Errors
/// Returns authorization or not-found failures.
pub async fn admin_get(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(playlist_id): Path<String>,
) -> Result<Json<DefinitionMetadataDto>, ApiError> {
    admin_metadata(&state, &authenticated, &playlist_id).await
}

async fn admin_metadata(
    state: &AppState,
    authenticated: &Authenticated,
    playlist_id: &str,
) -> Result<Json<DefinitionMetadataDto>, ApiError> {
    let api = native_api(state)?;
    let actor = playlist_actor(state, authenticated).await?;
    let playlist = path_id::<kind::Playlist>(playlist_id, "playlist")?;
    let resolved = definition_service::read(api.pool(), &actor, playlist)
        .await
        .map_err(map_definition_error)?;
    if resolved.summary.management_scope != ManagementScope::Catalog {
        return Err(ApiError::not_found("playlist"));
    }
    Ok(Json(DefinitionMetadataDto::from_resolved(&resolved)))
}

/// `PUT /api/v1/admin/dynamic-playlists/{playlist_id}`
///
/// # Errors
/// Returns authorization, validation, revision or persistence failures.
pub async fn admin_update(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(playlist_id): Path<String>,
    Json(body): Json<AdminUpdateBody>,
) -> Result<Json<DefinitionMetadataDto>, ApiError> {
    let api = native_api(&state)?;
    let actor = playlist_actor(&state, &authenticated).await?;
    let playlist = path_id::<kind::Playlist>(&playlist_id, "playlist")?;
    let input = body.definition.input()?;
    let updated = definition_service::update_catalog(
        api.pool(),
        &actor,
        now(),
        playlist,
        body.revision,
        &input,
    )
    .await
    .map_err(map_definition_error)?;
    let permissions = crate::playlist::authorization::permissions_for(&actor, &updated);
    Ok(Json(DefinitionMetadataDto::from_summary(
        &updated,
        permissions,
    )))
}

/// `PUT /api/v1/admin/dynamic-playlists/{playlist_id}/active`
///
/// # Errors
/// Returns authorization, revision or persistence failures.
pub async fn admin_set_active(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(playlist_id): Path<String>,
    Json(body): Json<ActiveBody>,
) -> Result<Json<ActiveResponse>, ApiError> {
    let api = native_api(&state)?;
    let actor = playlist_actor(&state, &authenticated).await?;
    let playlist = path_id::<kind::Playlist>(&playlist_id, "playlist")?;
    let resolved = definition_service::read(api.pool(), &actor, playlist)
        .await
        .map_err(map_definition_error)?;
    if resolved.summary.management_scope != ManagementScope::Catalog {
        return Err(ApiError::not_found("playlist"));
    }
    let revision = definition_service::set_active(
        api.pool(),
        &actor,
        now(),
        playlist,
        body.revision,
        body.is_active,
    )
    .await
    .map_err(map_definition_error)?;
    Ok(Json(ActiveResponse { revision }))
}

/// `DELETE /api/v1/admin/dynamic-playlists/{playlist_id}?revision=`
///
/// # Errors
/// Returns authorization, revision or persistence failures.
pub async fn admin_delete(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(playlist_id): Path<String>,
    Query(query): Query<RevisionQuery>,
) -> Result<StatusCode, ApiError> {
    let api = native_api(&state)?;
    let actor = playlist_actor(&state, &authenticated).await?;
    let playlist = path_id::<kind::Playlist>(&playlist_id, "playlist")?;
    let resolved = definition_service::read(api.pool(), &actor, playlist)
        .await
        .map_err(map_definition_error)?;
    if resolved.summary.management_scope != ManagementScope::Catalog {
        return Err(ApiError::not_found("playlist"));
    }
    definition_service::retire(api.pool(), &actor, now(), playlist, query.revision)
        .await
        .map_err(map_definition_error)?;
    Ok(StatusCode::NO_CONTENT)
}

/// `POST /api/v1/admin/dynamic-playlists/preview`
///
/// # Errors
/// Returns authorization, validation, quota or timeout failures.
pub async fn admin_preview(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Json(body): Json<PreviewBody>,
) -> Result<Json<super::playlist_evaluations::EvaluationPageDto>, ApiError> {
    super::playlist_evaluations::preview(&state, &authenticated, ManagementScope::Catalog, body)
        .await
}

/// Preview body shared by the personal and catalog draft routes.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PreviewBody {
    /// Editable definition fields.
    #[serde(flatten)]
    pub definition: DefinitionBody,
    /// `explicit` (default) or `automatic`.
    pub mode: Option<String>,
    /// Page size.
    pub page_size: Option<u32>,
}

/// Build the personal actor for a native route.
///
/// # Errors
/// Returns the same authorization failure as the admin helper.
pub(crate) async fn personal_actor(
    state: &AppState,
    authenticated: &Authenticated,
) -> Result<Actor, ApiError> {
    playlist_actor(state, authenticated).await
}
