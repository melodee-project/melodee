//! Definition import review/apply routes.
//!
//! Preview never authorizes apply; every apply rechecks actor, plan, expiry,
//! acknowledgements and revision state.

use axum::Json;
use axum::extract::{Extension, Path, State};
use axum::http::{HeaderMap, StatusCode};
use melodee_domain::public_id::kind;
use melodee_domain::reporting::Timestamp;
use serde::{Deserialize, Serialize};

use super::dynamic_playlists::{map_store, personal_actor, playlist_actor};
use super::{ApiError, Authenticated, path_id, system_now_ms};
use crate::http::AppState;
use crate::playlist::import::{
    self as import_service, ImportError, ImportSource, ImportSubmission, PreviewResult,
};
use crate::store::playlists::ManagementScope;

/// Normalized definition preview DTO.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct NormalizedDefinitionDto {
    /// Title.
    pub title: String,
    /// Description.
    pub description: Option<String>,
    /// Visibility.
    pub visibility: &'static str,
    /// Lifecycle.
    pub is_active: bool,
    /// MQL version.
    pub mql_version: String,
    /// MQL source.
    pub mql_query: String,
    /// Order.
    pub order: &'static str,
    /// Cap.
    pub max_tracks: i32,
}

/// Source identity DTO.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ImportSourceDto {
    /// Namespace.
    pub namespace: String,
    /// Instance.
    pub instance: String,
    /// Reference.
    pub id: String,
}

/// Structured preview error.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ImportErrorDto {
    /// Stable code.
    pub code: String,
    /// Bounded message.
    pub message: String,
}

/// Preview response.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ImportPreviewDto {
    /// Durable plan id, when applicable.
    pub plan_id: Option<String>,
    /// Plan expiry.
    pub expires_at_millis: Option<i64>,
    /// Normalized definition.
    pub normalized_definition: Option<NormalizedDefinitionDto>,
    /// Source identity.
    pub source: Option<ImportSourceDto>,
    /// Decision.
    pub decision: &'static str,
    /// Changed fields.
    pub differences: Vec<&'static str>,
    /// Warnings.
    pub warnings: Vec<&'static str>,
    /// Required acknowledgements.
    pub required_acknowledgements: Vec<&'static str>,
    /// Structured errors.
    pub errors: Vec<ImportErrorDto>,
    /// Apply readiness.
    pub can_apply: bool,
    /// Target identity.
    pub target_playlist_id: Option<String>,
    /// Target revision.
    pub target_revision: Option<i64>,
}

impl From<PreviewResult> for ImportPreviewDto {
    fn from(result: PreviewResult) -> Self {
        let normalized = result
            .normalized
            .as_ref()
            .map(|input| NormalizedDefinitionDto {
                title: input.title.clone(),
                description: input.description.clone(),
                visibility: input.visibility.as_str(),
                is_active: true,
                mql_version: input.mql_version.clone(),
                mql_query: input.mql_query.clone(),
                order: input.result_policy.order.as_str(),
                max_tracks: input.result_policy.max_tracks,
            });
        let source = result
            .source
            .as_ref()
            .map(|source: &ImportSource| ImportSourceDto {
                namespace: source.namespace.clone(),
                instance: source.instance.clone(),
                id: source.reference.clone(),
            });
        Self {
            plan_id: result.plan_id.map(|id| id.to_string()),
            expires_at_millis: result.expires_at_ms,
            normalized_definition: normalized,
            source,
            decision: result.decision,
            differences: result.differences,
            warnings: result.warnings,
            required_acknowledgements: result.acknowledgements,
            errors: result
                .errors
                .into_iter()
                .map(|(code, message)| ImportErrorDto {
                    code: code.to_owned(),
                    message,
                })
                .collect(),
            can_apply: result.can_apply,
            target_playlist_id: result.target_playlist_id,
            target_revision: result.target_revision,
        }
    }
}

/// Apply body.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ApplyBody {
    /// Acknowledgement codes confirmed by the operator.
    #[serde(default)]
    pub acknowledgements: Vec<String>,
}

/// Apply response.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ApplyDto {
    /// Resulting identity.
    pub playlist_id: String,
    /// Applied revision.
    pub revision: i64,
    /// Whether this was an idempotent replay.
    pub replayed: bool,
}

fn api(state: &AppState) -> Result<std::sync::Arc<super::NativeApi>, ApiError> {
    state
        .api()
        .cloned()
        .ok_or_else(|| ApiError::unavailable("native API is not configured"))
}

fn now() -> Timestamp {
    Timestamp::from_millis(system_now_ms())
}

fn map_import_error(error: ImportError) -> ApiError {
    use axum::http::StatusCode;
    match error {
        ImportError::Invalid { code, message } => ApiError::bad_request(code, message),
        ImportError::Mql(errors) => ApiError::mql(errors),
        ImportError::NotFound => ApiError::not_found("import plan"),
        ImportError::Forbidden => ApiError::forbidden("catalog administration is required"),
        ImportError::Expired => {
            ApiError::with_status(StatusCode::GONE, "import_plan_expired", "the plan expired")
        }
        ImportError::AcknowledgementRequired => ApiError::conflict(
            "import_acknowledgement_required",
            "confirm every required acknowledgement before applying",
        ),
        ImportError::SourceConflict => ApiError::conflict(
            "import_source_conflict",
            "the source mapping conflicts; review Replace or Import as copy",
        ),
        ImportError::RevisionConflict => ApiError::conflict(
            "revision_conflict",
            "the target changed; re-preview against the current revision",
        ),
        ImportError::StorageBusy => {
            ApiError::unavailable("import storage is saturated; retry after cleanup")
        }
        ImportError::Store(error) => map_store(error),
    }
}

async fn preview_inner(
    state: &AppState,
    authenticated: &Authenticated,
    scope: ManagementScope,
    submission: ImportSubmission,
) -> Result<Json<ImportPreviewDto>, ApiError> {
    let app = api(state)?;
    let actor = playlist_actor(state, authenticated).await?;
    let result = import_service::preview(app.pool(), &actor, scope, &submission, now())
        .await
        .map_err(map_import_error)?;
    Ok(Json(result.into()))
}

async fn apply_inner(
    state: &AppState,
    authenticated: &Authenticated,
    scope: ManagementScope,
    plan_id: &str,
    headers: &HeaderMap,
    body: ApplyBody,
) -> Result<(StatusCode, Json<ApplyDto>), ApiError> {
    let app = api(state)?;
    let actor = playlist_actor(state, authenticated).await?;
    let plan = path_id::<kind::Operation>(plan_id, "import plan")?;
    let key = super::dynamic_playlists::idempotency_key(headers)?;
    let (playlist, revision) = import_service::apply(
        app.pool(),
        &actor,
        scope,
        plan,
        &body.acknowledgements,
        &key,
        now(),
    )
    .await
    .map_err(map_import_error)?;
    Ok((
        StatusCode::OK,
        Json(ApplyDto {
            playlist_id: playlist.to_hyphenated(),
            revision,
            replayed: false,
        }),
    ))
}

/// `POST /api/v1/playlists/definition-imports/preview`
///
/// # Errors
/// Returns validation, authority or persistence failures.
pub async fn preview_personal(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Json(body): Json<ImportSubmission>,
) -> Result<Json<ImportPreviewDto>, ApiError> {
    preview_inner(&state, &authenticated, ManagementScope::Personal, body).await
}

/// `POST /api/v1/admin/dynamic-playlists/imports/preview`
///
/// # Errors
/// Returns validation, authority or persistence failures.
pub async fn preview_catalog(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Json(body): Json<ImportSubmission>,
) -> Result<Json<ImportPreviewDto>, ApiError> {
    preview_inner(&state, &authenticated, ManagementScope::Catalog, body).await
}

/// `POST /api/v1/playlists/definition-imports/{plan_id}/apply`
///
/// # Errors
/// Returns conflict, expiry, authority or persistence failures.
pub async fn apply_personal(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(plan_id): Path<String>,
    headers: HeaderMap,
    Json(body): Json<ApplyBody>,
) -> Result<(StatusCode, Json<ApplyDto>), ApiError> {
    apply_inner(
        &state,
        &authenticated,
        ManagementScope::Personal,
        &plan_id,
        &headers,
        body,
    )
    .await
}

/// `POST /api/v1/admin/dynamic-playlists/imports/{plan_id}/apply`
///
/// # Errors
/// Returns conflict, expiry, authority or persistence failures.
pub async fn apply_catalog(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(plan_id): Path<String>,
    headers: HeaderMap,
    Json(body): Json<ApplyBody>,
) -> Result<(StatusCode, Json<ApplyDto>), ApiError> {
    apply_inner(
        &state,
        &authenticated,
        ManagementScope::Catalog,
        &plan_id,
        &headers,
        body,
    )
    .await
}

/// Unused import kept for the actor helper used by both routes.
const _: fn() = || {
    let _ = personal_actor;
};
