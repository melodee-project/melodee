//! HTTP handlers for Artist-to-Artist relationships (ADR-0063).
//!
//! Listener read route:
//! - `GET /api/v1/artists/{artist_id}/relationships` (verified relationships only)
//!
//! Catalog-admin routes:
//! - `GET /api/v1/admin/artists/{artist_id}/relationships` (all statuses + evidence)
//! - `POST /api/v1/admin/artists/{artist_id}/relationships` (create relationship + evidence)
//! - `PATCH /api/v1/admin/artist-relationships/{relationship_id}` (edit / verify / reject)
//! - `DELETE /api/v1/admin/artist-relationships/{relationship_id}` (remove relationship)

use axum::Json;
use axum::extract::{Extension, Path, State};
use axum::http::StatusCode;
use melodee_domain::artist_relationship::{
    EvidenceSourceKind, PartialDate, RelationshipType, VerificationStatus,
};
use melodee_domain::public_id::kind;
use serde::{Deserialize, Serialize};

use crate::http::AppState;
use crate::store::artist_relationships::{
    self, ArtistRelationshipView, CreateRelationshipInput, RelationshipEvidenceRow,
    UpdateRelationshipInput,
};
use crate::store::catalog;

use super::{ApiError, Authenticated, path_id, require_capability};

const CAPABILITY: &str = "admin_catalog";

/// Wire representation of one provenance evidence row.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RelationshipEvidenceJson {
    /// Evidence source kind.
    pub source_kind: String,
    /// Optional external/import reference.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_ref: Option<String>,
    /// Human-readable evidence summary.
    pub evidence_summary: String,
    /// Optional confidence marker.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub confidence: Option<String>,
    /// Optional actor who recorded the evidence.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub recorded_by: Option<String>,
    /// Creation timestamp in epoch milliseconds.
    pub created_at_millis: i64,
}

impl From<RelationshipEvidenceRow> for RelationshipEvidenceJson {
    fn from(row: RelationshipEvidenceRow) -> Self {
        Self {
            source_kind: row.source_kind,
            source_ref: row.source_ref,
            evidence_summary: row.evidence_summary,
            confidence: row.confidence,
            recorded_by: row.recorded_by,
            created_at_millis: row.created_at_millis,
        }
    }
}

/// Wire representation of one Artist Relationship.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ArtistRelationshipJson {
    /// Stable public UUID.
    pub id: String,
    /// `"outgoing"`, `"incoming"`, or `"symmetric"`.
    pub direction: String,
    /// Canonical relationship type token.
    pub relationship_type: String,
    /// Human-readable directional label.
    pub label: String,
    /// Source Artist public UUID.
    pub source_artist_id: String,
    /// Target Artist public UUID.
    pub target_artist_id: String,
    /// Related Artist public UUID (from the queried Artist's perspective).
    pub related_artist_id: String,
    /// Related Artist display name.
    pub related_artist_name: String,
    /// Whether the related Artist is retired.
    pub related_artist_retired: bool,
    /// Optional start year.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub start_year: Option<i16>,
    /// Optional start month.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub start_month: Option<i16>,
    /// Optional start day.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub start_day: Option<i16>,
    /// Optional end year.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub end_year: Option<i16>,
    /// Optional end month.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub end_month: Option<i16>,
    /// Optional end day.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub end_day: Option<i16>,
    /// Whether the relationship has ended.
    pub ended: bool,
    /// Verification status (`unverified`, `verified`, `rejected`).
    pub verification_status: String,
    /// Optional actor who last verified/rejected the relationship.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub verified_by: Option<String>,
    /// Optional verification timestamp in epoch milliseconds.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub verified_at_millis: Option<i64>,
    /// Optional notes.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
    /// Creation timestamp in epoch milliseconds.
    pub created_at_millis: i64,
    /// Update timestamp in epoch milliseconds.
    pub updated_at_millis: i64,
    /// Attached evidence rows (present on admin reads).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub evidence: Option<Vec<RelationshipEvidenceJson>>,
}

impl ArtistRelationshipJson {
    fn from_view(view: ArtistRelationshipView, include_evidence: bool) -> Self {
        Self {
            id: view.public_id.to_hyphenated(),
            direction: view.direction,
            relationship_type: view.relationship_type,
            label: view.label,
            source_artist_id: view.source_artist_id.to_hyphenated(),
            target_artist_id: view.target_artist_id.to_hyphenated(),
            related_artist_id: view.related_artist_id.to_hyphenated(),
            related_artist_name: view.related_artist_name,
            related_artist_retired: view.related_artist_retired,
            start_year: view.start.year,
            start_month: view.start.month,
            start_day: view.start.day,
            end_year: view.end.year,
            end_month: view.end.month,
            end_day: view.end.day,
            ended: view.ended,
            verification_status: view.verification_status,
            verified_by: view.verified_by,
            verified_at_millis: view.verified_at_millis,
            notes: view.notes,
            created_at_millis: view.created_at_millis,
            updated_at_millis: view.updated_at_millis,
            evidence: include_evidence.then(|| view.evidence.into_iter().map(Into::into).collect()),
        }
    }
}

/// Response list wrapper for Artist Relationships.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ArtistRelationshipList {
    /// Relationships touching the queried Artist.
    pub items: Vec<ArtistRelationshipJson>,
}

/// Request body for `POST /api/v1/admin/artists/{artist_id}/relationships`.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateArtistRelationshipBody {
    /// Related Artist public UUID.
    pub related_artist_id: String,
    /// Direction from the path Artist's perspective: `"outgoing"` (default) or `"incoming"`.
    #[serde(default = "default_direction")]
    pub direction: String,
    /// Relationship type token (`member_of`, `backing_band_of`, etc.).
    pub relationship_type: String,
    /// Optional start year.
    pub start_year: Option<i16>,
    /// Optional start month.
    pub start_month: Option<i16>,
    /// Optional start day.
    pub start_day: Option<i16>,
    /// Optional end year.
    pub end_year: Option<i16>,
    /// Optional end month.
    pub end_month: Option<i16>,
    /// Optional end day.
    pub end_day: Option<i16>,
    /// Whether the relationship has ended.
    #[serde(default)]
    pub ended: bool,
    /// Initial verification status (defaults to `"unverified"`).
    pub verification_status: Option<String>,
    /// Optional notes.
    pub notes: Option<String>,
    /// Provenance evidence source kind (defaults to `"admin"`).
    pub evidence_source_kind: Option<String>,
    /// Optional provenance source reference.
    pub evidence_source_ref: Option<String>,
    /// Optional human-readable evidence summary (0..=2000 chars).
    #[serde(default)]
    pub evidence_summary: Option<String>,
    /// Optional evidence confidence.
    pub evidence_confidence: Option<String>,
}

fn default_direction() -> String {
    "outgoing".to_owned()
}

/// Request body for `PATCH /api/v1/admin/artist-relationships/{relationship_id}`.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateArtistRelationshipBody {
    /// Optional start year (set `updateDates: true` to modify dates).
    pub start_year: Option<i16>,
    /// Optional start month.
    pub start_month: Option<i16>,
    /// Optional start day.
    pub start_day: Option<i16>,
    /// Optional end year.
    pub end_year: Option<i16>,
    /// Optional end month.
    pub end_month: Option<i16>,
    /// Optional end day.
    pub end_day: Option<i16>,
    /// When `true`, replaces start/end partial dates with the provided values.
    #[serde(default)]
    pub update_dates: bool,
    /// Optional ended flag update.
    pub ended: Option<bool>,
    /// Optional verification status (`unverified`, `verified`, `rejected`).
    pub verification_status: Option<String>,
    /// Optional notes update.
    pub notes: Option<String>,
    /// Optional additional evidence summary to append.
    pub append_evidence_summary: Option<String>,
    /// Optional evidence source kind for appended evidence.
    pub append_evidence_source_kind: Option<String>,
    /// Optional evidence source ref for appended evidence.
    pub append_evidence_source_ref: Option<String>,
}

/// `GET /api/v1/artists/{artist_id}/relationships`
pub async fn list_verified(
    State(state): State<AppState>,
    Path(artist_id): Path<String>,
) -> Result<Json<ArtistRelationshipList>, ApiError> {
    let api = state
        .api()
        .ok_or_else(|| ApiError::unavailable("native API is not configured"))?;
    let requested = path_id::<kind::Artist>(&artist_id, "artist")?;
    let resolved = catalog::resolve_artist_public_id(api.pool(), requested)
        .await
        .map_err(ApiError::from_store)?
        .ok_or_else(|| ApiError::not_found("artist"))?;
    let rows = artist_relationships::list_for_artist(api.pool(), resolved, true, false)
        .await
        .map_err(ApiError::from_store)?;
    Ok(Json(ArtistRelationshipList {
        items: rows
            .into_iter()
            .map(|r| ArtistRelationshipJson::from_view(r, false))
            .collect(),
    }))
}

/// `GET /api/v1/admin/artists/{artist_id}/relationships`
pub async fn admin_list(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(artist_id): Path<String>,
) -> Result<Json<ArtistRelationshipList>, ApiError> {
    let api = require_capability(&state, &authenticated, CAPABILITY).await?;
    let requested = path_id::<kind::Artist>(&artist_id, "artist")?;
    let resolved = catalog::resolve_artist_public_id(api.pool(), requested)
        .await
        .map_err(ApiError::from_store)?
        .ok_or_else(|| ApiError::not_found("artist"))?;
    let rows = artist_relationships::list_for_artist(api.pool(), resolved, false, true)
        .await
        .map_err(ApiError::from_store)?;
    Ok(Json(ArtistRelationshipList {
        items: rows
            .into_iter()
            .map(|r| ArtistRelationshipJson::from_view(r, true))
            .collect(),
    }))
}

/// `POST /api/v1/admin/artists/{artist_id}/relationships`
pub async fn admin_create(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(artist_id): Path<String>,
    Json(body): Json<CreateArtistRelationshipBody>,
) -> Result<(StatusCode, Json<ArtistRelationshipJson>), ApiError> {
    let api = require_capability(&state, &authenticated, CAPABILITY).await?;
    let path_artist = path_id::<kind::Artist>(&artist_id, "artist")?;
    let related_artist = path_id::<kind::Artist>(&body.related_artist_id, "relatedArtistId")?;

    // Resolve any Phase 1 merge redirects transparently before creating the relationship.
    let resolved_path = catalog::resolve_artist_public_id(api.pool(), path_artist)
        .await
        .map_err(ApiError::from_store)?
        .ok_or_else(|| ApiError::not_found("artist"))?;
    let resolved_related = catalog::resolve_artist_public_id(api.pool(), related_artist)
        .await
        .map_err(ApiError::from_store)?
        .ok_or_else(|| ApiError::not_found("relatedArtist"))?;

    let (source_artist_id, target_artist_id) = match body.direction.trim() {
        "outgoing" | "symmetric" => (resolved_path, resolved_related),
        "incoming" => (resolved_related, resolved_path),
        other => {
            return Err(ApiError::unprocessable(
                "invalid_direction",
                format!("direction must be 'outgoing' or 'incoming', got '{other}'"),
            ));
        }
    };

    let relationship_type = RelationshipType::parse(&body.relationship_type)
        .map_err(|msg| ApiError::unprocessable("invalid_relationship_type", msg))?;
    let verification_status = match body.verification_status.as_deref() {
        Some(s) => VerificationStatus::parse(s)
            .map_err(|msg| ApiError::unprocessable("invalid_verification_status", msg))?,
        None => VerificationStatus::Unverified,
    };
    let evidence_source_kind = match body.evidence_source_kind.as_deref() {
        Some(s) => EvidenceSourceKind::parse(s)
            .map_err(|msg| ApiError::unprocessable("invalid_evidence_source_kind", msg))?,
        None => EvidenceSourceKind::Admin,
    };

    let input = CreateRelationshipInput {
        source_artist_id,
        target_artist_id,
        relationship_type,
        start: PartialDate {
            year: body.start_year,
            month: body.start_month,
            day: body.start_day,
        },
        end: PartialDate {
            year: body.end_year,
            month: body.end_month,
            day: body.end_day,
        },
        ended: body.ended,
        verification_status,
        notes: body.notes,
        evidence_source_kind,
        evidence_source_ref: body.evidence_source_ref,
        evidence_summary: body.evidence_summary.unwrap_or_default(),
        evidence_confidence: body.evidence_confidence,
    };
    let created = artist_relationships::create_relationship(
        api.pool(),
        &input,
        &authenticated.account_public(),
    )
    .await
    .map_err(ApiError::from_store)?;

    Ok((
        StatusCode::CREATED,
        Json(ArtistRelationshipJson::from_view(created, true)),
    ))
}

/// `PATCH /api/v1/admin/artist-relationships/{relationship_id}`
pub async fn admin_update(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(relationship_id): Path<String>,
    Json(body): Json<UpdateArtistRelationshipBody>,
) -> Result<Json<ArtistRelationshipJson>, ApiError> {
    let api = require_capability(&state, &authenticated, CAPABILITY).await?;
    let rel_id = path_id::<kind::ArtistRelationship>(&relationship_id, "relationship")?;

    let verification_status = match body.verification_status.as_deref() {
        Some(s) => Some(
            VerificationStatus::parse(s)
                .map_err(|msg| ApiError::unprocessable("invalid_verification_status", msg))?,
        ),
        None => None,
    };
    let append_kind = match body.append_evidence_source_kind.as_deref() {
        Some(s) => Some(
            EvidenceSourceKind::parse(s)
                .map_err(|msg| ApiError::unprocessable("invalid_evidence_source_kind", msg))?,
        ),
        None => None,
    };

    let patch = UpdateRelationshipInput {
        start: body.update_dates.then_some(PartialDate {
            year: body.start_year,
            month: body.start_month,
            day: body.start_day,
        }),
        end: body.update_dates.then_some(PartialDate {
            year: body.end_year,
            month: body.end_month,
            day: body.end_day,
        }),
        ended: body.ended,
        verification_status,
        notes: body.notes.map(Some),
        append_evidence_summary: body.append_evidence_summary,
        append_evidence_source_kind: append_kind,
        append_evidence_source_ref: body.append_evidence_source_ref,
        automated_enrichment: false,
    };
    let updated = artist_relationships::update_relationship(
        api.pool(),
        rel_id,
        &patch,
        &authenticated.account_public(),
    )
    .await
    .map_err(ApiError::from_store)?;
    Ok(Json(ArtistRelationshipJson::from_view(updated, true)))
}

/// `DELETE /api/v1/admin/artist-relationships/{relationship_id}`
pub async fn admin_delete(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(relationship_id): Path<String>,
) -> Result<StatusCode, ApiError> {
    let api = require_capability(&state, &authenticated, CAPABILITY).await?;
    let rel_id = path_id::<kind::ArtistRelationship>(&relationship_id, "relationship")?;
    artist_relationships::delete_relationship(api.pool(), rel_id, &authenticated.account_public())
        .await
        .map_err(ApiError::from_store)?;
    Ok(StatusCode::NO_CONTENT)
}
