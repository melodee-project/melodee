//! User-state portability API (S4 C4).
//!
//! Preview builds a digest-bound plan; apply executes it in bounded batches and can
//! be resumed by repeating the call or delegated to the durable `ImportState` job.
//! Export is a portable document. Unresolved legacy references stay reviewable.

use axum::Json;
use axum::body::{Body, Bytes};
use axum::extract::{Extension, Path, Query, State};
use axum::http::{StatusCode, header};
use axum::response::Response;
use futures_util::stream;
use melodee_domain::jobs::{JobId, JobKind};
use melodee_domain::public_id::kind;
use melodee_domain::reporting::Timestamp;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::sync::{Arc, OnceLock};
use tokio::sync::{Semaphore, mpsc};

use super::{ApiError, Authenticated, max_page_size, path_id, system_now_ms};
use crate::http::AppState;
use crate::store::operations;
use crate::store::portability::{
    self, ApplyOutcome, LegacyMapping, PlanDetail, PlanItem, PlanStats, PlanSummary,
    PreviewOutcome, UserStateDocument,
};

/// Preview request.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct PreviewRequest {
    /// Portable document.
    pub document: UserStateDocument,
    /// Explicit legacy-to-canonical mappings.
    #[serde(default)]
    pub mappings: Vec<LegacyMapping>,
    /// Target account; defaults to the caller and requires `admin_accounts` when different.
    pub target_account_id: Option<String>,
    /// Optional idempotency key.
    pub idempotency_key: Option<String>,
}

/// Plan DTO.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PlanDto {
    /// Public id.
    pub id: String,
    /// Target account.
    pub target_account_id: String,
    /// Creating actor.
    pub created_by: String,
    /// Source namespace.
    pub source_namespace: String,
    /// Source instance.
    pub source_instance: String,
    /// Schema.
    pub schema_version: String,
    /// Content digest.
    pub content_digest: String,
    /// Status.
    pub status: String,
    /// Items.
    pub item_count: i32,
    /// Applied.
    pub applied_count: i32,
    /// Conflicts.
    pub conflict_count: i32,
    /// Unresolved.
    pub unresolved_count: i32,
    /// Cursor.
    pub cursor_ordinal: i32,
    /// Plan revision.
    pub plan_revision: i64,
    /// Created epoch milliseconds.
    pub created_at_millis: i64,
    /// Applied epoch milliseconds.
    pub applied_at_millis: Option<i64>,
}

impl From<PlanSummary> for PlanDto {
    fn from(plan: PlanSummary) -> Self {
        Self {
            id: plan.public_id.to_hyphenated(),
            target_account_id: plan.target_account.to_hyphenated(),
            created_by: plan.created_by,
            source_namespace: plan.source_namespace,
            source_instance: plan.source_instance,
            schema_version: plan.schema_version,
            content_digest: plan.content_digest,
            status: plan.status,
            item_count: plan.item_count,
            applied_count: plan.applied_count,
            conflict_count: plan.conflict_count,
            unresolved_count: plan.unresolved_count,
            cursor_ordinal: plan.cursor_ordinal,
            plan_revision: plan.plan_revision,
            created_at_millis: plan.created_at_ms,
            applied_at_millis: plan.applied_at_ms,
        }
    }
}

/// Plan item DTO.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ItemDto {
    /// Ordinal.
    pub ordinal: i32,
    /// Kind.
    pub kind: String,
    /// Decision.
    pub decision: String,
    /// Detail.
    pub detail: Option<String>,
    /// Source reference.
    pub source_ref: Option<String>,
}

impl From<PlanItem> for ItemDto {
    fn from(item: PlanItem) -> Self {
        Self {
            ordinal: item.ordinal,
            kind: item.kind,
            decision: item.decision,
            detail: item.detail,
            source_ref: item.source_ref,
        }
    }
}

/// Aggregate import statistics.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ImportStatsDto {
    /// Plan items.
    pub total: i32,
    /// Items applied.
    pub added: i32,
    /// Items already present or protected by a newer local fact.
    pub already_existed: i32,
    /// Found items kept as a local conflict.
    pub conflicts: i32,
    /// Items still awaiting apply.
    pub pending: i32,
    /// Items whose legacy reference is unresolved.
    pub unresolved: i32,
    /// Distinct unresolved legacy Track references.
    pub missing_tracks: i32,
    /// Distinct Artist hints among unresolved references.
    pub missing_artists: i32,
    /// Distinct Release hints among unresolved references.
    pub missing_releases: i32,
    /// Found fraction, 0–100.
    pub found_percent: f64,
    /// Imported-or-already-present fraction, 0–100.
    pub completed_percent: f64,
}

impl From<PlanStats> for ImportStatsDto {
    fn from(stats: PlanStats) -> Self {
        Self {
            total: stats.total,
            added: stats.added,
            already_existed: stats.already_existed,
            conflicts: stats.conflicts,
            pending: stats.pending,
            unresolved: stats.unresolved,
            missing_tracks: stats.missing_tracks,
            missing_artists: stats.missing_artists,
            missing_releases: stats.missing_releases,
            found_percent: f64::from(stats.found_basis_points) / 100.0,
            completed_percent: f64::from(stats.completed_basis_points) / 100.0,
        }
    }
}

/// Preview response.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PreviewResponse {
    /// Plan.
    pub plan: PlanDto,
    /// Whether an identical request was replayed.
    pub replayed: bool,
    /// Aggregate statistics.
    pub stats: ImportStatsDto,
    /// Conflicts discovered during preview.
    pub conflicts: Vec<ItemDto>,
    /// Unresolved references discovered during preview.
    pub unresolved: Vec<ItemDto>,
}

/// Plan detail response.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PlanDetailResponse {
    /// Plan.
    pub plan: PlanDto,
    /// Aggregate statistics.
    pub stats: ImportStatsDto,
    /// Items.
    pub items: Vec<ItemDto>,
    /// Next item cursor.
    pub next_cursor: Option<i32>,
}

/// Plan list response.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PlanListResponse {
    /// Plans.
    pub items: Vec<PlanDto>,
}

/// Apply body.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct ApplyBody {
    /// Required current plan revision.
    pub plan_revision: i64,
    /// Optional batch bound (1–1000, default 200).
    pub limit: Option<u32>,
}

/// Apply response.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ApplyResponse {
    /// Status.
    pub status: String,
    /// Items applied in this call.
    pub applied_now: i32,
    /// Remaining items.
    pub remaining: i32,
    /// New plan revision.
    pub plan_revision: i64,
    /// Total applied.
    pub applied_total: i32,
}

impl From<ApplyOutcome> for ApplyResponse {
    fn from(outcome: ApplyOutcome) -> Self {
        Self {
            status: outcome.status,
            applied_now: outcome.applied_now,
            remaining: outcome.remaining,
            plan_revision: outcome.plan_revision,
            applied_total: outcome.applied_total,
        }
    }
}

/// Unresolved DTO.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct UnresolvedDto {
    /// Public id.
    pub id: String,
    /// Legacy reference.
    pub legacy_ref: String,
    /// Hints.
    pub hints: Option<String>,
    /// First seen epoch milliseconds.
    pub first_seen_millis: i64,
    /// Resolved Track id, when resolved.
    pub resolved_track_id: Option<String>,
}

/// Unresolved list response.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct UnresolvedListResponse {
    /// References.
    pub items: Vec<UnresolvedDto>,
}

/// Resolve body.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct ResolveBody {
    /// Canonical Track id.
    pub track_id: String,
}

/// Query for bounded item/reference pages.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PageQuery {
    /// Page size.
    pub limit: Option<u32>,
    /// Item cursor (plan detail only).
    pub cursor: Option<i32>,
    /// Include resolved unresolved references.
    pub include_resolved: Option<bool>,
}

/// Queued job response.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct QueuedJobDto {
    /// Job public id.
    pub job_id: String,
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

fn map_store(error: crate::store::StoreError) -> ApiError {
    match error {
        crate::store::StoreError::RevisionConflict { .. } => ApiError::conflict(
            "revision_conflict",
            "the import plan changed; reload it and retry with the current revision",
        ),
        crate::store::StoreError::InvalidInput(message) => {
            ApiError::bad_request("invalid_import", message)
        }
        crate::store::StoreError::NotFound => ApiError::not_found("user-state resource"),
        other => ApiError::from_store(other),
    }
}

/// Plan visibility: the target account or an account administrator.
async fn require_plan_access(
    api: &super::NativeApi,
    authenticated: &Authenticated,
    plan: &PlanSummary,
) -> Result<(), ApiError> {
    if plan.target_account == authenticated.account.public_id() {
        return Ok(());
    }
    let admin = operations::has_capability(api.pool(), authenticated.account_key, "admin_accounts")
        .await
        .map_err(ApiError::from_store)?;
    if admin {
        Ok(())
    } else {
        Err(ApiError::not_found("user-state import plan"))
    }
}

async fn load_plan(
    api: &super::NativeApi,
    authenticated: &Authenticated,
    plan_id: &str,
) -> Result<PlanSummary, ApiError> {
    let plan = path_id::<kind::Operation>(plan_id, "import plan")?;
    let summary = portability::plan_by_public(api.pool(), plan)
        .await
        .map_err(map_store)?
        .ok_or_else(|| ApiError::not_found("user-state import plan"))?;
    require_plan_access(api, authenticated, &summary).await?;
    Ok(summary)
}

pub(crate) fn instance_id(public_base: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(public_base.as_bytes());
    let digest = hasher.finalize();
    let mut hex = String::with_capacity(64);
    for byte in digest.iter().take(8) {
        use core::fmt::Write;
        let _ = write!(hex, "{byte:02x}");
    }
    hex
}

fn page_limit(limit: Option<u32>, default: u32) -> Result<u32, ApiError> {
    let max_size = max_page_size();
    let limit = limit.unwrap_or(default.min(max_size));
    if limit == 0 || limit > max_size {
        return Err(ApiError::bad_request(
            "invalid_limit",
            format!("limit must be 1-{max_size}"),
        ));
    }
    Ok(limit)
}

/// Concurrent whole-state export admission bound.
static EXPORT_SLOTS: OnceLock<Arc<Semaphore>> = OnceLock::new();

/// `GET /api/v1/user-state/export`
///
/// Streams the complete document with a bounded producer/consumer channel. The
/// wire shape is unchanged; a slow or disconnected client applies backpressure
/// and releases the producer transaction and database connection.
pub async fn export(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
) -> Result<Response, ApiError> {
    let api = api(&state)?;
    let slots = EXPORT_SLOTS
        .get_or_init(|| Arc::new(Semaphore::new(2)))
        .clone();
    let permit = slots
        .try_acquire_owned()
        .map_err(|_| ApiError::unavailable("too many concurrent exports; retry shortly"))?;
    let instance = instance_id(api.public_base_url());
    let pool = api.pool().clone();
    let account = authenticated.account.public_id().as_uuid();
    let now_ms = system_now_ms();
    let (tx, rx) = mpsc::channel::<Result<Vec<u8>, String>>(4);
    let error_tx = tx.clone();
    tokio::spawn(async move {
        let _permit = permit;
        if let Err(error) = portability::stream_export(
            &pool,
            account,
            &instance,
            Timestamp::from_millis(now_ms),
            tx,
        )
        .await
        {
            let _ = error_tx.send(Err(error)).await;
        }
    });
    let body = Body::from_stream(stream::unfold(rx, |mut rx| async move {
        rx.recv().await.map(|item| {
            let item = item.map(Bytes::from).map_err(std::io::Error::other);
            (item, rx)
        })
    }));
    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "application/json")
        .header(header::CACHE_CONTROL, "no-store")
        .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff")
        .body(body)
        .map_err(|_| ApiError::unavailable("export response could not be constructed"))
}

/// `POST /api/v1/user-state/import/preview`
pub async fn preview(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Json(body): Json<PreviewRequest>,
) -> Result<(StatusCode, Json<PreviewResponse>), ApiError> {
    let api = api(&state)?;
    let target = match body.target_account_id.as_deref() {
        None => authenticated.account.public_id(),
        Some(value) => path_id::<kind::Account>(value, "targetAccountId")?,
    };
    let outcome: PreviewOutcome = portability::preview(
        api.pool(),
        authenticated.account.public_id().as_uuid(),
        target.as_uuid(),
        &body.document,
        &body.mappings,
        body.idempotency_key.as_deref(),
        now(),
    )
    .await
    .map_err(map_store)?;
    let detail = portability::plan_detail(api.pool(), outcome.plan.public_id, None, 200)
        .await
        .map_err(map_store)?
        .ok_or_else(|| ApiError::not_found("user-state import plan"))?;
    let conflicts: Vec<ItemDto> = detail
        .items
        .iter()
        .filter(|item| item.decision == "conflict")
        .cloned()
        .map(ItemDto::from)
        .collect();
    let unresolved: Vec<ItemDto> = detail
        .items
        .iter()
        .filter(|item| item.decision == "unresolved")
        .cloned()
        .map(ItemDto::from)
        .collect();
    Ok((
        if outcome.replayed {
            StatusCode::OK
        } else {
            StatusCode::CREATED
        },
        Json(PreviewResponse {
            plan: PlanDto::from(outcome.plan),
            replayed: outcome.replayed,
            stats: ImportStatsDto::from(detail.stats),
            conflicts,
            unresolved,
        }),
    ))
}

/// `GET /api/v1/user-state/imports`
pub async fn list_plans(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Query(query): Query<PageQuery>,
) -> Result<Json<PlanListResponse>, ApiError> {
    let api = api(&state)?;
    let limit = page_limit(query.limit, 25)?;
    let include_all =
        operations::has_capability(api.pool(), authenticated.account_key, "admin_accounts")
            .await
            .map_err(ApiError::from_store)?;
    let plans = portability::list_plans(
        api.pool(),
        authenticated.account.public_id().as_uuid(),
        include_all,
        limit,
    )
    .await
    .map_err(map_store)?;
    Ok(Json(PlanListResponse {
        items: plans.into_iter().map(PlanDto::from).collect(),
    }))
}

/// `GET /api/v1/user-state/imports/{plan_id}`
pub async fn plan_detail(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(plan_id): Path<String>,
    Query(query): Query<PageQuery>,
) -> Result<Json<PlanDetailResponse>, ApiError> {
    let api = api(&state)?;
    let summary = load_plan(&api, &authenticated, &plan_id).await?;
    let limit = page_limit(query.limit, 100)?;
    let detail: PlanDetail =
        portability::plan_detail(api.pool(), summary.public_id, query.cursor, limit)
            .await
            .map_err(map_store)?
            .ok_or_else(|| ApiError::not_found("user-state import plan"))?;
    Ok(Json(PlanDetailResponse {
        plan: PlanDto::from(detail.plan),
        stats: ImportStatsDto::from(detail.stats),
        items: detail.items.into_iter().map(ItemDto::from).collect(),
        next_cursor: detail.next_ordinal,
    }))
}

/// `POST /api/v1/user-state/imports/{plan_id}/apply`
pub async fn apply(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(plan_id): Path<String>,
    Json(body): Json<ApplyBody>,
) -> Result<Json<ApplyResponse>, ApiError> {
    let api = api(&state)?;
    let summary = load_plan(&api, &authenticated, &plan_id).await?;
    let outcome = portability::apply(
        api.pool(),
        summary.public_id,
        body.plan_revision,
        body.limit.unwrap_or(portability::DEFAULT_BATCH),
        now(),
        None,
    )
    .await
    .map_err(map_store)?;
    Ok(Json(ApplyResponse::from(outcome)))
}

/// `POST /api/v1/user-state/imports/{plan_id}/apply-job`
pub async fn apply_job(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(plan_id): Path<String>,
) -> Result<(StatusCode, Json<QueuedJobDto>), ApiError> {
    let api = api(&state)?;
    let summary = load_plan(&api, &authenticated, &plan_id).await?;
    if summary.status == "applied" {
        return Err(ApiError::conflict(
            "plan_already_applied",
            "the import plan is already fully applied",
        ));
    }
    let job = JobId::generate();
    let payload = serde_json::json!({
        "action": "import_state",
        "planId": summary.public_id.to_hyphenated(),
    })
    .to_string();
    crate::store::jobs::enqueue_with_argument(
        api.pool(),
        job,
        JobKind::ImportState,
        0,
        &[],
        now(),
        &payload,
    )
    .await
    .map_err(ApiError::from_store)?;
    Ok((
        StatusCode::ACCEPTED,
        Json(QueuedJobDto {
            job_id: job.public_id().to_hyphenated(),
        }),
    ))
}

/// `GET /api/v1/user-state/unresolved`
pub async fn unresolved(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Query(query): Query<PageQuery>,
) -> Result<Json<UnresolvedListResponse>, ApiError> {
    let api = api(&state)?;
    let limit = page_limit(query.limit, 50)?;
    let items = portability::unresolved(
        api.pool(),
        authenticated.account.public_id().as_uuid(),
        query.include_resolved.unwrap_or(false),
        limit,
    )
    .await
    .map_err(map_store)?;
    Ok(Json(UnresolvedListResponse {
        items: items
            .into_iter()
            .map(|item| UnresolvedDto {
                id: item.public_id.to_hyphenated(),
                legacy_ref: item.legacy_ref,
                hints: item.hints,
                first_seen_millis: item.first_seen_ms,
                resolved_track_id: item
                    .resolved_track
                    .map(melodee_domain::public_id::PublicId::to_hyphenated),
            })
            .collect(),
    }))
}

/// `POST /api/v1/user-state/unresolved/{unresolved_id}/resolve`
pub async fn resolve(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(unresolved_id): Path<String>,
    Json(body): Json<ResolveBody>,
) -> Result<StatusCode, ApiError> {
    let api = api(&state)?;
    let unresolved = path_id::<kind::Operation>(&unresolved_id, "unresolved reference")?;
    let track = path_id::<kind::Track>(&body.track_id, "track")?;
    portability::resolve_unresolved(
        api.pool(),
        authenticated.account.public_id().as_uuid(),
        unresolved,
        track,
        now(),
    )
    .await
    .map_err(map_store)?;
    Ok(StatusCode::NO_CONTENT)
}
