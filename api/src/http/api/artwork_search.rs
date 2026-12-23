//! Artwork discovery administration (ADR-0100).
//!
//! All work is submitted as a durable batch and executed by the real worker.
//! The browser never contacts a provider and never supplies arbitrary URLs,
//! paths or credentials. Reads and mutations require `admin_catalog`; browser
//! sessions retain the normal same-origin and CSRF protections.

use axum::Json;
use axum::extract::{Extension, Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use melodee_domain::jobs::{JobId, JobKind, ResourceClass};
use melodee_domain::public_id::{PublicId, kind};
use melodee_domain::reporting::Timestamp;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use sqlx::types::Uuid;

use super::{ApiError, Authenticated, require_capability, system_now_ms};
use crate::artwork::{ArtworkPurpose, OwnerKind};
use crate::artwork_providers::{ArtworkRemoteSettings, ProviderStatus};
use crate::http::AppState;
use crate::store::StoreError;
use crate::store::artwork_search::{
    self, NewTarget, PreviewCounts, SearchBatch, SearchIntent, SearchTarget,
};

const CAPABILITY: &str = "admin_catalog";

/// Per-owner outcome totals for a search batch.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SearchOwnerCountDto {
    /// Owner kind.
    pub owner_kind: String,
    /// Owners scanned/admitted.
    pub scanned: i64,
    /// Targets admitted.
    pub admitted: i64,
    /// Filled.
    pub filled: i64,
    /// Replaced.
    pub replaced: i64,
    /// Unchanged.
    pub unchanged: i64,
    /// Skipped.
    pub skipped: i64,
    /// Failed.
    pub failed: i64,
    /// Needs review.
    pub needs_review: i64,
    /// Pending or running.
    pub remaining: i64,
}

impl From<crate::store::artwork_search::BatchOwnerCount> for SearchOwnerCountDto {
    fn from(value: crate::store::artwork_search::BatchOwnerCount) -> Self {
        Self {
            owner_kind: value.owner_kind,
            scanned: value.scanned,
            admitted: value.admitted,
            filled: value.filled,
            replaced: value.replaced,
            unchanged: value.unchanged,
            skipped: value.skipped,
            failed: value.failed,
            needs_review: value.needs_review,
            remaining: value.remaining,
        }
    }
}

/// Per-provider outcome totals for a search batch.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SearchProviderCountDto {
    /// Provider id.
    pub provider: String,
    /// Filled.
    pub filled: i64,
    /// Replaced.
    pub replaced: i64,
    /// Unchanged.
    pub unchanged: i64,
    /// Skipped.
    pub skipped: i64,
    /// Failed.
    pub failed: i64,
    /// Needs review.
    pub needs_review: i64,
    /// Pending or running.
    pub remaining: i64,
    /// Total targets attributed.
    pub total: i64,
}

impl From<crate::store::artwork_search::BatchProviderCount> for SearchProviderCountDto {
    fn from(value: crate::store::artwork_search::BatchProviderCount) -> Self {
        Self {
            provider: value.provider,
            filled: value.filled,
            replaced: value.replaced,
            unchanged: value.unchanged,
            skipped: value.skipped,
            failed: value.failed,
            needs_review: value.needs_review,
            remaining: value.remaining,
            total: value.total,
        }
    }
}

/// Batch DTO.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SearchBatchDto {
    /// Public batch id.
    pub id: String,
    /// Actor.
    pub requested_by: String,
    /// Trigger.
    pub trigger: String,
    /// Scope.
    pub scope_kind: String,
    /// Artist anchor.
    pub artist_id: Option<String>,
    /// Purpose.
    pub purpose: String,
    /// Preview flag.
    pub preview: bool,
    /// Status.
    pub status: String,
    /// Total targets.
    pub total_targets: i32,
    /// Processed.
    pub processed: i32,
    /// Whether the target enumeration is complete.
    pub enumeration_complete: bool,
    /// Whether all admitted target lookups are complete.
    pub lookups_complete: bool,
    /// Outcome totals by owner type.
    pub owner_counts: Vec<SearchOwnerCountDto>,
    /// Outcome totals by provider.
    pub provider_counts: Vec<SearchProviderCountDto>,
    /// Filled.
    pub filled: i32,
    /// Replaced.
    pub replaced: i32,
    /// Unchanged.
    pub unchanged: i32,
    /// Skipped.
    pub skipped: i32,
    /// Failed.
    pub failed: i32,
    /// Needs review.
    pub needs_review: i32,
    /// Nightly local date.
    pub night_date: Option<String>,
    /// Safe error code.
    pub error_code: Option<String>,
    /// Created epoch ms.
    pub created_at_millis: i64,
    /// Started epoch ms.
    pub started_at_millis: Option<i64>,
    /// Finished epoch ms.
    pub finished_at_millis: Option<i64>,
    /// Cancelled epoch ms.
    pub cancelled_at_millis: Option<i64>,
}

impl From<SearchBatch> for SearchBatchDto {
    fn from(batch: SearchBatch) -> Self {
        Self {
            id: batch.public_id.hyphenated().to_string(),
            requested_by: batch.requested_by,
            trigger: batch.trigger,
            scope_kind: batch.scope_kind,
            artist_id: batch.artist_public_id.map(|id| id.hyphenated().to_string()),
            purpose: batch.purpose,
            preview: batch.preview,
            status: batch.status,
            total_targets: batch.total_targets,
            processed: batch.processed,
            enumeration_complete: !batch.preview,
            lookups_complete: batch.total_targets == 0 || batch.processed >= batch.total_targets,
            owner_counts: Vec::new(),
            provider_counts: Vec::new(),
            filled: batch.filled,
            replaced: batch.replaced,
            unchanged: batch.unchanged,
            skipped: batch.skipped,
            failed: batch.failed,
            needs_review: batch.needs_review,
            night_date: batch.night_date,
            error_code: batch.error_code,
            created_at_millis: batch.created_at_ms,
            started_at_millis: batch.started_at_ms,
            finished_at_millis: batch.finished_at_ms,
            cancelled_at_millis: batch.cancelled_at_ms,
        }
    }
}

/// Target DTO.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SearchTargetDto {
    /// Public target id.
    pub id: String,
    /// Owner kind.
    pub owner_kind: String,
    /// Owner id.
    pub owner_id: String,
    /// Purpose.
    pub purpose: String,
    /// Intent.
    pub intent: String,
    /// Expected primary id.
    pub expected_artwork_id: Option<String>,
    /// Expected primary revision.
    pub expected_revision: Option<i32>,
    /// Expected additional id.
    pub expected_additional_artwork_id: Option<String>,
    /// Expected additional revision.
    pub expected_additional_revision: Option<i32>,
    /// Reason.
    pub reason: Option<String>,
    /// State.
    pub state: String,
    /// Attempts.
    pub attempts: i32,
    /// Outcome code.
    pub outcome_code: Option<String>,
    /// Human-readable validation or rejection detail, when available.
    pub outcome_detail: Option<String>,
    /// Provider.
    pub provider: Option<String>,
    /// Result artwork id.
    pub result_artwork_id: Option<String>,
    /// Result revision.
    pub result_revision: Option<i32>,
    /// Next retry epoch ms.
    pub next_attempt_at_millis: Option<i64>,
}

impl From<SearchTarget> for SearchTargetDto {
    fn from(target: SearchTarget) -> Self {
        Self {
            id: target.public_id.hyphenated().to_string(),
            owner_kind: target.owner_kind,
            owner_id: target.owner_public_id.hyphenated().to_string(),
            purpose: target.purpose,
            intent: target.intent,
            expected_artwork_id: target
                .expected_artwork_public_id
                .map(|id| id.hyphenated().to_string()),
            expected_revision: target.expected_revision,
            expected_additional_artwork_id: target
                .expected_additional_public_id
                .map(|id| id.hyphenated().to_string()),
            expected_additional_revision: target.expected_additional_revision,
            reason: target.reason,
            state: target.state,
            attempts: target.attempts,
            outcome_code: target.outcome_code,
            outcome_detail: target.outcome_detail,
            provider: target.provider,
            result_artwork_id: target
                .result_artwork_public_id
                .map(|id| id.hyphenated().to_string()),
            result_revision: target.result_revision,
            next_attempt_at_millis: target.next_attempt_at_ms,
        }
    }
}

/// Batch detail with cursor-paged targets.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SearchDetailDto {
    /// Batch.
    #[serde(flatten)]
    pub batch: SearchBatchDto,
    /// Targets.
    pub targets: Vec<SearchTargetDto>,
    /// Whether more targets remain.
    pub has_more: bool,
}

/// One submitted target.
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TargetInput {
    /// Owner kind (`artist` or `release`).
    pub owner_kind: String,
    /// Owner public id.
    pub owner_id: String,
    /// Optional per-target purpose override for mixed Artist gallery work.
    pub purpose: Option<String>,
    /// Intent.
    pub intent: String,
    /// Expected current primary id for a replacement.
    pub expected_artwork_id: Option<String>,
    /// Expected current primary revision.
    pub expected_revision: Option<i32>,
    /// Expected current additional artwork id.
    pub expected_additional_artwork_id: Option<String>,
    /// Expected current additional revision.
    pub expected_additional_revision: Option<i32>,
    /// Replacement reason.
    pub reason: Option<String>,
}

/// Search submission body.
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SubmitSearchBody {
    /// `targets` or `artist_missing`.
    pub scope: String,
    /// Required for `artist_missing` and optional membership scope for
    /// Artist Overview selections.
    pub artist_id: Option<String>,
    /// Image purpose (`front`, `artist_portrait` or `artist_logo`).
    pub purpose: String,
    /// Explicit targets for `targets` scope.
    #[serde(default)]
    pub targets: Vec<TargetInput>,
}

/// Preview request body.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PreviewBody {
    /// Submission shape.
    #[serde(flatten)]
    pub search: SubmitSearchBody,
}

/// Preview counts.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PreviewDto {
    /// Total distinct targets.
    pub total: i64,
    /// Missing primaries.
    pub missing: i64,
    /// Existing primaries.
    pub existing: i64,
    /// Existing manual uploads.
    pub manual: i64,
    /// Locked targets.
    pub locked: i64,
    /// Artist portrait missing (all-missing Artist scope only).
    pub artist_portrait_missing: bool,
    /// Artist portrait locked.
    pub artist_portrait_locked: bool,
}

/// Nightly preview totals for one owner type.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct NightlyOwnerPreviewDto {
    /// Owner kind.
    pub owner_kind: String,
    /// Missing owners.
    pub missing: i64,
    /// Eligible owners.
    pub eligible: i64,
    /// Locked owners.
    pub locked: i64,
    /// Already pending owners.
    pub already_pending: i64,
    /// Deferred owners.
    pub deferred: i64,
    /// Conclusively cached owners.
    pub cached: i64,
}

/// Nightly preview DTO.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct NightlyPreviewDto {
    /// Eligible Artists without a portrait.
    pub artists: i64,
    /// Eligible Releases without a front cover.
    pub releases: i64,
    /// Missing owners neither locked, pending nor conclusively cached;
    /// deferred owners are reported separately and remain eligible for retry.
    pub eligible: i64,
    /// Missing owners with an active owner/purpose lock.
    pub locked: i64,
    /// Missing owners with an active pending/running fill target.
    pub already_pending: i64,
    /// Missing owners with an unexpired deferred/needs-review cache entry.
    pub deferred: i64,
    /// Missing owners with an unexpired conclusive no-match cache entry.
    pub cached: i64,
    /// Preview breakdown by owner type.
    pub owners: Vec<NightlyOwnerPreviewDto>,
    /// Configured combined nightly owner limit.
    pub limit: usize,
    /// Configured nightly local minute-of-day.
    pub minute: i64,
    /// Maximum nightly admission work in minutes.
    pub max_minutes: i64,
}

/// Nightly run result.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct NightlyRunDto {
    /// Newly created batch (or an already completed batch for this local date).
    pub batch: SearchBatchDto,
    /// Number of targets admitted below the configured limit.
    pub admitted: i64,
}

/// One provider in a per-purpose effective order.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ProviderOrderEntryDto {
    /// Provider id.
    pub id: String,
    /// Effective mode.
    pub mode: crate::artwork_providers::ProviderMode,
}

/// Effective provider order for one artwork purpose.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ProviderPurposeOrderDto {
    /// Purpose id.
    pub purpose: String,
    /// Ordered enabled providers.
    pub providers: Vec<ProviderOrderEntryDto>,
}

/// Provider status report.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ProvidersDto {
    /// Ordered effective provider statuses.
    pub providers: Vec<ProviderStatus>,
    /// Effective provider order for each supported artwork purpose.
    pub purpose_orders: Vec<ProviderPurposeOrderDto>,
    /// Shared daily request allowance.
    pub daily_requests: i64,
    /// Brave daily request allowance.
    pub brave_daily_requests: i64,
    /// Nightly owner limit.
    pub nightly_owners: usize,
    /// Nightly local minute-of-day.
    pub nightly_minute: i64,
    /// Maximum nightly admission work in minutes.
    pub nightly_max_minutes: i64,
    /// Maximum candidate downloads per provider.
    pub max_candidates: usize,
}

/// Summary DTO.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SummaryDto {
    /// All Releases where this Artist is main or explicitly credited.
    pub release_count: i64,
    /// Missing cover count.
    pub missing_count: i64,
    /// Existing manual upload count.
    pub manual_count: i64,
    /// Locked cover target count.
    pub locked_count: i64,
    /// Artist portrait missing.
    pub artist_portrait_missing: bool,
    /// Artist portrait locked.
    pub artist_portrait_locked: bool,
}

/// Query parameters.
#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ListQuery {
    /// Maximum rows.
    pub limit: Option<u32>,
    /// Target cursor.
    pub cursor: Option<String>,
    /// Optional image purpose filter.
    pub purpose: Option<String>,
}

/// Search list DTO.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SearchListDto {
    /// Recent batches.
    pub items: Vec<SearchBatchDto>,
}

pub(super) fn purpose_from(value: &str) -> Result<ArtworkPurpose, ApiError> {
    crate::artwork::approved_purpose(value).ok_or_else(|| {
        ApiError::unprocessable(
            "invalid_purpose",
            "purpose must be front, artist_portrait or artist_logo",
        )
    })
}

fn parse_public<K: melodee_domain::public_id::EntityKind>(
    raw: &str,
    what: &'static str,
) -> Result<PublicId<K>, ApiError> {
    PublicId::<K>::parse(raw).map_err(|_| ApiError::invalid_id(what))
}

fn target_from(
    input: &TargetInput,
    default_purpose: ArtworkPurpose,
) -> Result<NewTarget, ApiError> {
    let purpose = input
        .purpose
        .as_deref()
        .map(purpose_from)
        .transpose()?
        .unwrap_or(default_purpose);
    let owner_kind = match input.owner_kind.as_str() {
        "artist" => OwnerKind::Artist,
        "release" => OwnerKind::Release,
        _ => {
            return Err(ApiError::unprocessable(
                "invalid_owner",
                "ownerKind must be artist or release",
            ));
        }
    };
    let owner = match owner_kind {
        OwnerKind::Artist => parse_public::<kind::Artist>(&input.owner_id, "artist")?.as_uuid(),
        OwnerKind::Release => parse_public::<kind::Release>(&input.owner_id, "release")?.as_uuid(),
        _ => unreachable!(),
    };
    let intent = match input.intent.as_str() {
        "fill" => SearchIntent::Fill,
        "replace" => SearchIntent::Replace,
        _ => {
            return Err(ApiError::unprocessable(
                "invalid_intent",
                "intent must be fill or replace",
            ));
        }
    };
    let expected_primary = match (
        input.expected_artwork_id.as_deref(),
        input.expected_revision,
    ) {
        (Some(id), Some(revision)) => Some((
            parse_public::<kind::Artwork>(id, "artwork")?.as_uuid(),
            revision,
        )),
        (None, None) => None,
        _ => {
            return Err(ApiError::unprocessable(
                "invalid_expected",
                "expectedArtworkId and expectedRevision must be supplied together",
            ));
        }
    };
    let expected_additional = match (
        input.expected_additional_artwork_id.as_deref(),
        input.expected_additional_revision,
    ) {
        (Some(id), Some(revision)) => Some((
            parse_public::<kind::Artwork>(id, "artwork")?.as_uuid(),
            revision,
        )),
        (None, None) => None,
        _ => {
            return Err(ApiError::unprocessable(
                "invalid_expected",
                "expectedAdditionalArtworkId and expectedAdditionalRevision must be supplied together",
            ));
        }
    };
    if input.reason.is_some()
        && !matches!(
            input.reason.as_deref(),
            Some("incorrect" | "poor_quality" | "different_image")
        )
    {
        return Err(ApiError::unprocessable(
            "invalid_reason",
            "reason must be incorrect, poor_quality or different_image",
        ));
    }
    Ok(NewTarget {
        owner_kind,
        owner_public_id: owner,
        purpose,
        intent,
        expected_primary,
        expected_additional,
        reason: input.reason.clone(),
    })
}

async fn build_targets(
    state: &AppState,
    authenticated: &Authenticated,
    body: &SubmitSearchBody,
) -> Result<(Vec<NewTarget>, Option<Uuid>, ArtworkPurpose), ApiError> {
    let api = require_capability(state, authenticated, CAPABILITY).await?;
    let purpose = purpose_from(&body.purpose)?;
    let artist_scope = body
        .artist_id
        .as_deref()
        .map(|raw| parse_public::<kind::Artist>(raw, "artist").map(PublicId::as_uuid))
        .transpose()?;
    match body.scope.as_str() {
        "targets" => {
            if body.targets.is_empty() {
                return Err(ApiError::unprocessable(
                    "empty_targets",
                    "at least one target is required",
                ));
            }
            if body.targets.len() > 2_000 {
                return Err(ApiError::unprocessable(
                    "too_many_targets",
                    "one request may submit at most 2,000 targets",
                ));
            }
            let mut targets = Vec::with_capacity(body.targets.len());
            for input in &body.targets {
                targets.push(target_from(input, purpose)?);
            }
            Ok((targets, artist_scope, purpose))
        }
        "artist_missing" => {
            if !body.targets.is_empty() {
                return Err(ApiError::unprocessable(
                    "mixed_scope",
                    "artist_missing cannot include explicit targets",
                ));
            }
            if purpose != ArtworkPurpose::Front {
                return Err(ApiError::unprocessable(
                    "invalid_purpose",
                    "artist_missing targets Release covers only",
                ));
            }
            let Some(artist) = artist_scope else {
                return Err(ApiError::unprocessable(
                    "artist_required",
                    "artistId is required for artist_missing",
                ));
            };
            let targets = artwork_search::artist_missing_targets(api.pool(), artist, purpose)
                .await
                .map_err(ApiError::from_store)?;
            if targets.len() > 10_000 {
                return Err(ApiError::unprocessable(
                    "discography_too_large",
                    "this discography exceeds the 10,000 target bound; run the server-side nightly job",
                ));
            }
            Ok((targets, Some(artist), purpose))
        }
        _ => Err(ApiError::unprocessable(
            "invalid_scope",
            "scope must be targets or artist_missing",
        )),
    }
}

/// `POST /api/v1/admin/artwork-searches/preview`
pub async fn preview(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Json(body): Json<PreviewBody>,
) -> Result<Json<PreviewDto>, ApiError> {
    let api = require_capability(&state, &authenticated, CAPABILITY).await?;
    let (targets, artist_scope, _) = build_targets(&state, &authenticated, &body.search).await?;
    let mut counts = artwork_search::preview_targets(api.pool(), &targets, artist_scope)
        .await
        .map_err(ApiError::from_store)?;
    let mut portrait_missing = false;
    let mut portrait_locked = false;
    if body.search.scope == "artist_missing"
        && let Some(artist) = artist_scope
    {
        let summary = artwork_search::artist_summary(api.pool(), artist, ArtworkPurpose::Front)
            .await
            .map_err(ApiError::from_store)?;
        counts = PreviewCounts {
            total: summary.release_count,
            missing: summary.missing_count,
            existing: summary.release_count.saturating_sub(summary.missing_count),
            manual: summary.manual_count,
            locked: summary.locked_count,
        };
        portrait_missing = summary.artist_portrait_missing;
        portrait_locked = summary.artist_portrait_locked;
    }
    Ok(Json(PreviewDto {
        total: counts.total,
        missing: counts.missing,
        existing: counts.existing,
        manual: counts.manual,
        locked: counts.locked,
        artist_portrait_missing: portrait_missing,
        artist_portrait_locked: portrait_locked,
    }))
}

async fn ensure_batch_job(
    pool: &sqlx::PgPool,
    batch_public: Uuid,
    status: &str,
) -> Result<(), crate::store::StoreError> {
    if !matches!(status, "pending" | "running") {
        return Ok(());
    }
    if crate::store::artwork_search::other_active_batch_job(pool, batch_public, 0).await? {
        return Ok(());
    }
    let job = JobId::generate();
    let payload = serde_json::json!({"batchId": batch_public.hyphenated().to_string()});
    crate::store::jobs::enqueue_with_argument(
        pool,
        job,
        JobKind::ArtworkSearch,
        10,
        &[ResourceClass::Network],
        Timestamp::from_millis(system_now_ms()),
        &payload.to_string(),
    )
    .await?;
    Ok(())
}

/// `POST /api/v1/admin/artwork-searches`
#[allow(clippy::too_many_lines)] // explicit idempotency, target validation and job handoff order
pub async fn submit(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    headers: HeaderMap,
    Json(body): Json<SubmitSearchBody>,
) -> Result<(StatusCode, Json<SearchBatchDto>), ApiError> {
    let api = require_capability(&state, &authenticated, CAPABILITY).await?;
    let idempotency_key = headers
        .get("idempotency-key")
        .and_then(|value| value.to_str().ok())
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned);
    if let Some(key) = &idempotency_key
        && key.len() > 200
    {
        return Err(ApiError::bad_request(
            "invalid_idempotency_key",
            "Idempotency-Key must be at most 200 characters",
        ));
    }
    let deterministic_batch_id = idempotency_key.as_deref().map(|key| {
        let body_bytes = serde_json::to_vec(&body).unwrap_or_default();
        let mut hasher = Sha256::new();
        hasher.update(authenticated.account_public().as_bytes());
        hasher.update(b"\0");
        hasher.update(key.as_bytes());
        hasher.update(b"\0");
        hasher.update(&body_bytes);
        let digest = hasher.finalize();
        let mut bytes = [0_u8; 16];
        bytes.copy_from_slice(&digest[..16]);
        Uuid::from_bytes(bytes)
    });
    if let Some(batch_id) = deterministic_batch_id
        && let Some(existing) = artwork_search::get_batch(api.pool(), batch_id)
            .await
            .map_err(ApiError::from_store)?
    {
        ensure_batch_job(api.pool(), existing.public_id, &existing.status)
            .await
            .map_err(ApiError::from_store)?;
        return Ok((
            StatusCode::ACCEPTED,
            Json(batch_dto(api.pool(), existing).await?),
        ));
    }
    let (targets, artist_scope, purpose) = build_targets(&state, &authenticated, &body).await?;
    let trigger = if targets
        .iter()
        .any(|target| target.intent == SearchIntent::Replace)
    {
        "replacement"
    } else {
        "manual"
    };
    let batch = match artwork_search::create_batch_with_public_id(
        api.pool(),
        &format!("account:{}", authenticated.account_public()),
        trigger,
        if body.scope == "artist_missing" {
            "artist_missing"
        } else {
            "targets"
        },
        artist_scope,
        purpose,
        artist_scope,
        &targets,
        None,
        false,
        i64::try_from(system_now_ms()).unwrap_or(i64::MAX),
        deterministic_batch_id,
    )
    .await
    {
        Ok(batch) => batch,
        Err(error) => {
            if let Some(batch_id) = deterministic_batch_id
                && let Ok(Some(existing)) = artwork_search::get_batch(api.pool(), batch_id).await
            {
                ensure_batch_job(api.pool(), existing.public_id, &existing.status)
                    .await
                    .map_err(ApiError::from_store)?;
                return Ok((
                    StatusCode::ACCEPTED,
                    Json(batch_dto(api.pool(), existing).await?),
                ));
            }
            return Err(api_store_error(error));
        }
    };
    let job = JobId::generate();
    let payload = serde_json::json!({"batchId": batch.public_id.hyphenated().to_string()});
    if let Err(error) = crate::store::jobs::enqueue_with_argument(
        api.pool(),
        job,
        JobKind::ArtworkSearch,
        10,
        &[ResourceClass::Network],
        Timestamp::from_millis(system_now_ms()),
        &payload.to_string(),
    )
    .await
    {
        // Leave the durable batch pending. A replay with the same idempotency
        // key re-enqueues a missing job instead of returning a cancelled batch
        // with no worker path.
        return Err(ApiError::from_store(error));
    }
    Ok((
        StatusCode::ACCEPTED,
        Json(batch_dto(api.pool(), batch).await?),
    ))
}

fn api_store_error(error: StoreError) -> ApiError {
    match error {
        StoreError::RevisionConflict { .. } => ApiError::conflict(
            "stale_artwork",
            "a selected image changed; refresh and retry",
        ),
        StoreError::NotFound => ApiError::not_found("artwork target"),
        other => ApiError::from_store(other),
    }
}

async fn batch_dto(
    pool: &sqlx::PgPool,
    batch: crate::store::artwork_search::SearchBatch,
) -> Result<SearchBatchDto, StoreError> {
    let public = batch.public_id;
    let mut dto = SearchBatchDto::from(batch);
    dto.owner_counts = crate::store::artwork_search::batch_owner_counts(pool, public)
        .await?
        .into_iter()
        .map(SearchOwnerCountDto::from)
        .collect();
    dto.provider_counts = crate::store::artwork_search::batch_provider_counts(pool, public)
        .await?
        .into_iter()
        .map(SearchProviderCountDto::from)
        .collect();
    Ok(dto)
}

/// `GET /api/v1/admin/artwork-searches`
pub async fn list(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
) -> Result<Json<SearchListDto>, ApiError> {
    let api = require_capability(&state, &authenticated, CAPABILITY).await?;
    let batches = artwork_search::list_batches(api.pool(), 25)
        .await
        .map_err(ApiError::from_store)?;
    let mut items = Vec::with_capacity(batches.len());
    for batch in batches {
        items.push(batch_dto(api.pool(), batch).await?);
    }
    Ok(Json(SearchListDto { items }))
}

/// `GET /api/v1/admin/artwork-searches/{search_id}`
pub async fn detail(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(search_id): Path<String>,
    Query(query): Query<ListQuery>,
) -> Result<Json<SearchDetailDto>, ApiError> {
    let api = require_capability(&state, &authenticated, CAPABILITY).await?;
    let search = parse_public::<kind::ArtworkSearch>(&search_id, "artwork search")?;
    let batch = artwork_search::get_batch(api.pool(), search.as_uuid())
        .await
        .map_err(ApiError::from_store)?
        .ok_or_else(|| ApiError::not_found("artwork search"))?;
    let cursor = query
        .cursor
        .as_deref()
        .map(|raw| parse_public::<kind::ArtworkSearch>(raw, "target").map(PublicId::as_uuid))
        .transpose()?;
    let limit = i64::from(query.limit.unwrap_or(50).clamp(1, 200));
    let targets = artwork_search::list_targets(api.pool(), batch.public_id, cursor, limit + 1)
        .await
        .map_err(ApiError::from_store)?;
    let has_more = i64::try_from(targets.len()).unwrap_or(0) > limit;
    let targets = targets
        .into_iter()
        .take(usize::try_from(limit).unwrap_or(50))
        .map(SearchTargetDto::from)
        .collect();
    Ok(Json(SearchDetailDto {
        batch: batch_dto(api.pool(), batch).await?,
        targets,
        has_more,
    }))
}

/// `POST /api/v1/admin/artwork-searches/{search_id}/cancel`
pub async fn cancel(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(search_id): Path<String>,
) -> Result<Json<SearchBatchDto>, ApiError> {
    let api = require_capability(&state, &authenticated, CAPABILITY).await?;
    let search = parse_public::<kind::ArtworkSearch>(&search_id, "artwork search")?;
    let batch = artwork_search::cancel_batch(
        api.pool(),
        search.as_uuid(),
        &format!("account:{}", authenticated.account_public()),
    )
    .await
    .map_err(ApiError::from_store)?
    .ok_or_else(|| ApiError::not_found("artwork search"))?;
    Ok(Json(batch_dto(api.pool(), batch).await?))
}

/// `GET /api/v1/admin/artists/{artist_id}/artwork-summary`
pub async fn artist_summary(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(artist_id): Path<String>,
    Query(query): Query<ListQuery>,
) -> Result<Json<SummaryDto>, ApiError> {
    let api = require_capability(&state, &authenticated, CAPABILITY).await?;
    let artist = parse_public::<kind::Artist>(&artist_id, "artist")?;
    let purpose = query
        .purpose
        .as_deref()
        .map(purpose_from)
        .transpose()?
        .unwrap_or(ArtworkPurpose::Front);
    let summary = artwork_search::artist_summary(api.pool(), artist.as_uuid(), purpose)
        .await
        .map_err(api_store_error)?;
    Ok(Json(SummaryDto {
        release_count: summary.release_count,
        missing_count: summary.missing_count,
        manual_count: summary.manual_count,
        locked_count: summary.locked_count,
        artist_portrait_missing: summary.artist_portrait_missing,
        artist_portrait_locked: summary.artist_portrait_locked,
    }))
}

/// `GET /api/v1/admin/artwork-searches/nightly-preview`
pub async fn nightly_preview(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
) -> Result<Json<NightlyPreviewDto>, ApiError> {
    let api = require_capability(&state, &authenticated, CAPABILITY).await?;
    let settings = ArtworkRemoteSettings::from_env().map_err(|_| {
        ApiError::unprocessable(
            "invalid_configuration",
            "artwork provider configuration is invalid",
        )
    })?;
    let (artist_key, release_key) =
        if settings.mode("musicbrainz") == crate::artwork_providers::ProviderMode::Disabled {
            (
                Some(settings.nightly_evidence_key(ArtworkPurpose::ArtistPortrait)),
                Some(settings.nightly_evidence_key(ArtworkPurpose::Front)),
            )
        } else {
            (None, None)
        };
    let artist_prefix = settings.nightly_evidence_prefix(ArtworkPurpose::ArtistPortrait);
    let release_prefix = settings.nightly_evidence_prefix(ArtworkPurpose::Front);
    let preview = artwork_search::nightly_preview_counts_with_cache(
        api.pool(),
        artist_key.as_deref(),
        release_key.as_deref(),
        Some(&artist_prefix),
        Some(&release_prefix),
    )
    .await
    .map_err(ApiError::from_store)?;
    Ok(Json(NightlyPreviewDto {
        artists: preview.artists,
        releases: preview.releases,
        eligible: preview.eligible,
        locked: preview.locked,
        already_pending: preview.already_pending,
        deferred: preview.deferred,
        cached: preview.cached,
        owners: preview
            .owners
            .into_iter()
            .map(|owner| NightlyOwnerPreviewDto {
                owner_kind: owner.owner_kind,
                missing: owner.missing,
                eligible: owner.eligible,
                locked: owner.locked,
                already_pending: owner.already_pending,
                deferred: owner.deferred,
                cached: owner.cached,
            })
            .collect(),
        limit: settings.nightly_owners,
        minute: settings.nightly_minute,
        max_minutes: settings.nightly_max_minutes,
    }))
}

/// `POST /api/v1/admin/artwork-searches/nightly-run`
pub async fn nightly_run(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
) -> Result<(StatusCode, Json<NightlyRunDto>), ApiError> {
    let api = require_capability(&state, &authenticated, CAPABILITY).await?;
    let settings = ArtworkRemoteSettings::from_env().map_err(|_| {
        ApiError::unprocessable(
            "invalid_configuration",
            "artwork provider configuration is invalid",
        )
    })?;
    if let Some(active) = artwork_search::active_nightly_batch(api.pool())
        .await
        .map_err(ApiError::from_store)?
        && let Some(batch) = artwork_search::get_batch(api.pool(), active)
            .await
            .map_err(ApiError::from_store)?
    {
        return Ok((
            StatusCode::ACCEPTED,
            Json(NightlyRunDto {
                batch: batch_dto(api.pool(), batch).await?,
                admitted: 0,
            }),
        ));
    }
    let (artist_key, release_key) =
        if settings.mode("musicbrainz") == crate::artwork_providers::ProviderMode::Disabled {
            (
                Some(settings.nightly_evidence_key(ArtworkPurpose::ArtistPortrait)),
                Some(settings.nightly_evidence_key(ArtworkPurpose::Front)),
            )
        } else {
            (None, None)
        };
    let artist_prefix = settings.nightly_evidence_prefix(ArtworkPurpose::ArtistPortrait);
    let release_prefix = settings.nightly_evidence_prefix(ArtworkPurpose::Front);
    let (targets, next_artist, next_release, _) = artwork_search::nightly_targets_with_cache(
        api.pool(),
        settings.nightly_owners,
        artist_key.as_deref(),
        release_key.as_deref(),
        Some(&artist_prefix),
        Some(&release_prefix),
    )
    .await
    .map_err(ApiError::from_store)?;
    let admitted = i64::try_from(targets.len()).unwrap_or(i64::MAX);
    let batch = artwork_search::create_batch(
        api.pool(),
        &format!("account:{}", authenticated.account_public()),
        "nightly",
        "nightly_missing",
        None,
        ArtworkPurpose::Front,
        None,
        &targets,
        None,
        false,
        i64::try_from(system_now_ms()).unwrap_or(i64::MAX),
    )
    .await
    .map_err(ApiError::from_store)?;
    let _ = artwork_search::save_nightly_cursors(api.pool(), next_artist, next_release).await;
    let job = JobId::generate();
    let payload = serde_json::json!({"batchId": batch.public_id.hyphenated().to_string()});
    crate::store::jobs::enqueue_with_argument(
        api.pool(),
        job,
        JobKind::ArtworkSearch,
        10,
        &[ResourceClass::Network],
        Timestamp::from_millis(system_now_ms()),
        &payload.to_string(),
    )
    .await
    .map_err(ApiError::from_store)?;
    Ok((
        StatusCode::ACCEPTED,
        Json(NightlyRunDto {
            batch: batch_dto(api.pool(), batch).await?,
            admitted,
        }),
    ))
}

/// `GET /api/v1/admin/artwork-providers`
pub async fn providers(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
) -> Result<Json<ProvidersDto>, ApiError> {
    let api = require_capability(&state, &authenticated, CAPABILITY).await?;
    let settings = ArtworkRemoteSettings::from_env().map_err(|_| {
        ApiError::unprocessable(
            "invalid_configuration",
            "artwork provider configuration is invalid",
        )
    })?;
    let mut providers = settings.status();
    let now_ms = i64::try_from(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |duration| duration.as_millis()),
    )
    .unwrap_or(i64::MAX);
    for provider in &mut providers {
        if crate::store::artwork_search::provider_credentials_blocked(
            api.pool(),
            &provider.id,
            now_ms,
        )
        .await
        .unwrap_or(false)
        {
            provider.ready = false;
            provider.reason = "credentials rejected";
        }
    }
    let purpose_orders = [
        ArtworkPurpose::Front,
        ArtworkPurpose::ArtistPortrait,
        ArtworkPurpose::ArtistLogo,
    ]
    .into_iter()
    .map(|purpose| ProviderPurposeOrderDto {
        purpose: purpose.as_str().to_owned(),
        providers: settings
            .ordered_for(purpose)
            .into_iter()
            .map(|(id, mode)| ProviderOrderEntryDto {
                id: id.to_owned(),
                mode,
            })
            .collect(),
    })
    .collect();
    Ok(Json(ProvidersDto {
        providers,
        purpose_orders,
        daily_requests: settings.daily_requests,
        brave_daily_requests: settings.brave_daily_requests,
        nightly_owners: settings.nightly_owners,
        nightly_minute: settings.nightly_minute,
        nightly_max_minutes: settings.nightly_max_minutes,
        max_candidates: settings.max_candidates,
    }))
}

/// Lock request.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LockBody {
    /// Purpose.
    pub purpose: String,
    /// Reason.
    pub reason: String,
}

fn lock_target(owner_kind: &str, owner_id: &str) -> Result<(OwnerKind, Uuid), ApiError> {
    match owner_kind {
        "artist" => Ok((
            OwnerKind::Artist,
            parse_public::<kind::Artist>(owner_id, "artist")?.as_uuid(),
        )),
        "release" => Ok((
            OwnerKind::Release,
            parse_public::<kind::Release>(owner_id, "release")?.as_uuid(),
        )),
        _ => Err(ApiError::unprocessable(
            "invalid_owner",
            "owner kind must be artist or release",
        )),
    }
}

/// `POST /api/v1/admin/artworks/{owner_kind}/{owner_id}/lock`
pub async fn lock(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path((owner_kind, owner_id)): Path<(String, String)>,
    Json(body): Json<LockBody>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let api = require_capability(&state, &authenticated, CAPABILITY).await?;
    let (kind, owner) = lock_target(&owner_kind, &owner_id)?;
    let purpose = purpose_from(&body.purpose)?;
    artwork_search::lock_artwork(
        api.pool(),
        kind,
        owner,
        purpose,
        &format!("account:{}", authenticated.account_public()),
        &body.reason,
    )
    .await
    .map_err(ApiError::from_store)?;
    crate::store::operations::audit(
        api.pool(),
        &format!("account:{}", authenticated.account_public()),
        "artwork.lock",
        &format!("{owner_kind}:{owner_id}:{}", purpose.as_str()),
        "operator locked artwork purpose",
    )
    .await
    .map_err(ApiError::from_store)?;
    Ok(Json(
        serde_json::json!({"locked": true, "purpose": purpose.as_str()}),
    ))
}

/// `DELETE /api/v1/admin/artworks/{owner_kind}/{owner_id}/lock`
pub async fn unlock(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path((owner_kind, owner_id)): Path<(String, String)>,
    Query(query): Query<ListQuery>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let api = require_capability(&state, &authenticated, CAPABILITY).await?;
    let (kind, owner) = lock_target(&owner_kind, &owner_id)?;
    let purpose = purpose_from(query.purpose.as_deref().unwrap_or("front"))?;
    artwork_search::unlock_artwork(
        api.pool(),
        kind,
        owner,
        purpose,
        &format!("account:{}", authenticated.account_public()),
    )
    .await
    .map_err(ApiError::from_store)?;
    Ok(Json(
        serde_json::json!({"locked": false, "purpose": purpose.as_str()}),
    ))
}

/// One owner-scoped exclusion DTO.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ArtworkExclusionDto {
    /// Public exclusion id.
    pub id: String,
    /// Image purpose.
    pub purpose: String,
    /// Original digest, when known.
    pub content_digest: Option<String>,
    /// Visual fingerprint, when known.
    pub visual_fingerprint: Option<String>,
    /// Reason.
    pub reason: String,
    /// Created epoch ms.
    pub created_at_millis: i64,
    /// Revoked epoch ms.
    pub revoked_at_millis: Option<i64>,
}

/// Exclusion list DTO.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ArtworkExclusionListDto {
    /// Exclusions for this owner, newest first.
    pub items: Vec<ArtworkExclusionDto>,
}

/// Proposed identity evidence DTO.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ArtworkIdentityResolutionDto {
    /// Resolver id.
    pub provider: String,
    /// Metadata fingerprint the evidence was computed from.
    pub metadata_fingerprint: String,
    /// Evidence status.
    pub status: String,
    /// Proposed `MusicBrainz` Artist id.
    pub artist_mbid: Option<String>,
    /// Proposed `MusicBrainz` Release id.
    pub release_mbid: Option<String>,
    /// Proposed `MusicBrainz` Release Group id.
    pub release_group_mbid: Option<String>,
    /// Proposed Wikidata entity id.
    pub wikidata_qid: Option<String>,
    /// Safe evidence text.
    pub evidence: String,
    /// Expiry epoch milliseconds.
    pub expires_at_millis: i64,
}

/// Current proposed identity evidence, if any.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ArtworkIdentityStateDto {
    /// Resolution, or null when no resolver evidence exists.
    pub resolution: Option<ArtworkIdentityResolutionDto>,
}

/// `GET /api/v1/admin/artworks/{owner_kind}/{owner_id}/identity`
pub async fn identity(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path((owner_kind, owner_id)): Path<(String, String)>,
) -> Result<Json<ArtworkIdentityStateDto>, ApiError> {
    let api = require_capability(&state, &authenticated, CAPABILITY).await?;
    let (kind, owner) = lock_target(&owner_kind, &owner_id)?;
    let resolution = crate::store::artwork_identity::current(api.pool(), kind.as_str(), owner)
        .await
        .map_err(ApiError::from_store)?
        .map(|row| ArtworkIdentityResolutionDto {
            provider: row.provider,
            metadata_fingerprint: row.metadata_fingerprint,
            status: row.status,
            artist_mbid: row.artist_mbid,
            release_mbid: row.release_mbid,
            release_group_mbid: row.release_group_mbid,
            wikidata_qid: row.wikidata_qid,
            evidence: row.evidence,
            expires_at_millis: row.expires_at_ms,
        });
    Ok(Json(ArtworkIdentityStateDto { resolution }))
}

/// `GET /api/v1/admin/artworks/{owner_kind}/{owner_id}/exclusions`
pub async fn list_exclusions(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path((owner_kind, owner_id)): Path<(String, String)>,
) -> Result<Json<ArtworkExclusionListDto>, ApiError> {
    let api = require_capability(&state, &authenticated, CAPABILITY).await?;
    let (kind, owner) = lock_target(&owner_kind, &owner_id)?;
    let items = artwork_search::list_exclusions(api.pool(), kind, owner)
        .await
        .map_err(ApiError::from_store)?;
    Ok(Json(ArtworkExclusionListDto {
        items: items
            .into_iter()
            .map(|item| ArtworkExclusionDto {
                id: item.public_id.hyphenated().to_string(),
                purpose: item.purpose,
                content_digest: item.content_digest,
                visual_fingerprint: item.visual_fingerprint,
                reason: item.reason,
                created_at_millis: item.created_at_ms,
                revoked_at_millis: item.revoked_at_ms,
            })
            .collect(),
    }))
}

/// `DELETE /api/v1/admin/artworks/{owner_kind}/{owner_id}/exclusions/{exclusion_id}`
pub async fn revoke_exclusion(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path((owner_kind, owner_id, exclusion_id)): Path<(String, String, String)>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let api = require_capability(&state, &authenticated, CAPABILITY).await?;
    let (kind, owner) = lock_target(&owner_kind, &owner_id)?;
    let exclusion = parse_public::<kind::ArtworkSearch>(&exclusion_id, "exclusion")?;
    let revoked = artwork_search::revoke_exclusion(
        api.pool(),
        exclusion.as_uuid(),
        kind,
        owner,
        &format!("account:{}", authenticated.account_public()),
    )
    .await
    .map_err(ApiError::from_store)?;
    if !revoked {
        return Err(ApiError::not_found("artwork exclusion"));
    }
    Ok(Json(serde_json::json!({"revoked": true})))
}

/// Restore request.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RestoreBody {
    /// Retained artwork public id to restore.
    pub artwork_id: String,
    /// Current expected primary id.
    pub expected_artwork_id: String,
    /// Current expected primary revision.
    pub expected_revision: i32,
}

/// `POST /api/v1/admin/artworks/{owner_kind}/{owner_id}/restore`
#[allow(clippy::too_many_lines)] // explicit branch order and input breadth
pub async fn restore(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path((owner_kind, owner_id)): Path<(String, String)>,
    Json(body): Json<RestoreBody>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let api = require_capability(&state, &authenticated, CAPABILITY).await?;
    let (kind, owner) = lock_target(&owner_kind, &owner_id)?;
    let target = parse_public::<kind::Artwork>(&body.artwork_id, "artwork")?;
    let expected = parse_public::<kind::Artwork>(&body.expected_artwork_id, "artwork")?;
    let row: Option<(Uuid, String, String, String, i64, String)> = sqlx::query_as(
        "SELECT public_id, source_kind, purpose, media_type, storage_volume_id, relative_path \
         FROM artwork WHERE public_id = $1 AND owner_kind = $2 AND owner_public_id = $3 \
           AND role = 'primary' AND retired_at IS NOT NULL",
    )
    .bind(target.as_uuid())
    .bind(kind.as_str())
    .bind(owner)
    .fetch_optional(api.pool())
    .await
    .map_err(|error| ApiError::from_store(StoreError::Database(error)))?;
    let Some((_, source_kind, purpose, media_type, volume_id, relative_path)) = row else {
        return Err(ApiError::not_found("retained artwork revision"));
    };
    let current = artwork_search::current_primary(
        api.pool(),
        kind,
        owner,
        ArtworkPurpose::parse(&purpose).unwrap_or(ArtworkPurpose::Front),
    )
    .await
    .map_err(ApiError::from_store)?;
    if current
        .as_ref()
        .map(|(id, revision, _, _)| (*id, *revision))
        != Some((expected.as_uuid(), body.expected_revision))
    {
        return Err(ApiError::conflict(
            "stale_artwork",
            "the current primary changed; refresh before restoring",
        ));
    }
    let volume = api
        .volumes()
        .get(volume_id)
        .ok_or_else(|| ApiError::unavailable("the artwork's storage volume is not mounted"))?;
    let original = volume
        .read_object(&relative_path)
        .map_err(|_| ApiError::unavailable("the retained artwork original is unreadable"))?;
    let media_type_for_prepare = media_type.clone();
    let prepared = tokio::task::spawn_blocking(move || {
        crate::artwork::prepare_catalog_upload(&original, &media_type_for_prepare)
    })
    .await
    .map_err(|error| ApiError::internal(format!("artwork worker failed: {error}")))?
    .map_err(|error| ApiError::unprocessable("invalid_artwork", error.to_string()))?;
    let (volume_id, destination) = api
        .volumes()
        .writable()
        .ok_or_else(|| ApiError::unavailable("no writable storage volume is mounted"))?;
    let destination = destination.clone();
    let purpose = ArtworkPurpose::parse(&purpose).unwrap_or(ArtworkPurpose::Front);
    let old_id = target.as_uuid();
    let old_reference = old_id.hyphenated().to_string();
    let outcome = crate::artwork::import_classified(
        api.pool(),
        &destination,
        volume_id,
        kind,
        owner,
        &prepared,
        &source_kind,
        crate::artwork::ArtworkRole::Primary,
        purpose,
        crate::artwork::PublicationExpectation::ReplacePrimary {
            public_id: expected,
            revision: body.expected_revision,
        },
        Some(crate::artwork::PublicationProvenance {
            provider: "restore",
            entity_kind: Some(kind.as_str()),
            external_id: None,
            provider_image_id: None,
            source_reference: Some(&old_reference),
            attribution: None,
            decision_evidence: Some("operator restored retained revision"),
            policy_version: "artwork-policy-v1",
            match_confidence: Some("operator"),
        }),
        None,
        Timestamp::from_millis(system_now_ms()),
    )
    .await
    .map_err(|error| ApiError::internal(error.to_string()))?;
    match outcome {
        crate::artwork::PublicationOutcome::Published(record) => {
            crate::store::operations::audit(
                api.pool(),
                &format!("account:{}", authenticated.account_public()),
                "artwork.restore",
                &format!("{owner_kind}:{owner_id}"),
                &format!(
                    "restored={} revision={}",
                    record.public_id.to_hyphenated(),
                    record.revision
                ),
            )
            .await
            .map_err(ApiError::from_store)?;
            Ok(Json(serde_json::json!({
                "id": record.public_id.to_hyphenated().clone(),
                "revision": record.revision
            })))
        }
        crate::artwork::PublicationOutcome::Stale { reason } => {
            Err(ApiError::conflict("stale_artwork", reason))
        }
        crate::artwork::PublicationOutcome::AlreadySatisfied => Err(ApiError::conflict(
            "stale_artwork",
            "the owner already has the expected current image",
        )),
    }
}
