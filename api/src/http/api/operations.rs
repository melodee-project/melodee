//! Administrative job controls, schedules, cancellation and progress.
//!
//! Every route requires the `admin_jobs` capability on the authenticated account;
//! the account is never supplied by the request. Mutations are revision-checked
//! and audited by the store. Transient progress is a snapshot, not history.

use axum::Json;
use axum::extract::{Extension, Path, Query, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum::response::sse::{Event, KeepAlive, Sse};
use futures_util::StreamExt;
use futures_util::stream::{self, BoxStream};
use melodee_domain::jobs::{JobId, JobKind};
use melodee_domain::public_id::PublicId;
use melodee_domain::public_id::kind;
use serde::{Deserialize, Serialize};
use sqlx::types::Uuid;
use std::convert::Infallible;
use std::time::Duration;

use super::{ApiError, Authenticated, ListResponse, RequestId, path_id};
use crate::http::AppState;
use crate::store::StoreError;
use crate::store::operations::{self, JobTypeControl};

const CAPABILITY: &str = "admin_jobs";

/// Job-control DTO.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct JobControlDto {
    /// Job kind.
    pub kind: String,
    /// New claims allowed.
    pub enabled: bool,
    /// Administrative pause.
    pub paused: bool,
    /// Per-type cap.
    pub max_running: i32,
    /// Priority delta.
    pub priority_delta: i16,
    /// Attempt timeout policy.
    pub timeout_ms: i64,
    /// Attempt bound.
    pub max_attempts: i32,
    /// Retry delay.
    pub retry_delay_ms: i64,
    /// Batch bound.
    pub batch_size: i32,
    /// Revision for conditional updates.
    pub revision: i64,
}

impl From<JobTypeControl> for JobControlDto {
    fn from(control: JobTypeControl) -> Self {
        Self {
            kind: control.kind,
            enabled: control.enabled,
            paused: control.paused,
            max_running: control.max_running,
            priority_delta: control.priority_delta,
            timeout_ms: control.timeout_ms,
            max_attempts: control.max_attempts,
            retry_delay_ms: control.retry_delay_ms,
            batch_size: control.batch_size,
            revision: control.revision,
        }
    }
}

/// Job-control update body.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JobControlBody {
    /// New claims allowed.
    pub enabled: bool,
    /// Administrative pause.
    pub paused: bool,
    /// Per-type cap.
    pub max_running: i32,
    /// Priority delta.
    #[serde(default)]
    pub priority_delta: i16,
    /// Attempt timeout policy.
    pub timeout_ms: i64,
    /// Attempt bound.
    pub max_attempts: i32,
    /// Retry delay.
    #[serde(default)]
    pub retry_delay_ms: i64,
    /// Batch bound.
    #[serde(default = "one")]
    pub batch_size: i32,
    /// Revision the caller read.
    pub expected_revision: i64,
}

fn one() -> i32 {
    1
}

/// Response containing the new revision.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RevisionDto {
    /// New revision.
    pub revision: i64,
}

/// Schedule DTO.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ScheduleDto {
    /// Schedule id.
    pub id: String,
    /// Job kind.
    pub kind: String,
    /// Interval.
    pub interval_ms: i64,
    /// Next run epoch milliseconds.
    pub next_run_at_ms: i64,
    /// Enabled.
    pub enabled: bool,
    /// Overlap policy.
    pub overlap_policy: String,
    /// Revision for conditional updates.
    pub revision: i64,
    /// Whether a scalar payload is attached.
    pub has_payload: bool,
}

impl From<operations::JobSchedule> for ScheduleDto {
    fn from(schedule: operations::JobSchedule) -> Self {
        Self {
            id: schedule.public_id.to_hyphenated(),
            kind: schedule.kind,
            interval_ms: schedule.interval_ms,
            next_run_at_ms: schedule.next_run_at_ms,
            enabled: schedule.enabled,
            overlap_policy: schedule.overlap_policy,
            revision: schedule.revision,
            has_payload: schedule.has_payload,
        }
    }
}

/// Schedule creation body.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewScheduleBody {
    /// Job kind.
    pub kind: String,
    /// Interval.
    pub interval_ms: u64,
    /// First run epoch milliseconds.
    pub next_run_at_millis: u64,
    /// Overlap policy.
    #[serde(default = "coalesce")]
    pub overlap_policy: String,
    /// Optional bounded scalar payload for each occurrence.
    pub payload: Option<String>,
}

fn coalesce() -> String {
    "coalesce".to_owned()
}

/// Enable/pause body.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScheduleUpdateBody {
    /// Enabled.
    pub enabled: bool,
    /// Revision the caller read.
    pub expected_revision: i64,
}

/// Scheduled-run result.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RunDueDto {
    /// New jobs enqueued.
    pub enqueued: u64,
}

/// Administrative job inventory query.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JobInventoryQuery {
    /// Page size (default 50, max 100).
    pub limit: Option<u32>,
    /// Last job id from the previous page.
    pub cursor: Option<String>,
    /// Exact state.
    pub state: Option<String>,
    /// Exact kind.
    pub kind: Option<String>,
    /// Inclusive creation lower bound.
    pub from_millis: Option<i64>,
    /// Exclusive creation upper bound.
    pub to_millis: Option<i64>,
    /// Schedule public id, including retired schedules.
    pub schedule: Option<String>,
    /// Storage Volume public id.
    pub volume: Option<String>,
    /// Restrict to queued/running jobs.
    pub active: Option<bool>,
}

/// One administrative job inventory row.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct JobInventoryDto {
    /// Public job id.
    pub id: String,
    /// Kind.
    pub kind: String,
    /// State.
    pub state: String,
    /// Priority.
    pub priority: i16,
    /// Creation epoch milliseconds.
    pub created_at_ms: i64,
    /// Scheduled execution epoch milliseconds.
    pub run_after_ms: i64,
    /// Earliest attempt start.
    pub started_at_ms: Option<i64>,
    /// Latest attempt completion.
    pub completed_at_ms: Option<i64>,
    /// Last update.
    pub updated_at_ms: i64,
    /// Current stage.
    pub stage: Option<String>,
    /// Percent complete.
    pub percent: Option<i16>,
    /// Bytes processed.
    pub processed_bytes: Option<i64>,
    /// Processed item count when known.
    pub processed_items: Option<i64>,
    /// Total item count when known.
    pub total_items: Option<i64>,
    /// Attempts consumed.
    pub attempts: i32,
    /// Attempt bound.
    pub max_attempts: i32,
    /// Whether retry is currently accepted.
    pub retry_eligible: bool,
    /// Whether cancellation is currently accepted.
    pub cancel_eligible: bool,
    /// Associated schedule, including retired schedules.
    pub schedule_id: Option<String>,
    /// Associated Storage Volume.
    pub storage_volume_id: Option<String>,
    /// Failure class.
    pub failure_class: Option<String>,
    /// Sanitized failure reason code.
    pub failure_summary: Option<String>,
    /// Request correlation id.
    pub correlation_id: Option<String>,
}

/// `GET /api/v1/admin/jobs`
#[allow(clippy::too_many_lines)] // filter validation + pagination mapping
pub async fn list_jobs(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Query(query): Query<JobInventoryQuery>,
) -> Result<Json<ListResponse<JobInventoryDto>>, ApiError> {
    let api = require(&state, &authenticated).await?;
    let max_size = super::max_page_size();
    let limit = query.limit.unwrap_or_else(super::default_page_size);
    if !(1..=max_size).contains(&limit) {
        return Err(ApiError::bad_request(
            "invalid_page",
            format!("limit must be between 1 and {max_size}"),
        ));
    }
    let cursor = query
        .cursor
        .as_deref()
        .map(Uuid::parse_str)
        .transpose()
        .map_err(|_| ApiError::bad_request("invalid_cursor", "cursor is not a valid job id"))?;
    if let Some(state_value) = query.state.as_deref()
        && !matches!(
            state_value,
            "queued" | "running" | "succeeded" | "failed" | "cancelled"
        )
    {
        return Err(ApiError::bad_request(
            "invalid_job_state",
            "unknown job state",
        ));
    }
    if let Some(kind) = query.kind.as_deref()
        && !JobKind::ALL.iter().any(|known| known.as_str() == kind)
    {
        return Err(ApiError::bad_request(
            "invalid_job_kind",
            "unknown job kind",
        ));
    }
    if let (Some(from), Some(to)) = (query.from_millis, query.to_millis)
        && from >= to
    {
        return Err(ApiError::bad_request(
            "invalid_range",
            "fromMillis must be before toMillis",
        ));
    }
    for value in [query.from_millis, query.to_millis].into_iter().flatten() {
        if value < 0 {
            return Err(ApiError::bad_request(
                "invalid_range",
                "job timestamps must be non-negative",
            ));
        }
    }
    let schedule = query
        .schedule
        .as_deref()
        .map(|value| path_id::<kind::Job>(value, "schedule"))
        .transpose()?
        .map(PublicId::as_uuid);
    let volume = query
        .volume
        .as_deref()
        .map(|value| path_id::<kind::StorageVolume>(value, "volume"))
        .transpose()?
        .map(PublicId::as_uuid);
    let page = operations::list_jobs(
        api.pool(),
        operations::JobInventoryFilter {
            limit: i64::from(limit),
            cursor,
            state: query.state.as_deref(),
            kind: query.kind.as_deref(),
            from_ms: query.from_millis,
            to_ms: query.to_millis,
            schedule,
            volume,
            active: query.active,
        },
    )
    .await
    .map_err(ApiError::from_store)?;
    let items: Vec<JobInventoryDto> = page
        .items
        .into_iter()
        .map(|item| {
            let state = item.state.clone();
            JobInventoryDto {
                id: item.public_id.public_id().to_hyphenated(),
                kind: item.kind,
                state: state.clone(),
                priority: item.priority,
                created_at_ms: item.created_at_ms,
                run_after_ms: item.run_after_ms,
                started_at_ms: item.started_at_ms,
                completed_at_ms: item.completed_at_ms,
                updated_at_ms: item.updated_at_ms,
                stage: item.stage,
                percent: item.percent,
                processed_bytes: item.bytes_processed,
                processed_items: None,
                total_items: None,
                attempts: item.attempts,
                max_attempts: item.max_attempts,
                retry_eligible: matches!(state.as_str(), "failed" | "cancelled"),
                cancel_eligible: matches!(state.as_str(), "queued" | "running"),
                schedule_id: item.schedule.map(PublicId::to_hyphenated),
                storage_volume_id: item.volume.map(PublicId::to_hyphenated),
                failure_class: item.failure_class,
                failure_summary: item.reason_code,
                correlation_id: item.correlation_id,
            }
        })
        .collect();
    let next_cursor = page.next_cursor.map(|id| id.public_id().to_hyphenated());
    Ok(Json(ListResponse { items, next_cursor }))
}

/// Cancel/retry body.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReasonBody {
    /// Why.
    pub reason: String,
}

/// Progress body.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProgressBody {
    /// Stage label.
    pub stage: String,
    /// Percent 0..=100.
    pub percent: Option<u8>,
    /// Bytes processed.
    pub bytes_processed: Option<u64>,
}

/// Job snapshot DTO.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct JobSnapshotDto {
    /// Job id.
    pub id: String,
    /// Kind.
    pub kind: String,
    /// State.
    pub state: String,
    /// Cancellation requested.
    pub cancel_requested: bool,
    /// Progress stage.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stage: Option<String>,
    /// Percent.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub percent: Option<i16>,
    /// Bytes processed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bytes_processed: Option<i64>,
}

/// `GET /api/v1/admin/job-controls`
pub async fn list_controls(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
) -> Result<Json<Vec<JobControlDto>>, ApiError> {
    let api = require(&state, &authenticated).await?;
    let controls = operations::job_controls(api.pool())
        .await
        .map_err(ApiError::from_store)?;
    Ok(Json(
        controls.into_iter().map(JobControlDto::from).collect(),
    ))
}

/// `PUT /api/v1/admin/job-controls/{kind}`
pub async fn update_control(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(kind): Path<String>,
    Json(body): Json<JobControlBody>,
) -> Result<Json<RevisionDto>, ApiError> {
    let api = require(&state, &authenticated).await?;
    validate_kind(&kind)?;
    let revision = operations::set_job_control(
        api.pool(),
        &kind,
        &operations::JobControlUpdate {
            enabled: body.enabled,
            paused: body.paused,
            max_running: body.max_running,
            priority_delta: body.priority_delta,
            timeout_ms: body.timeout_ms,
            max_attempts: body.max_attempts,
            retry_delay_ms: body.retry_delay_ms,
            batch_size: body.batch_size,
            expected_revision: body.expected_revision,
        },
        &actor(&authenticated),
    )
    .await
    .map_err(ApiError::from_store)?;
    Ok(Json(RevisionDto { revision }))
}

/// `GET /api/v1/admin/job-schedules`
pub async fn list_schedules(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
) -> Result<Json<Vec<ScheduleDto>>, ApiError> {
    let api = require(&state, &authenticated).await?;
    let schedules = operations::list_schedules(api.pool())
        .await
        .map_err(ApiError::from_store)?;
    Ok(Json(schedules.into_iter().map(ScheduleDto::from).collect()))
}

/// `POST /api/v1/admin/job-schedules`
pub async fn create_schedule(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Json(body): Json<NewScheduleBody>,
) -> Result<(StatusCode, Json<ScheduleDto>), ApiError> {
    let api = require(&state, &authenticated).await?;
    validate_kind(&body.kind)?;
    let next_run_at = melodee_domain::reporting::Timestamp::from_millis(body.next_run_at_millis);
    let schedule = operations::create_schedule(
        api.pool(),
        &operations::NewJobSchedule {
            kind: &body.kind,
            interval_ms: body.interval_ms,
            next_run_at,
            overlap_policy: &body.overlap_policy,
            payload: body.payload.as_deref(),
            actor: &actor(&authenticated),
        },
    )
    .await
    .map_err(ApiError::from_store)?;
    let schedule = match schedule {
        crate::store::reporting::RecordOutcome::Recorded(schedule)
        | crate::store::reporting::RecordOutcome::AlreadyRecorded(schedule) => schedule,
    };
    Ok((StatusCode::CREATED, Json(ScheduleDto::from(schedule))))
}

/// `POST /api/v1/admin/job-schedules/run-due`
pub async fn run_due(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
) -> Result<Json<RunDueDto>, ApiError> {
    let api = require(&state, &authenticated).await?;
    let enqueued = operations::enqueue_due_schedules(
        api.pool(),
        melodee_domain::reporting::Timestamp::from_millis(super::system_now_ms()),
        100,
    )
    .await
    .map_err(ApiError::from_store)?;
    Ok(Json(RunDueDto { enqueued }))
}

/// `PUT /api/v1/admin/job-schedules/{schedule_id}`
pub async fn update_schedule(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(schedule_id): Path<String>,
    Json(body): Json<ScheduleUpdateBody>,
) -> Result<Json<RevisionDto>, ApiError> {
    let api = require(&state, &authenticated).await?;
    let schedule = path_id::<kind::Job>(&schedule_id, "schedule")?;
    let revision = operations::set_schedule_enabled(
        api.pool(),
        schedule,
        body.enabled,
        body.expected_revision,
        &actor(&authenticated),
    )
    .await
    .map_err(ApiError::from_store)?;
    Ok(Json(RevisionDto { revision }))
}

/// `DELETE /api/v1/admin/job-schedules/{schedule_id}`
pub async fn delete_schedule(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(schedule_id): Path<String>,
) -> Result<StatusCode, ApiError> {
    let api = require(&state, &authenticated).await?;
    let schedule = path_id::<kind::Job>(&schedule_id, "schedule")?;
    operations::delete_schedule(api.pool(), schedule, &actor(&authenticated))
        .await
        .map_err(ApiError::from_store)?;
    Ok(StatusCode::NO_CONTENT)
}

/// `GET /api/v1/admin/jobs/{job_id}`
pub async fn job_snapshot(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(job_id): Path<String>,
) -> Result<Json<JobSnapshotDto>, ApiError> {
    let api = require(&state, &authenticated).await?;
    let job = path_id::<kind::Job>(&job_id, "job")?;
    let snapshot = operations::job_snapshot(api.pool(), JobId::from_public(job))
        .await
        .map_err(ApiError::from_store)?
        .ok_or_else(|| ApiError::not_found("job"))?;
    Ok(Json(snapshot_dto(snapshot)))
}

/// `POST /api/v1/admin/jobs/{job_id}/cancel`
pub async fn cancel_job(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(job_id): Path<String>,
    Json(body): Json<ReasonBody>,
) -> Result<Json<JobSnapshotDto>, ApiError> {
    let api = require(&state, &authenticated).await?;
    let job = path_id::<kind::Job>(&job_id, "job")?;
    let outcome = operations::cancel_job(
        api.pool(),
        JobId::from_public(job),
        &actor(&authenticated),
        &body.reason,
    )
    .await
    .map_err(ApiError::from_store)?;
    let _ = outcome;
    let snapshot = operations::job_snapshot(api.pool(), JobId::from_public(job))
        .await
        .map_err(ApiError::from_store)?
        .ok_or_else(|| ApiError::not_found("job"))?;
    Ok(Json(snapshot_dto(snapshot)))
}

/// `POST /api/v1/admin/jobs/{job_id}/retry`
pub async fn retry_job(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(job_id): Path<String>,
    Json(body): Json<ReasonBody>,
) -> Result<Json<JobSnapshotDto>, ApiError> {
    let api = require(&state, &authenticated).await?;
    let job = path_id::<kind::Job>(&job_id, "job")?;
    operations::retry_job(
        api.pool(),
        JobId::from_public(job),
        &actor(&authenticated),
        &body.reason,
    )
    .await
    .map_err(ApiError::from_store)?;
    let snapshot = operations::job_snapshot(api.pool(), JobId::from_public(job))
        .await
        .map_err(ApiError::from_store)?
        .ok_or_else(|| ApiError::not_found("job"))?;
    Ok(Json(snapshot_dto(snapshot)))
}

/// `PUT /api/v1/admin/jobs/{job_id}/progress`
pub async fn update_progress(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(job_id): Path<String>,
    Json(body): Json<ProgressBody>,
) -> Result<StatusCode, ApiError> {
    let api = require(&state, &authenticated).await?;
    let job = path_id::<kind::Job>(&job_id, "job")?;
    operations::update_progress(
        api.pool(),
        JobId::from_public(job),
        &body.stage,
        body.percent,
        body.bytes_processed,
        &actor(&authenticated),
    )
    .await
    .map_err(ApiError::from_store)?;
    Ok(StatusCode::NO_CONTENT)
}

/// SSE query.
#[derive(Debug, Clone, Deserialize, Default)]
pub struct EventQuery {
    /// Emit one snapshot and close (diagnostic/test mode).
    pub once: Option<bool>,
}

/// `GET /api/v1/admin/jobs/{job_id}/events`
pub async fn job_events(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(job_id): Path<String>,
    Query(query): Query<EventQuery>,
) -> Result<axum::response::Response, ApiError> {
    let api = require(&state, &authenticated).await?;
    let job = path_id::<kind::Job>(&job_id, "job")?;
    let job = JobId::from_public(job);
    let snapshot = operations::job_snapshot(api.pool(), job)
        .await
        .map_err(ApiError::from_store)?
        .ok_or_else(|| ApiError::not_found("job"))?;
    let _ = snapshot;
    let pool = api.pool().clone();
    let once = query.once.unwrap_or(false);
    // A terminal snapshot is emitted as the final `terminal` event and the stream
    // ends: no further database polling occurs, and a client that reconnects
    // after a missed terminal event receives the final state and closes instead
    // of entering a retry loop. `progress` remains the transient event name.
    let stream = stream::unfold(
        (pool, job, true, false),
        move |(pool, job, first, done)| async move {
            if done {
                return None;
            }
            if !first {
                tokio::time::sleep(Duration::from_secs(1)).await;
            }
            let snapshot = operations::job_snapshot(&pool, job).await.ok()??;
            let terminal = matches!(
                snapshot.state.as_str(),
                "succeeded" | "failed" | "cancelled"
            );
            let dto = snapshot_dto(snapshot);
            let data = serde_json::to_string(&dto).unwrap_or_else(|_| "{}".to_owned());
            let event = if terminal {
                Event::default().event("terminal").data(data)
            } else {
                Event::default().event("progress").data(data)
            };
            Some((Ok::<_, Infallible>(event), (pool, job, false, terminal)))
        },
    );
    let stream: BoxStream<'static, Result<Event, Infallible>> = if once {
        stream.take(1).boxed()
    } else {
        stream.boxed()
    };
    Ok(Sse::new(stream)
        .keep_alive(KeepAlive::new().interval(Duration::from_secs(15)))
        .into_response())
}

fn snapshot_dto(snapshot: operations::JobSnapshot) -> JobSnapshotDto {
    JobSnapshotDto {
        id: snapshot.public_id.public_id().to_hyphenated(),
        kind: snapshot.kind,
        state: snapshot.state,
        cancel_requested: snapshot.cancel_requested,
        stage: snapshot.stage,
        percent: snapshot.percent,
        bytes_processed: snapshot.bytes_processed,
    }
}

async fn require<'a>(
    state: &'a AppState,
    authenticated: &Authenticated,
) -> Result<&'a std::sync::Arc<super::NativeApi>, ApiError> {
    let api = state
        .api()
        .ok_or_else(|| ApiError::unavailable("native API is not configured"))?;
    match operations::has_capability(api.pool(), authenticated.account_key, CAPABILITY).await {
        Ok(true) => Ok(api),
        Ok(false) => Err(ApiError::forbidden("admin_jobs capability is required")),
        Err(error) => Err(ApiError::from_store(error)),
    }
}

fn actor(authenticated: &Authenticated) -> String {
    authenticated.account_public()
}

fn validate_kind(kind: &str) -> Result<(), ApiError> {
    if JobKind::ALL
        .iter()
        .any(|candidate| candidate.as_str() == kind)
    {
        Ok(())
    } else {
        Err(ApiError::bad_request(
            "invalid_job_kind",
            "unknown job kind",
        ))
    }
}

impl From<StoreError> for ApiError {
    fn from(error: StoreError) -> Self {
        Self::from_store(error)
    }
}

/// Ingest job enqueue body.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IngestJobBody {
    /// Storage Volume public id.
    pub volume: String,
    /// Release directory relative to the volume's `inbound/` tree.
    pub source_path: String,
    /// Source generation (1-based).
    pub generation: u32,
    /// Current year used to validate the original Release year.
    pub current_year: u16,
    /// Main Artist kind (`person`, `group`, ...).
    pub main_artist_kind: String,
    /// Credit Artist kind.
    pub credit_kind: String,
}

/// Normalize job enqueue body.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NormalizeJobBody {
    /// Storage Volume public id.
    pub volume: String,
    /// Source audio relative to the volume's `inbound/` tree.
    pub source_path: String,
    /// Output MP3 relative to the volume's `inbound/` tree.
    pub output_path: String,
}

/// Queued job response.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct QueuedJobDto {
    /// Public job id.
    pub job_id: String,
    /// Queue state.
    pub state: String,
}

fn safe_inbound_path(value: &str) -> Result<&str, ApiError> {
    let path = std::path::Path::new(value);
    if value.trim().is_empty()
        || path.is_absolute()
        || path
            .components()
            .any(|component| !matches!(component, std::path::Component::Normal(_)))
    {
        return Err(ApiError::bad_request(
            "invalid_source_path",
            "path must be a safe relative path",
        ));
    }
    Ok(value)
}

async fn active_volume(
    api: &super::NativeApi,
    volume: &str,
) -> Result<melodee_domain::public_id::PublicId<kind::StorageVolume>, ApiError> {
    let public = melodee_domain::public_id::PublicId::<kind::StorageVolume>::parse(volume)
        .map_err(|_| ApiError::invalid_id("volume"))?;
    let record = crate::store::storage::volumes(api.pool())
        .await
        .map_err(ApiError::from_store)?
        .into_iter()
        .find(|record| record.public_id == public)
        .ok_or_else(|| ApiError::not_found("volume"))?;
    if record.status != "active" {
        return Err(ApiError::conflict(
            "volume_not_active",
            "the volume does not accept writes",
        ));
    }
    Ok(public)
}

/// `POST /api/v1/admin/jobs/ingest`
pub async fn enqueue_ingest(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Extension(request_id): Extension<RequestId>,
    Json(body): Json<IngestJobBody>,
) -> Result<(StatusCode, Json<QueuedJobDto>), ApiError> {
    let api = require(&state, &authenticated).await?;
    let volume = active_volume(api, &body.volume).await?;
    let source = safe_inbound_path(&body.source_path)?;
    if body.generation == 0 || !(1900..=2200).contains(&body.current_year) {
        return Err(ApiError::bad_request(
            "invalid_ingest_argument",
            "generation/currentYear are invalid",
        ));
    }
    if melodee_domain::artist::ArtistKind::parse(&body.main_artist_kind).is_err()
        || melodee_domain::artist::ArtistKind::parse(&body.credit_kind).is_err()
    {
        return Err(ApiError::bad_request(
            "invalid_ingest_argument",
            "artist kind is invalid",
        ));
    }
    let job = JobId::generate();
    let payload = serde_json::json!({
        "action": "ingest",
        "volume": volume.to_hyphenated(),
        "sourcePath": source,
        "generation": body.generation,
        "currentYear": body.current_year,
        "mainArtistKind": body.main_artist_kind,
        "creditKind": body.credit_kind,
    })
    .to_string();
    crate::store::jobs::enqueue_with_argument(
        api.pool(),
        job,
        JobKind::Ingest,
        0,
        &[],
        melodee_domain::reporting::Timestamp::from_millis(super::system_now_ms()),
        &payload,
    )
    .await
    .map_err(ApiError::from_store)?;
    crate::store::operations::associate_job(api.pool(), job, volume, &request_id.0)
        .await
        .map_err(ApiError::from_store)?;
    crate::store::operations::record_audit(
        api.pool(),
        &authenticated.account_public(),
        "job.ingest.enqueue",
        &job.public_id().to_hyphenated(),
        &format!("volume={} source={source}", volume.to_hyphenated()),
    )
    .await
    .map_err(ApiError::from_store)?;
    Ok((
        StatusCode::ACCEPTED,
        Json(QueuedJobDto {
            job_id: job.public_id().to_hyphenated(),
            state: "queued".to_owned(),
        }),
    ))
}

/// `POST /api/v1/admin/jobs/normalize`
pub async fn enqueue_normalize(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Extension(request_id): Extension<RequestId>,
    Json(body): Json<NormalizeJobBody>,
) -> Result<(StatusCode, Json<QueuedJobDto>), ApiError> {
    let api = require(&state, &authenticated).await?;
    let volume = active_volume(api, &body.volume).await?;
    let source = safe_inbound_path(&body.source_path)?;
    let output = safe_inbound_path(&body.output_path)?;
    if source == output
        || !std::path::Path::new(output)
            .extension()
            .is_some_and(|extension| extension.eq_ignore_ascii_case("mp3"))
    {
        return Err(ApiError::bad_request(
            "invalid_normalize_argument",
            "output must be a distinct .mp3 path",
        ));
    }
    let job = JobId::generate();
    let payload = serde_json::json!({
        "action": "normalize",
        "volume": volume.to_hyphenated(),
        "sourcePath": source,
        "outputPath": output,
    })
    .to_string();
    crate::store::jobs::enqueue_with_argument(
        api.pool(),
        job,
        JobKind::Normalize,
        0,
        &[],
        melodee_domain::reporting::Timestamp::from_millis(super::system_now_ms()),
        &payload,
    )
    .await
    .map_err(ApiError::from_store)?;
    crate::store::operations::associate_job(api.pool(), job, volume, &request_id.0)
        .await
        .map_err(ApiError::from_store)?;
    crate::store::operations::record_audit(
        api.pool(),
        &authenticated.account_public(),
        "job.normalize.enqueue",
        &job.public_id().to_hyphenated(),
        &format!(
            "volume={} source={source} output={output}",
            volume.to_hyphenated()
        ),
    )
    .await
    .map_err(ApiError::from_store)?;
    Ok((
        StatusCode::ACCEPTED,
        Json(QueuedJobDto {
            job_id: job.public_id().to_hyphenated(),
            state: "queued".to_owned(),
        }),
    ))
}

/// Notification delivery row.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct NotificationDto {
    /// Notification id.
    pub id: String,
    /// Event kind.
    pub event_kind: String,
    /// Severity.
    pub severity: String,
    /// Sanitized summary.
    pub summary: String,
    /// Queue/delivery state.
    pub state: String,
    /// Attempts.
    pub attempts: i32,
    /// Last error class.
    pub last_error_class: Option<String>,
    /// Creation time.
    pub created_at_ms: i64,
    /// Sent time.
    pub sent_at_ms: Option<i64>,
    /// Delivery channel.
    pub channel: String,
    /// Aggregated occurrences.
    pub occurrences: i32,
}

/// `GET /api/v1/admin/notifications`
pub async fn list_notifications(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Query(query): Query<NotificationQuery>,
) -> Result<Json<Vec<NotificationDto>>, ApiError> {
    let api = require(&state, &authenticated).await?;
    let max_size = super::max_page_size();
    let limit = query.limit.unwrap_or_else(super::default_page_size);
    if !(1..=max_size).contains(&limit) {
        return Err(ApiError::bad_request(
            "invalid_page",
            format!("limit must be between 1 and {max_size}"),
        ));
    }
    let rows = crate::notify::recent(api.pool(), i64::from(limit))
        .await
        .map_err(|error| ApiError::from_store(StoreError::Database(error)))?;
    Ok(Json(
        rows.into_iter()
            .map(|row| NotificationDto {
                id: row.id,
                event_kind: row.event_kind,
                severity: row.severity,
                summary: row.summary,
                state: row.state,
                attempts: row.attempts,
                last_error_class: row.last_error_class,
                created_at_ms: row.created_at_ms,
                sent_at_ms: row.sent_at_ms,
                channel: row.channel,
                occurrences: row.occurrences,
            })
            .collect(),
    ))
}

/// Notification list query.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NotificationQuery {
    /// Bounded result count.
    pub limit: Option<u32>,
}

/// Test-notification response.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct NotificationTestDto {
    /// Whether a new queued row was created.
    pub queued: bool,
}

/// `POST /api/v1/admin/notifications/test`
pub async fn test_notification(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Extension(request_id): Extension<RequestId>,
) -> Result<(StatusCode, Json<NotificationTestDto>), ApiError> {
    let api = require(&state, &authenticated).await?;
    let queued = crate::notify::publish(
        api.pool(),
        "test",
        "info",
        "Melodee test notification",
        Some(&format!("test:{}", request_id.0)),
        crate::notify::telegram_configured(),
        api.magic_link_delivery().is_some(),
    )
    .await
    .map_err(|error| ApiError::from_store(StoreError::Database(error)))?;
    Ok((
        StatusCode::ACCEPTED,
        Json(NotificationTestDto { queued: queued > 0 }),
    ))
}
