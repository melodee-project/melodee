//! Persisted Track quality assessment API (V24/S2-04).

use axum::Json;
use axum::extract::{Extension, Path, Query, State};
use melodee_domain::public_id::kind;
use serde::{Deserialize, Serialize};

use super::{ApiError, Authenticated, path_id, require_capability};
use crate::http::AppState;
use crate::store::quality;
use melodee_domain::quality::QualityPolicy;

const CAPABILITY: &str = "admin_catalog";

/// Assessment DTO.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AssessmentDto {
    /// Assessment coverage: `current` or `missing`.
    pub coverage: String,
    /// Assessment public id, when present.
    pub id: Option<String>,
    /// Assessment revision.
    pub revision: Option<i32>,
    /// Policy revision.
    pub policy_revision: Option<i32>,
    /// MQS-M score.
    pub metadata_score: Option<i32>,
    /// AQS score.
    pub audio_score: Option<i32>,
    /// Combined score.
    pub combined_score: Option<i32>,
    /// Metadata freshness.
    pub metadata_status: Option<String>,
    /// Audio freshness.
    pub audio_status: Option<String>,
    /// Audio integrity eligibility.
    pub eligible: Option<bool>,
    /// Compact evidence mask.
    pub evidence_mask: Option<i64>,
    /// Concerns.
    pub flags: Vec<String>,
    /// Assessed epoch milliseconds.
    pub assessed_at_millis: Option<i64>,
}

/// `GET /api/v1/admin/tracks/{track_id}/quality`
pub async fn track_quality(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(track_id): Path<String>,
) -> Result<Json<AssessmentDto>, ApiError> {
    let api = require_capability(&state, &authenticated, CAPABILITY).await?;
    let track = path_id::<kind::Track>(&track_id, "track")?;
    let exists: Option<(i32,)> =
        sqlx::query_as("SELECT 1 FROM track WHERE public_id = $1 AND retired_at IS NULL")
            .bind(track.as_uuid())
            .fetch_optional(api.pool())
            .await
            .map_err(|error| ApiError::from_store(crate::StoreError::Database(error)))?;
    if exists.is_none() {
        return Err(ApiError::not_found("track"));
    }
    let assessment = quality::current(api.pool(), track)
        .await
        .map_err(ApiError::from_store)?;
    Ok(Json(match assessment {
        Some(value) => AssessmentDto {
            coverage: "current".to_owned(),
            id: Some(value.public_id.to_hyphenated()),
            revision: Some(value.revision),
            policy_revision: Some(value.policy_revision),
            metadata_score: value.metadata_score,
            audio_score: value.audio_score,
            combined_score: value.combined_score,
            metadata_status: Some(value.metadata_status),
            audio_status: Some(value.audio_status),
            eligible: Some(value.eligible),
            evidence_mask: Some(value.evidence_mask),
            flags: value.flags,
            assessed_at_millis: Some(value.assessed_at_ms),
        },
        None => AssessmentDto {
            coverage: "missing".to_owned(),
            id: None,
            revision: None,
            policy_revision: None,
            metadata_score: None,
            audio_score: None,
            combined_score: None,
            metadata_status: None,
            audio_status: None,
            eligible: None,
            evidence_mask: None,
            flags: Vec::new(),
            assessed_at_millis: None,
        },
    }))
}

/// Reassess query.
#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ReassessQuery {
    /// Maximum assessments to rewrite.
    pub limit: Option<i64>,
}

/// Reassessment result.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ReassessDto {
    /// Stale assessments scanned.
    pub scanned: u64,
    /// Assessments rewritten.
    pub reassessed: u64,
    /// Tracks skipped or failed.
    pub failed: u64,
}

/// `POST /api/v1/admin/quality/reassess`
pub async fn reassess(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Query(query): Query<ReassessQuery>,
) -> Result<Json<ReassessDto>, ApiError> {
    let api = require_capability(&state, &authenticated, CAPABILITY).await?;
    let report = quality::reassess_stale(
        api.pool(),
        &QualityPolicy::reference(),
        query.limit.unwrap_or(100),
        melodee_domain::reporting::Timestamp::from_millis(super::system_now_ms()),
        None,
    )
    .await
    .map_err(ApiError::from_store)?;
    crate::store::operations::record_audit(
        api.pool(),
        &authenticated.account_public(),
        "quality.reassess",
        "quality_assessment",
        &format!(
            "scanned={} reassessed={} failed={}",
            report.scanned, report.reassessed, report.failed
        ),
    )
    .await
    .map_err(ApiError::from_store)?;
    Ok(Json(ReassessDto {
        scanned: report.scanned,
        reassessed: report.reassessed,
        failed: report.failed,
    }))
}

/// `GET /api/v1/admin/quality/calibration`
pub async fn calibration(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
) -> Result<Json<crate::calibration::CalibrationReport>, ApiError> {
    let _api = require_capability(&state, &authenticated, CAPABILITY).await?;
    Ok(Json(crate::calibration::run_reference()))
}

/// `GET /api/v1/admin/legacy/track-fields`
pub async fn legacy_track_fields(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
) -> Result<Json<crate::legacy::InventoryResponse>, ApiError> {
    let _api = require_capability(&state, &authenticated, CAPABILITY).await?;
    Ok(Json(crate::legacy::InventoryResponse {
        inventory_version: crate::legacy::INVENTORY_VERSION,
        fields: crate::legacy::TRACK_FIELDS,
    }))
}

/// `POST /api/v1/admin/legacy/preview`
pub async fn legacy_preview(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Json(export): Json<crate::legacy_import::LegacyExport>,
) -> Result<Json<crate::legacy_import::LegacyPreview>, ApiError> {
    let _api = require_capability(&state, &authenticated, CAPABILITY).await?;
    crate::legacy_import::preview(&export)
        .map(Json)
        .map_err(|error| ApiError::unprocessable("invalid_legacy_export", error.to_string()))
}

/// `POST /api/v1/admin/legacy/reconcile`
pub async fn legacy_reconcile(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Json(export): Json<crate::legacy_import::LegacyExport>,
) -> Result<Json<crate::store::legacy::ReconcileReport>, ApiError> {
    let api = require_capability(&state, &authenticated, CAPABILITY).await?;
    let preview = crate::legacy_import::preview(&export)
        .map_err(|error| ApiError::unprocessable("invalid_legacy_export", error.to_string()))?;
    crate::store::legacy::reconcile(api.pool(), &preview.accepted)
        .await
        .map(Json)
        .map_err(ApiError::from_store)
}
