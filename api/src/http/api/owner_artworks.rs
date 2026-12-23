//! Authenticated owner-artwork inventory and detail reads (PROD-06).
//!
//! Requires `admin_catalog`. Reads are bounded, scoped by explicit owner identity
//! and expose only metadata plus a volume-relative path; an absolute filesystem
//! path is never returned. Original source rows and generated derivatives are
//! reported distinctly.

use axum::Json;
use axum::extract::{Extension, Path, Query, State};
use melodee_domain::public_id::{PublicId, kind};
use serde::{Deserialize, Serialize};
use sqlx::types::Uuid;

use super::{ApiError, Authenticated, ListResponse, path_id, require_capability};
use crate::http::AppState;
use crate::store::artworks::{self, OWNER_KINDS};

const CAPABILITY: &str = "admin_catalog";

/// One artwork revision.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct OwnerArtworkDto {
    /// Artwork public id.
    pub id: String,
    /// Owner kind (`artist`, `release` or `track`).
    pub owner_kind: String,
    /// Owner public id.
    pub owner_id: String,
    /// Per-owner revision.
    pub revision: i32,
    /// Artwork role (`primary` or `additional`, ADR-0054).
    pub role: String,
    /// Image purpose (`front`, `artist_portrait`, `artist_logo`, ...).
    pub purpose: String,
    /// Original source kind (`upload` or `provider`).
    pub source_kind: String,
    /// Original content digest.
    pub content_digest: String,
    /// Original width.
    pub width: u32,
    /// Original height.
    pub height: u32,
    /// Original media type.
    pub media_type: String,
    /// Original byte size.
    pub byte_size: i64,
    /// Storage Volume public id.
    pub storage_volume_id: Option<String>,
    /// Volume-relative path (never absolute).
    pub relative_path: String,
    /// Creation epoch milliseconds.
    pub created_at_millis: i64,
    /// Retirement epoch milliseconds, when superseded.
    pub retired_at_millis: Option<i64>,
    /// Whether this is the owner's current revision.
    pub current: bool,
    /// Whether this row is the authoritative original source.
    pub original: bool,
    /// Number of delivery derivatives.
    pub derivative_count: i64,
    /// Provider/local provenance, when recorded.
    pub provenance: Option<OwnerArtworkProvenanceDto>,
}

/// Compact provenance for one artwork revision.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct OwnerArtworkProvenanceDto {
    /// Provider or local origin label.
    pub provider: String,
    /// Typed entity kind.
    pub entity_kind: Option<String>,
    /// External entity id.
    pub external_id: Option<String>,
    /// Provider-side image id.
    pub provider_image_id: Option<String>,
    /// Source reference.
    pub source_reference: Option<String>,
    /// Attribution text.
    pub attribution: Option<String>,
    /// Decision evidence.
    pub decision_evidence: Option<String>,
    /// Policy version.
    pub policy_version: String,
    /// Match confidence.
    pub match_confidence: Option<String>,
}

impl From<artworks::OwnerArtworkRow> for OwnerArtworkDto {
    fn from(row: artworks::OwnerArtworkRow) -> Self {
        Self {
            id: row.public_id.to_hyphenated(),
            owner_kind: row.owner_kind,
            owner_id: row.owner_id.hyphenated().to_string(),
            revision: row.revision,
            role: row.role,
            purpose: row.purpose,
            source_kind: row.source_kind,
            content_digest: row.content_digest,
            width: row.width,
            height: row.height,
            media_type: row.media_type,
            byte_size: row.byte_size,
            storage_volume_id: row.storage_volume_id.map(PublicId::to_hyphenated),
            relative_path: row.relative_path,
            created_at_millis: row.created_at_ms,
            retired_at_millis: row.retired_at_ms,
            current: row.current,
            original: true,
            derivative_count: row.variant_count,
            provenance: row.provenance.map(|provenance| OwnerArtworkProvenanceDto {
                provider: provenance.provider,
                entity_kind: provenance.entity_kind,
                external_id: provenance.external_id,
                provider_image_id: provenance.provider_image_id,
                source_reference: provenance.source_reference,
                attribution: provenance.attribution,
                decision_evidence: provenance.decision_evidence,
                policy_version: provenance.policy_version,
                match_confidence: provenance.match_confidence,
            }),
        }
    }
}

/// One derivative.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ArtworkVariantDto {
    /// Deterministic derivative recipe.
    pub recipe: String,
    /// Width.
    pub width: u32,
    /// Height.
    pub height: u32,
    /// Stored format.
    pub format: String,
    /// Derivative digest.
    pub content_digest: String,
    /// Derivative byte size.
    pub byte_size: i64,
    /// Storage Volume public id.
    pub storage_volume_id: Option<String>,
    /// Volume-relative path (never absolute).
    pub relative_path: String,
    /// Creation epoch milliseconds.
    pub created_at_millis: i64,
}

/// Artwork detail.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct OwnerArtworkDetailDto {
    /// Original metadata.
    #[serde(flatten)]
    pub artwork: OwnerArtworkDto,
    /// Bounded delivery derivatives.
    pub derivatives: Vec<ArtworkVariantDto>,
}

/// Inventory query.
#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ArtworkListQuery {
    /// Optional owner kind filter.
    pub owner_kind: Option<String>,
    /// Optional authoritative current-primary projection (`primary`).
    pub current: Option<String>,
    /// Optional role filter (`primary` or `additional`).
    pub role: Option<String>,
    /// Optional owner public id filter.
    pub owner_id: Option<String>,
    /// Page size (1-100, default 25).
    pub limit: Option<u32>,
    /// Opaque cursor (artwork public id).
    pub cursor: Option<String>,
}

/// `GET /api/v1/admin/artworks`
pub async fn list(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Query(query): Query<ArtworkListQuery>,
) -> Result<Json<ListResponse<OwnerArtworkDto>>, ApiError> {
    let api = require_capability(&state, &authenticated, CAPABILITY).await?;
    let max_limit = super::max_page_size();
    let limit = query.limit.unwrap_or_else(super::default_page_size);
    if limit == 0 || limit > max_limit {
        return Err(ApiError::bad_request(
            "invalid_page",
            format!("limit must be between 1 and {max_limit}"),
        ));
    }
    if let Some(kind) = query.owner_kind.as_deref()
        && !OWNER_KINDS.contains(&kind)
    {
        return Err(ApiError::bad_request(
            "invalid_owner_kind",
            format!("ownerKind must be one of {}", OWNER_KINDS.join(", ")),
        ));
    }
    if let Some(role) = query.role.as_deref()
        && !matches!(role, "primary" | "additional")
    {
        return Err(ApiError::bad_request(
            "invalid_role",
            "role must be primary or additional",
        ));
    }
    let owner_id = query
        .owner_id
        .as_deref()
        .map(Uuid::parse_str)
        .transpose()
        .map_err(|_| ApiError::bad_request("invalid_owner", "ownerId is not a valid id"))?;
    let after = query
        .cursor
        .as_deref()
        .map(|value| path_id::<kind::Artwork>(value, "cursor"))
        .transpose()?;
    if let Some(current) = query.current.as_deref() {
        if current != "primary" {
            return Err(ApiError::bad_request(
                "invalid_current",
                "current must be primary",
            ));
        }
        if after.is_some() {
            return Err(ApiError::bad_request(
                "invalid_current",
                "current cannot be combined with cursor",
            ));
        }
        let kind = query.owner_kind.as_deref().ok_or_else(|| {
            ApiError::bad_request("invalid_current", "current requires ownerKind")
        })?;
        let owner = owner_id
            .ok_or_else(|| ApiError::bad_request("invalid_current", "current requires ownerId"))?;
        let rows = artworks::current_primary_owner_artwork(api.pool(), kind, owner)
            .await
            .map_err(ApiError::from_store)?
            .into_iter()
            .collect::<Vec<_>>();
        return Ok(Json(ListResponse {
            items: rows.into_iter().map(OwnerArtworkDto::from).collect(),
            next_cursor: None,
        }));
    }
    let mut rows = artworks::list_owner_artworks(
        api.pool(),
        query.owner_kind.as_deref(),
        owner_id,
        query.role.as_deref(),
        i64::from(limit) + 1,
        after,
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
        items: rows.into_iter().map(OwnerArtworkDto::from).collect(),
        next_cursor,
    }))
}

/// `GET /api/v1/admin/artworks/{artwork_id}`
pub async fn detail(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(artwork_id): Path<String>,
) -> Result<Json<OwnerArtworkDetailDto>, ApiError> {
    let api = require_capability(&state, &authenticated, CAPABILITY).await?;
    let artwork = path_id::<kind::Artwork>(&artwork_id, "artwork")?;
    let row = artworks::artwork_detail(api.pool(), artwork)
        .await
        .map_err(ApiError::from_store)?
        .ok_or_else(|| ApiError::not_found("artwork"))?;
    Ok(Json(OwnerArtworkDetailDto {
        artwork: OwnerArtworkDto::from(row.artwork),
        derivatives: row
            .variants
            .into_iter()
            .map(|variant| ArtworkVariantDto {
                recipe: variant.recipe,
                width: variant.width,
                height: variant.height,
                format: variant.format,
                content_digest: variant.content_digest,
                byte_size: variant.byte_size,
                storage_volume_id: variant.storage_volume_id.map(PublicId::to_hyphenated),
                relative_path: variant.relative_path,
                created_at_millis: variant.created_at_ms,
            })
            .collect(),
    }))
}
