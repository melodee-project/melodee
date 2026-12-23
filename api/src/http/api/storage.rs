//! Administrative storage volume controls and safe cross-volume moves (S2-02).

use axum::Json;
use axum::extract::{Extension, Path, Query, State};
use axum::http::StatusCode;
use melodee_domain::public_id::{PublicId, kind};
use melodee_domain::reporting::Timestamp;
use serde::{Deserialize, Serialize};
use sqlx::types::Uuid;

use super::{ApiError, Authenticated, ListResponse, path_id, require_capability};
use crate::http::AppState;
use crate::storage_lifecycle::{self, LifecycleError};
use crate::store::storage::{self as storage_store, StoredVolumeStatus};

const CAPABILITY: &str = "admin_storage";

/// Volume DTO.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct VolumeDto {
    /// Public id.
    pub id: String,
    /// Name.
    pub name: String,
    /// Kind.
    pub kind: String,
    /// Mount path.
    pub mount_path: String,
    /// Status.
    pub status: String,
    /// Owner epoch used for conditional updates.
    pub owner_epoch: i64,
    /// Placement priority.
    pub priority: i32,
    /// Free-space reserve.
    pub min_free_bytes: u64,
}

impl From<storage_store::VolumeRecord> for VolumeDto {
    fn from(volume: storage_store::VolumeRecord) -> Self {
        Self {
            id: volume.public_id.to_hyphenated(),
            name: volume.name,
            kind: volume.kind,
            mount_path: volume.mount_path,
            status: volume.status,
            owner_epoch: volume.owner_epoch,
            priority: volume.priority,
            min_free_bytes: volume.min_free_bytes,
        }
    }
}

/// Volume inventory summary.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct VolumeInventoryDto {
    /// Location records attached to the volume.
    pub locations: i64,
    /// Sum of location byte sizes.
    pub bytes: i64,
    /// Staged locations.
    pub staged: i64,
    /// Published locations.
    pub published: i64,
    /// Verified locations.
    pub verified: i64,
    /// Failed locations.
    pub failed: i64,
}

/// Complete volume detail.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct VolumeDetailDto {
    /// Published volume record.
    #[serde(flatten)]
    pub volume: VolumeDto,
    /// Authoritative location inventory.
    pub inventory: VolumeInventoryDto,
}

/// Volume control body.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VolumeControlBody {
    /// `active`, `locked` or `missing`.
    pub status: String,
    /// Placement priority.
    pub priority: i32,
    /// Free-space reserve.
    #[serde(default)]
    pub min_free_bytes: u64,
    /// Owner epoch the caller read.
    pub expected_owner_epoch: i64,
}

/// Move body.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MoveBody {
    /// Target volume public id.
    pub target_volume_id: String,
    /// Target volume owner epoch the caller read.
    pub target_owner_epoch: i64,
}

/// Move response.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct MoveDto {
    /// New location generation.
    pub generation: i32,
    /// Target relative path.
    pub relative_path: String,
    /// Whether the old object was reclaimed immediately.
    pub old_reclaimed: bool,
}

/// `GET /api/v1/admin/storage/volumes`
pub async fn list_volumes(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
) -> Result<Json<Vec<VolumeDto>>, ApiError> {
    let api = require_capability(&state, &authenticated, CAPABILITY).await?;
    let volumes = storage_store::volumes(api.pool())
        .await
        .map_err(ApiError::from_store)?;
    Ok(Json(volumes.into_iter().map(VolumeDto::from).collect()))
}

/// `GET /api/v1/admin/storage/volumes/{volume_id}`
pub async fn volume_detail(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(volume_id): Path<String>,
) -> Result<Json<VolumeDetailDto>, ApiError> {
    let api = require_capability(&state, &authenticated, CAPABILITY).await?;
    let volume = path_id::<kind::StorageVolume>(&volume_id, "volume")?;
    let (record, inventory) = storage_store::volume_detail(api.pool(), volume)
        .await
        .map_err(ApiError::from_store)?
        .ok_or_else(|| ApiError::not_found("volume"))?;
    Ok(Json(VolumeDetailDto {
        volume: VolumeDto::from(record),
        inventory: VolumeInventoryDto {
            locations: inventory.locations,
            bytes: inventory.bytes,
            staged: inventory.staged,
            published: inventory.published,
            verified: inventory.verified,
            failed: inventory.failed,
        },
    }))
}

/// `PUT /api/v1/admin/storage/volumes/{volume_id}`
pub async fn update_volume(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(volume_id): Path<String>,
    Json(body): Json<VolumeControlBody>,
) -> Result<Json<VolumeDto>, ApiError> {
    let api = require_capability(&state, &authenticated, CAPABILITY).await?;
    let volume = path_id::<kind::StorageVolume>(&volume_id, "volume")?;
    let status = parse_status(&body.status)?;
    storage_store::update_volume_control(
        api.pool(),
        volume,
        status,
        body.priority,
        body.min_free_bytes,
        body.expected_owner_epoch,
    )
    .await
    .map_err(ApiError::from_store)?;
    crate::store::operations::record_audit(
        api.pool(),
        &authenticated.account_public(),
        "storage.volume.update",
        &volume.to_hyphenated(),
        &format!(
            "status={} priority={} min_free={}",
            body.status, body.priority, body.min_free_bytes
        ),
    )
    .await
    .map_err(ApiError::from_store)?;
    let updated = storage_store::volumes(api.pool())
        .await
        .map_err(ApiError::from_store)?
        .into_iter()
        .find(|candidate| candidate.public_id == volume)
        .ok_or_else(|| ApiError::not_found("volume"))?;
    Ok(Json(VolumeDto::from(updated)))
}

/// `POST /api/v1/admin/storage/assets/{asset_id}/move`
pub async fn move_asset(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(asset_id): Path<String>,
    Json(body): Json<MoveBody>,
) -> Result<Json<MoveDto>, ApiError> {
    let api = require_capability(&state, &authenticated, CAPABILITY).await?;
    let asset: PublicId<kind::MediaAsset> = path_id::<kind::MediaAsset>(&asset_id, "asset")?;
    let target_public = path_id::<kind::StorageVolume>(&body.target_volume_id, "volume")?;
    let target_id = storage_store::volume_id(api.pool(), target_public)
        .await
        .map_err(ApiError::from_store)?
        .ok_or_else(|| ApiError::not_found("volume"))?;
    let asset_id = storage_store::asset_key(api.pool(), asset)
        .await
        .map_err(ApiError::from_store)?
        .ok_or_else(|| ApiError::not_found("asset"))?;
    let source_facts = storage_store::asset_storage(api.pool(), asset_id)
        .await
        .map_err(ApiError::from_store)?
        .ok_or_else(|| ApiError::not_found("asset"))?;
    let source = api
        .volumes()
        .get(source_facts.volume_id)
        .ok_or_else(|| ApiError::unavailable("the source volume is not mounted"))?;
    let target = api
        .volumes()
        .get(target_id)
        .ok_or_else(|| ApiError::unavailable("the target volume is not mounted"))?;
    let volume_record = storage_store::volumes(api.pool())
        .await
        .map_err(ApiError::from_store)?
        .into_iter()
        .find(|volume| volume.id == target_id)
        .ok_or_else(|| ApiError::not_found("volume"))?;
    if u64::try_from(body.target_owner_epoch).ok() != Some(target.owner_epoch()) {
        return Err(ApiError::conflict(
            "owner_epoch_conflict",
            "target volume owner epoch changed; refresh and retry",
        ));
    }
    let outcome = storage_lifecycle::move_asset(
        api.pool(),
        source,
        target_id,
        target,
        asset_id,
        target.owner_epoch(),
        volume_record.min_free_bytes,
        Timestamp::from_millis(super::system_now_ms()),
        None,
    )
    .await
    .map_err(lifecycle_error)?;
    crate::store::operations::record_audit(
        api.pool(),
        &authenticated.account_public(),
        "storage.asset.move",
        &asset.to_hyphenated(),
        &format!(
            "from_volume={} target_volume={} generation={}",
            source_facts.volume_id,
            target_public.to_hyphenated(),
            outcome.generation
        ),
    )
    .await
    .map_err(ApiError::from_store)?;
    Ok(Json(MoveDto {
        generation: outcome.generation,
        relative_path: outcome.target.relative_path,
        old_reclaimed: outcome.old_reclaimed,
    }))
}

fn parse_status(value: &str) -> Result<StoredVolumeStatus, ApiError> {
    match value {
        "active" => Ok(StoredVolumeStatus::Active),
        "locked" => Ok(StoredVolumeStatus::Locked),
        "missing" => Ok(StoredVolumeStatus::Missing),
        _ => Err(ApiError::bad_request(
            "invalid_status",
            "status must be active, locked or missing",
        )),
    }
}

fn lifecycle_error(error: LifecycleError) -> ApiError {
    match error {
        LifecycleError::VolumeUnavailable { .. } | LifecycleError::InsufficientCapacity { .. } => {
            ApiError::unavailable(error.to_string())
        }
        LifecycleError::Store(store) => ApiError::from_store(store),
        other => ApiError::unprocessable("storage_move_failed", other.to_string()),
    }
}

/// Move-job body.
#[derive(Debug, Clone, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MoveJobBody {
    /// Target volume public id.
    pub target_volume_id: String,
}

/// Queued job response.
#[derive(Debug, Clone, serde::Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct MoveJobDto {
    /// Public job id.
    pub job_id: String,
    /// Queue state.
    pub state: String,
}

/// `POST /api/v1/admin/storage/assets/{asset_id}/move-jobs`
pub async fn enqueue_move(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(asset_id): Path<String>,
    Json(body): Json<MoveJobBody>,
) -> Result<(StatusCode, Json<MoveJobDto>), ApiError> {
    let api = require_capability(&state, &authenticated, CAPABILITY).await?;
    let asset = path_id::<kind::MediaAsset>(&asset_id, "asset")?;
    let target = path_id::<kind::StorageVolume>(&body.target_volume_id, "volume")?;
    let _asset_key = crate::store::storage::asset_key(api.pool(), asset)
        .await
        .map_err(ApiError::from_store)?
        .ok_or_else(|| ApiError::not_found("asset"))?;
    let target_record = crate::store::storage::volumes(api.pool())
        .await
        .map_err(ApiError::from_store)?
        .into_iter()
        .find(|volume| volume.public_id == target)
        .ok_or_else(|| ApiError::not_found("volume"))?;
    if target_record.status != "active" {
        return Err(ApiError::conflict(
            "volume_not_active",
            "the target volume does not accept writes",
        ));
    }
    let job = melodee_domain::jobs::JobId::generate();
    let payload = serde_json::json!({
        "action": "move",
        "asset": asset.to_hyphenated(),
        "target": target.to_hyphenated(),
        "targetOwnerEpoch": target_record.owner_epoch,
    })
    .to_string();
    crate::store::jobs::enqueue_with_argument(
        api.pool(),
        job,
        melodee_domain::jobs::JobKind::Publish,
        0,
        &[],
        Timestamp::from_millis(super::system_now_ms()),
        &payload,
    )
    .await
    .map_err(ApiError::from_store)?;
    crate::store::operations::record_audit(
        api.pool(),
        &authenticated.account_public(),
        "storage.asset.move_job",
        &asset.to_hyphenated(),
        &format!("target_volume={}", target.to_hyphenated()),
    )
    .await
    .map_err(ApiError::from_store)?;
    Ok((
        StatusCode::ACCEPTED,
        Json(MoveJobDto {
            job_id: job.public_id().to_hyphenated(),
            state: "queued".to_owned(),
        }),
    ))
}

/// `POST /api/v1/admin/storage/assets/{asset_id}/quarantine`
pub async fn quarantine_asset(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(asset_id): Path<String>,
) -> Result<StatusCode, ApiError> {
    let api = require_capability(&state, &authenticated, CAPABILITY).await?;
    let asset = path_id::<kind::MediaAsset>(&asset_id, "asset")?;
    let key = storage_store::asset_key(api.pool(), asset)
        .await
        .map_err(ApiError::from_store)?
        .ok_or_else(|| ApiError::not_found("asset"))?;
    storage_store::set_asset_quarantine(
        api.pool(),
        key.raw(),
        true,
        Timestamp::from_millis(super::system_now_ms()),
    )
    .await
    .map_err(ApiError::from_store)?;
    crate::store::operations::record_audit(
        api.pool(),
        &authenticated.account_public(),
        "storage.asset.quarantine",
        &asset.to_hyphenated(),
        "quarantined",
    )
    .await
    .map_err(ApiError::from_store)?;
    Ok(StatusCode::NO_CONTENT)
}

/// `POST /api/v1/admin/storage/assets/{asset_id}/release-quarantine`
pub async fn release_quarantine(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(asset_id): Path<String>,
) -> Result<StatusCode, ApiError> {
    let api = require_capability(&state, &authenticated, CAPABILITY).await?;
    let asset = path_id::<kind::MediaAsset>(&asset_id, "asset")?;
    let key = storage_store::asset_key(api.pool(), asset)
        .await
        .map_err(ApiError::from_store)?
        .ok_or_else(|| ApiError::not_found("asset"))?;
    storage_store::set_asset_quarantine(
        api.pool(),
        key.raw(),
        false,
        Timestamp::from_millis(super::system_now_ms()),
    )
    .await
    .map_err(ApiError::from_store)?;
    crate::store::operations::record_audit(
        api.pool(),
        &authenticated.account_public(),
        "storage.asset.quarantine.release",
        &asset.to_hyphenated(),
        "released",
    )
    .await
    .map_err(ApiError::from_store)?;
    Ok(StatusCode::NO_CONTENT)
}

/// Administrative Storage Asset inventory query.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AssetInventoryQuery {
    /// Page size (default 50, max 100).
    pub limit: Option<u32>,
    /// Last asset id from the previous page.
    pub cursor: Option<String>,
    /// Storage Volume public id.
    pub volume: Option<String>,
    /// Media format.
    pub format: Option<String>,
    /// `available`, `quarantined` or `unavailable`.
    pub availability: Option<String>,
    /// Exact location integrity state.
    pub integrity: Option<String>,
    /// Preferred asset status.
    pub preferred: Option<bool>,
    /// Quarantine status.
    pub quarantined: Option<bool>,
    /// Active Track asset lock.
    pub locked: Option<bool>,
    /// Canonical Track public id.
    pub track: Option<String>,
    /// Inclusive creation lower bound.
    pub from_millis: Option<i64>,
    /// Exclusive creation upper bound.
    pub to_millis: Option<i64>,
}

/// One sanitized Storage Asset inventory row.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
#[allow(clippy::struct_excessive_bools)] // independent operational flags
pub struct AssetInventoryDto {
    /// Asset public id.
    pub id: String,
    /// Canonical Track public id.
    pub track_id: String,
    /// Media format.
    pub media_format: String,
    /// Digest algorithm.
    pub digest_algorithm: String,
    /// Content digest.
    pub content_digest: String,
    /// Storage Volume public id.
    pub storage_volume_id: Option<String>,
    /// Safe relative path.
    pub relative_path: Option<String>,
    /// Byte size.
    pub byte_size: i64,
    /// Duration.
    pub duration_ms: Option<i64>,
    /// Sample rate.
    pub sample_rate_hz: Option<i32>,
    /// Channel count.
    pub channel_count: Option<i16>,
    /// Bitrate.
    pub bitrate_kbps: Option<i32>,
    /// Lifecycle state.
    pub lifecycle_state: String,
    /// Current location state.
    pub location_state: Option<String>,
    /// Whether the asset is the Track's preferred asset.
    pub preferred: bool,
    /// Whether the asset is quarantined.
    pub quarantined: bool,
    /// Whether an active asset lock exists.
    pub locked: bool,
    /// Database-recorded availability; not a fresh filesystem probe.
    pub available: bool,
    /// Creation time.
    pub created_at_ms: i64,
    /// Current location creation time.
    pub location_created_at_ms: Option<i64>,
    /// Last verification time.
    pub verified_at_ms: Option<i64>,
    /// Quarantine time.
    pub quarantined_at_ms: Option<i64>,
}

/// `GET /api/v1/admin/storage/assets`
#[allow(clippy::too_many_lines)] // filter validation + pagination mapping
pub async fn list_assets(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Query(query): Query<AssetInventoryQuery>,
) -> Result<Json<ListResponse<AssetInventoryDto>>, ApiError> {
    let api = require_capability(&state, &authenticated, CAPABILITY).await?;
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
        .map_err(|_| ApiError::bad_request("invalid_cursor", "cursor is not a valid asset id"))?;
    if let Some(availability) = query.availability.as_deref()
        && !matches!(availability, "available" | "quarantined" | "unavailable")
    {
        return Err(ApiError::bad_request(
            "invalid_availability",
            "availability must be available, quarantined or unavailable",
        ));
    }
    if let Some(integrity) = query.integrity.as_deref()
        && !matches!(
            integrity,
            "staged" | "published" | "verified" | "failed" | "moving" | "retired" | "reclaimed"
        )
    {
        return Err(ApiError::bad_request(
            "invalid_integrity",
            "unknown location integrity state",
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
                "asset timestamps must be non-negative",
            ));
        }
    }
    let volume = query
        .volume
        .as_deref()
        .map(|value| path_id::<kind::StorageVolume>(value, "volume"))
        .transpose()?
        .map(PublicId::as_uuid);
    let track = query
        .track
        .as_deref()
        .map(|value| path_id::<kind::Track>(value, "track"))
        .transpose()?
        .map(PublicId::as_uuid);
    let page = storage_store::list_assets(
        api.pool(),
        storage_store::AssetInventoryFilter {
            limit: i64::from(limit),
            cursor,
            volume,
            format: query.format.as_deref(),
            availability: query.availability.as_deref(),
            integrity: query.integrity.as_deref(),
            preferred: query.preferred,
            quarantined: query.quarantined,
            locked: query.locked,
            track,
            from_ms: query.from_millis,
            to_ms: query.to_millis,
        },
    )
    .await
    .map_err(ApiError::from_store)?;
    let items = page
        .items
        .into_iter()
        .map(|item| {
            let available = item.location_state.as_deref() == Some("verified");
            AssetInventoryDto {
                id: item.public_id.to_hyphenated(),
                track_id: item.track.to_hyphenated(),
                media_format: item.media_format,
                digest_algorithm: item.digest_algorithm,
                content_digest: item.content_digest,
                storage_volume_id: item.volume.map(PublicId::to_hyphenated),
                relative_path: item.relative_path,
                byte_size: item.byte_size,
                duration_ms: item.duration_ms,
                sample_rate_hz: item.sample_rate_hz,
                channel_count: item.channel_count,
                bitrate_kbps: item.bitrate_kbps,
                lifecycle_state: item.lifecycle_state,
                location_state: item.location_state,
                preferred: item.preferred,
                quarantined: item.quarantined,
                locked: item.locked,
                available,
                created_at_ms: item.created_at_ms,
                location_created_at_ms: item.location_created_at_ms,
                verified_at_ms: item.verified_at_ms,
                quarantined_at_ms: item.quarantined_at_ms,
            }
        })
        .collect();
    let next_cursor = page.next_cursor.map(PublicId::to_hyphenated);
    Ok(Json(ListResponse { items, next_cursor }))
}

/// One safe inbound-directory entry.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct InboundEntryDto {
    /// File or directory name (never an absolute path).
    pub name: String,
    /// `file`, `directory` or `symlink`.
    pub kind: String,
    /// Size for regular files.
    pub size: Option<u64>,
    /// Last modification epoch milliseconds.
    pub modified_at_ms: Option<u64>,
}

/// Inbound browse query.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InboundQuery {
    /// Storage Volume public id.
    pub volume: String,
    /// Relative directory below the volume root.
    pub path: Option<String>,
    /// Maximum entries (1..=200).
    pub limit: Option<u32>,
}

struct InboundLocation {
    volume: PublicId<kind::StorageVolume>,
    inbound_root: std::path::PathBuf,
    relative: String,
    path: std::path::PathBuf,
    kind: &'static str,
}

async fn resolve_inbound_location(
    api: &crate::http::api::NativeApi,
    volume_id: &str,
    path: Option<&str>,
    allow_file: bool,
) -> Result<Option<InboundLocation>, ApiError> {
    let public = path_id::<kind::StorageVolume>(volume_id, "volume")?;
    let record = storage_store::volumes(api.pool())
        .await
        .map_err(ApiError::from_store)?
        .into_iter()
        .find(|record| record.public_id == public)
        .ok_or_else(|| ApiError::not_found("volume"))?;
    let volume = api
        .volumes()
        .get(record.id)
        .ok_or_else(|| ApiError::unavailable("the volume is not mounted"))?;
    let relative = path.unwrap_or_default();
    if relative.len() > 1000
        || relative.contains('\0')
        || relative.starts_with('/')
        || relative.split('/').any(|part| part == "..")
    {
        return Err(ApiError::bad_request(
            "invalid_path",
            "path must be a bounded relative directory",
        ));
    }
    let inbound_root = match crate::job_handlers::resolve_inbound_root(volume.root()) {
        Ok(path) => path,
        Err("job.source.missing") => return Ok(None),
        Err(reason) => return Err(ApiError::internal(reason.to_owned())),
    };
    let requested = if relative.is_empty() {
        inbound_root.clone()
    } else {
        inbound_root.join(relative)
    };
    let requested = requested
        .canonicalize()
        .map_err(|_| ApiError::bad_request("invalid_path", "the directory does not exist"))?;
    if !requested.starts_with(&inbound_root) {
        return Err(ApiError::bad_request(
            "invalid_path",
            "path must remain inside the inbound area",
        ));
    }
    let metadata = std::fs::metadata(&requested)
        .map_err(|_| ApiError::bad_request("invalid_path", "the directory does not exist"))?;
    let kind = if metadata.is_dir() {
        "directory"
    } else if metadata.is_file() {
        "file"
    } else {
        return Err(ApiError::bad_request(
            "invalid_path",
            "path must remain inside the inbound area",
        ));
    };
    if !allow_file && kind != "directory" {
        return Err(ApiError::bad_request(
            "invalid_path",
            "path must remain inside the inbound area",
        ));
    }
    let relative = requested
        .strip_prefix(&inbound_root)
        .map_err(|_| {
            ApiError::bad_request("invalid_path", "path must remain inside the inbound area")
        })?
        .components()
        .map(|component| component.as_os_str().to_string_lossy().into_owned())
        .filter(|component| !component.is_empty())
        .collect::<Vec<_>>()
        .join("/");
    Ok(Some(InboundLocation {
        volume: public,
        inbound_root,
        relative,
        path: requested,
        kind,
    }))
}

/// Inbound operator action request body.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InboundActionBody {
    /// Storage Volume public id.
    pub volume: String,
    /// Relative directory path below the inbound root.
    pub path: String,
    /// Action: `retry`, `ignore` or `unignore`.
    pub action: String,
    /// Optional operator reason (used by `ignore`).
    pub reason: Option<String>,
    /// Optional metadata override object (used by `metadata`).
    pub metadata: Option<serde_json::Value>,
}

/// Inbound operator action result.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct InboundActionDto {
    /// Volume public id.
    pub volume: String,
    /// Normalized inbound-relative path.
    pub path: String,
    /// Action performed.
    pub action: String,
    /// Enqueued ingest job public id for `retry`, when created.
    pub job_id: Option<String>,
    /// Current content signature of the path.
    pub signature: String,
    /// Whether the path is now ignored.
    pub ignored: bool,
}

/// `POST /api/v1/admin/storage/inbound/actions`
///
/// Capability-gated operator action for a stuck inbound path (ADR-0094).
/// `retry` enqueues ordinary ingest and refreshes watcher state; `ignore`
/// marks the path skipped without deleting media; `unignore` clears scan state
/// so the watcher re-discovers it.
pub async fn inbound_action(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Json(body): Json<InboundActionBody>,
) -> Result<Json<InboundActionDto>, ApiError> {
    let api = require_capability(&state, &authenticated, CAPABILITY).await?;
    let _ = require_capability(&state, &authenticated, "admin_catalog").await?;
    let volume = path_id::<kind::StorageVolume>(&body.volume, "volume")?;
    let actor = authenticated.account_public();
    let outcome = match body.action.trim() {
        "retry" => {
            crate::ingest::inbound::actions::InboundActionService::retry(
                api.pool(),
                volume,
                &body.path,
                &actor,
            )
            .await
        }
        "ignore" => {
            crate::ingest::inbound::actions::InboundActionService::ignore(
                api.pool(),
                volume,
                &body.path,
                &actor,
                body.reason.as_deref().unwrap_or(""),
            )
            .await
        }
        "unignore" => {
            crate::ingest::inbound::actions::InboundActionService::unignore(
                api.pool(),
                volume,
                &body.path,
                &actor,
            )
            .await
        }
        "metadata" => {
            let Some(metadata) = body.metadata.as_ref() else {
                return Err(ApiError::bad_request(
                    "invalid_inbound_action",
                    "metadata action requires a metadata object",
                ));
            };
            crate::ingest::inbound::actions::InboundActionService::apply_metadata(
                api.pool(),
                volume,
                &body.path,
                &actor,
                metadata,
            )
            .await
        }
        _ => {
            return Err(ApiError::bad_request(
                "invalid_inbound_action",
                "action must be retry, ignore, unignore or metadata",
            ));
        }
    }
    .map_err(|error| match error {
        crate::ingest::inbound::actions::InboundActionError::InvalidInput(reason) => {
            ApiError::bad_request("invalid_inbound_action", reason)
        }
        crate::ingest::inbound::actions::InboundActionError::NotFound(reason) => {
            ApiError::not_found(reason)
        }
        crate::ingest::inbound::actions::InboundActionError::Store(error) => {
            ApiError::from_store(error)
        }
    })?;
    Ok(Json(InboundActionDto {
        volume: body.volume,
        path: outcome.path,
        action: outcome.action,
        job_id: outcome.job_id.map(PublicId::to_hyphenated),
        signature: outcome.signature,
        ignored: outcome.ignored,
    }))
}

fn read_inbound_entries(
    requested: &std::path::Path,
    limit: u32,
) -> Result<Vec<InboundEntryDto>, std::io::Error> {
    let mut entries = Vec::new();
    for entry in std::fs::read_dir(requested)?.flatten() {
        if entries.len() >= usize::try_from(limit).unwrap_or(200) {
            break;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with(".melodee") || name == ".staging" {
            continue;
        }
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        let kind = if file_type.is_symlink() {
            "symlink"
        } else if file_type.is_dir() {
            "directory"
        } else {
            "file"
        };
        let metadata = entry.metadata().ok();
        entries.push(InboundEntryDto {
            name,
            kind: kind.to_owned(),
            size: metadata
                .as_ref()
                .filter(|_| file_type.is_file())
                .map(std::fs::Metadata::len),
            modified_at_ms: metadata
                .and_then(|metadata| metadata.modified().ok())
                .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|duration| u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)),
        });
    }
    entries.sort_by(|left, right| left.name.cmp(&right.name));
    Ok(entries)
}

/// Inbound review diagnostics query.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InboundReviewQuery {
    /// Storage Volume public id.
    pub volume: String,
    /// Relative directory or file path below the inbound root.
    pub path: Option<String>,
    /// Maximum immediate entries (1..=200).
    pub limit: Option<u32>,
    /// Maximum matching review rows (1..=200).
    pub review_limit: Option<u32>,
}

/// One review reason count in the inbound diagnostics view.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct InboundReviewReasonCountDto {
    /// Stable reason code.
    pub reason_code: String,
    /// Matching open review count.
    pub count: i64,
    /// Missing required metadata fields observed for this reason.
    pub missing_fields: Vec<String>,
}

/// Exact-path watcher state for one inbound directory.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct InboundIngestStateDto {
    /// Inbound-relative source path.
    pub source_path: String,
    /// Accepted content signature.
    pub signature: String,
    /// Last observed content signature.
    pub seen_signature: Option<String>,
    /// Whether the accepted and last-seen signatures are unchanged.
    pub unchanged_since_last_attempt: bool,
    /// Latest job public id.
    pub last_job_id: Option<String>,
    /// Latest job state.
    pub last_job_state: Option<String>,
    /// Latest job failure class.
    pub failure_class: Option<String>,
    /// Latest job reason code.
    pub reason_code: Option<String>,
    /// Last watcher-state update in epoch milliseconds.
    pub last_scanned_at_ms: i64,
    /// Latest job update in epoch milliseconds.
    pub last_job_updated_at_ms: Option<i64>,
    /// Source metadata policy revision that wrote this state.
    pub source_revision: i32,
    /// Whether an operator ignored/quarantined this path.
    pub ignored: bool,
    /// Operator ignore timestamp in epoch milliseconds.
    pub ignored_at_ms: Option<i64>,
    /// Operator who ignored the path, when recorded.
    pub ignored_by: Option<String>,
    /// Operator reason for ignoring the path, when recorded.
    pub ignore_reason: Option<String>,
    /// Whether the watcher currently skips this unchanged terminal failure.
    pub stable_handled: bool,
}

/// Latest watcher scan job and scan-audit summary.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct InboundLatestScanDto {
    /// Configured drop directory.
    pub drop_directory: String,
    /// Latest scan job public id.
    pub job_id: Option<String>,
    /// Latest scan job state.
    pub state: Option<String>,
    /// Latest scan job failure class.
    pub failure_class: Option<String>,
    /// Latest scan job reason code.
    pub reason_code: Option<String>,
    /// Latest scan job creation time in epoch milliseconds.
    pub created_at_ms: Option<i64>,
    /// Latest scan job completion time in epoch milliseconds.
    pub completed_at_ms: Option<i64>,
    /// Latest scan-audit time in epoch milliseconds.
    pub scanned_at_ms: Option<i64>,
    /// Last scan candidate count.
    pub candidates: Option<i64>,
    /// Last scan enqueued count.
    pub enqueued: Option<i64>,
    /// Last scan deferred count.
    pub deferred: Option<i64>,
    /// Last scan skipped count.
    pub skipped: Option<i64>,
    /// Last scan removed count.
    pub removed: Option<i64>,
    /// Last scan consume-failure count.
    pub consume_failed: Option<i64>,
    /// Last scan empty-directory removal count.
    pub empty_dirs_removed: Option<i64>,
    /// Loose drop-root audio files ignored in the last scan, when recorded.
    pub root_audio_files_ignored: Option<i64>,
    /// Stable-handled directories skipped at emission in the last scan.
    pub stable_handled_skipped: Option<i64>,
    /// Operator-ignored directories skipped in the last scan.
    pub ignored_skipped: Option<i64>,
    /// Visible drop-root files (any kind) ignored in the last scan.
    pub ignored_root_files: Option<i64>,
    /// Media-free residual directories observed in the last scan.
    pub residue_dirs: Option<i64>,
    /// Excluded audiobook/spoken-word directories skipped in the last scan.
    pub excluded_skipped: Option<i64>,
}

/// Per-entry review diagnostic summary.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct InboundReviewEntryDto {
    /// Immediate entry name.
    pub name: String,
    /// `file`, `directory` or `symlink`.
    pub kind: String,
    /// Open reviews in this entry or its descendants.
    pub open_review_count: i64,
    /// Open reviews whose source path is exactly this entry.
    pub direct_open_review_count: i64,
    /// Reason breakdown for this entry.
    pub reason_counts: Vec<InboundReviewReasonCountDto>,
    /// Exact-path watcher state, when recorded.
    pub ingest_state: Option<InboundIngestStateDto>,
}

/// One open review summary in the inbound diagnostics view.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct InboundReviewItemDto {
    /// Review public id.
    pub id: String,
    /// Originating operation public id.
    pub operation_id: String,
    /// Source generation.
    pub generation: i32,
    /// Review subject.
    pub subject: String,
    /// Normalized volume-relative source path.
    pub source_path: String,
    /// Stable reason code.
    pub reason_code: String,
    /// Missing required fields.
    pub missing_fields: Vec<String>,
    /// Lifecycle state.
    pub state: String,
    /// Creation time in epoch milliseconds.
    pub created_at_ms: i64,
}

/// Path-scoped review and ingest diagnostics response.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct InboundReviewSummaryDto {
    /// Volume public id.
    pub volume: String,
    /// Normalized volume-relative path (`""` for the inbound root).
    pub path: String,
    /// `directory` or `file`.
    pub kind: String,
    /// Open reviews in this path or subtree.
    pub open_review_count: i64,
    /// Open reviews whose source path equals this path.
    pub direct_open_review_count: i64,
    /// Aggregated reason breakdown.
    pub reason_counts: Vec<InboundReviewReasonCountDto>,
    /// Immediate entry summaries, when the path is a directory.
    pub entries: Vec<InboundReviewEntryDto>,
    /// Bounded matching review items.
    pub reviews: Vec<InboundReviewItemDto>,
    /// Whether matching reviews exceeded `reviewLimit`.
    pub reviews_truncated: bool,
    /// Exact-path watcher state, when the path is a directory with recorded state.
    pub ingest_state: Option<InboundIngestStateDto>,
    /// Latest watcher scan summary for the volume.
    pub latest_scan: Option<InboundLatestScanDto>,
}

fn ingest_state_dto(
    state: &crate::store::auto_ingest::WatcherIngestState,
) -> InboundIngestStateDto {
    InboundIngestStateDto {
        source_path: state.source_path.clone(),
        signature: state.signature.clone(),
        seen_signature: state.seen_signature.clone(),
        unchanged_since_last_attempt: state
            .seen_signature
            .as_deref()
            .is_some_and(|seen| seen == state.signature),
        last_job_id: state.last_job_id.map(PublicId::to_hyphenated),
        last_job_state: state.last_job_state.clone(),
        failure_class: state.failure_class.clone(),
        reason_code: state.reason_code.clone(),
        last_scanned_at_ms: state.last_scanned_at_ms,
        last_job_updated_at_ms: state.last_job_updated_at_ms,
        source_revision: state.source_revision,
        ignored: state.ignored_at_ms.is_some(),
        ignored_at_ms: state.ignored_at_ms,
        ignored_by: state.ignored_by.clone(),
        ignore_reason: state.ignore_reason.clone(),
        stable_handled: matches!(
            state.last_job_state.as_deref(),
            Some("failed" | "cancelled")
        ) && state
            .seen_signature
            .as_deref()
            .is_some_and(|seen| seen == state.signature)
            && state.source_revision == crate::store::auto_ingest::INBOUND_SOURCE_REVISION,
    }
}

fn latest_scan_dto(scan: &crate::store::auto_ingest::LatestWatcherScan) -> InboundLatestScanDto {
    InboundLatestScanDto {
        drop_directory: scan.drop_directory.clone(),
        job_id: scan.job_id.map(PublicId::to_hyphenated),
        state: scan.state.clone(),
        failure_class: scan.failure_class.clone(),
        reason_code: scan.reason_code.clone(),
        created_at_ms: scan.created_at_ms,
        completed_at_ms: scan.completed_at_ms,
        scanned_at_ms: scan.scanned_at_ms,
        candidates: scan.candidates,
        enqueued: scan.enqueued,
        deferred: scan.deferred,
        skipped: scan.skipped,
        removed: scan.removed,
        consume_failed: scan.consume_failed,
        empty_dirs_removed: scan.empty_dirs_removed,
        root_audio_files_ignored: scan.root_audio_files_ignored,
        stable_handled_skipped: scan.stable_handled_skipped,
        ignored_skipped: scan.ignored_skipped,
        ignored_root_files: scan.ignored_root_files,
        residue_dirs: scan.residue_dirs,
        excluded_skipped: scan.excluded_skipped,
    }
}

fn normalize_review_path(raw: &str, inbound_root: &std::path::Path) -> Option<String> {
    let trimmed = raw.trim().trim_end_matches('/');
    if trimmed.is_empty() || trimmed.len() > 1000 || trimmed.contains('\0') {
        return None;
    }
    let root = inbound_root.to_string_lossy();
    let root_prefix = format!("{}/", root.trim_end_matches('/'));
    let relative = if trimmed.starts_with('/') {
        if let Some(rest) = trimmed.strip_prefix(&root_prefix) {
            rest
        } else {
            trimmed.strip_prefix("/media/inbound/")?
        }
    } else {
        trimmed.strip_prefix("./").unwrap_or(trimmed)
    };
    let parts: Vec<&str> = relative
        .split('/')
        .filter(|part| !part.is_empty())
        .collect();
    if parts.is_empty() || parts.iter().any(|part| *part == "." || *part == "..") {
        return None;
    }
    Some(parts.join("/"))
}

fn path_within(relative: &str, current: &str) -> bool {
    current.is_empty()
        || relative == current
        || relative
            .strip_prefix(current)
            .is_some_and(|rest| rest.starts_with('/'))
}

fn path_is_direct(relative: &str, current: &str) -> bool {
    !current.is_empty() && relative == current
}

type ReasonAccumulator =
    std::collections::BTreeMap<String, (i64, std::collections::BTreeSet<String>)>;

fn accumulate_reason(
    reasons: &mut ReasonAccumulator,
    reason_code: &str,
    missing_fields: &[String],
) {
    let entry = reasons.entry(reason_code.to_owned()).or_default();
    entry.0 += 1;
    entry.1.extend(missing_fields.iter().cloned());
}

fn reason_counts_dto(reasons: &ReasonAccumulator) -> Vec<InboundReviewReasonCountDto> {
    reasons
        .iter()
        .map(
            |(reason_code, (count, missing))| InboundReviewReasonCountDto {
                reason_code: reason_code.clone(),
                count: *count,
                missing_fields: missing.iter().cloned().collect(),
            },
        )
        .collect()
}

/// `GET /api/v1/admin/storage/inbound`
pub async fn browse_inbound(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Query(query): Query<InboundQuery>,
) -> Result<Json<Vec<InboundEntryDto>>, ApiError> {
    let api = require_capability(&state, &authenticated, CAPABILITY).await?;
    let limit = query.limit.unwrap_or(100);
    if !(1..=200).contains(&limit) {
        return Err(ApiError::bad_request(
            "invalid_page",
            "limit must be between 1 and 200",
        ));
    }
    let Some(location) =
        resolve_inbound_location(&api, &query.volume, query.path.as_deref(), false).await?
    else {
        return Ok(Json(Vec::new()));
    };
    let requested = location.path.clone();
    let entries = tokio::task::spawn_blocking(move || read_inbound_entries(&requested, limit))
        .await
        .map_err(|error| ApiError::internal(error.to_string()))?
        .map_err(|error| ApiError::internal(error.to_string()))?;
    Ok(Json(entries))
}

/// `GET /api/v1/admin/storage/inbound/reviews`
#[allow(clippy::too_many_lines)] // bounded review/watcher summary assembly
pub async fn browse_inbound_reviews(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Query(query): Query<InboundReviewQuery>,
) -> Result<Json<InboundReviewSummaryDto>, ApiError> {
    let api = require_capability(&state, &authenticated, CAPABILITY).await?;
    let _ = require_capability(&state, &authenticated, "admin_catalog").await?;
    let limit = query.limit.unwrap_or(100);
    if !(1..=200).contains(&limit) {
        return Err(ApiError::bad_request(
            "invalid_page",
            "limit must be between 1 and 200",
        ));
    }
    let review_limit = query.review_limit.unwrap_or(100);
    if !(1..=200).contains(&review_limit) {
        return Err(ApiError::bad_request(
            "invalid_page",
            "reviewLimit must be between 1 and 200",
        ));
    }
    let Some(location) =
        resolve_inbound_location(&api, &query.volume, query.path.as_deref(), true).await?
    else {
        return Ok(Json(InboundReviewSummaryDto {
            volume: query.volume,
            path: query.path.unwrap_or_default(),
            kind: "directory".to_owned(),
            open_review_count: 0,
            direct_open_review_count: 0,
            reason_counts: Vec::new(),
            entries: Vec::new(),
            reviews: Vec::new(),
            reviews_truncated: false,
            ingest_state: None,
            latest_scan: None,
        }));
    };
    let directory_entries = if location.kind == "directory" {
        let requested = location.path.clone();
        tokio::task::spawn_blocking(move || read_inbound_entries(&requested, limit))
            .await
            .map_err(|error| ApiError::internal(error.to_string()))?
            .map_err(|error| ApiError::internal(error.to_string()))?
    } else {
        Vec::new()
    };
    let (review_context, ingest_states, latest_scan) = tokio::try_join!(
        crate::store::review::open_review_context(api.pool()),
        crate::store::auto_ingest::volume_ingest_states(api.pool(), location.volume),
        crate::store::auto_ingest::latest_watcher_scan(api.pool(), location.volume),
    )
    .map_err(ApiError::from_store)?;
    let ingest_map: std::collections::HashMap<
        &str,
        &crate::store::auto_ingest::WatcherIngestState,
    > = ingest_states
        .iter()
        .map(|state| (state.source_path.as_str(), state))
        .collect();
    let current = location.relative.clone();
    let matches_current = |relative: &str| -> bool {
        if location.kind == "file" {
            relative == current
        } else {
            path_within(relative, &current)
        }
    };
    let normalized_reviews: Vec<(&crate::store::review::OpenReviewContext, String)> =
        review_context
            .iter()
            .filter_map(|review| {
                normalize_review_path(&review.source_path, &location.inbound_root)
                    .map(|relative| (review, relative))
            })
            .filter(|(_, relative)| matches_current(relative))
            .collect();
    let mut total_reasons: ReasonAccumulator = std::collections::BTreeMap::new();
    let mut direct_count = 0_i64;
    let entry_names: std::collections::HashMap<&str, usize> = directory_entries
        .iter()
        .enumerate()
        .map(|(index, entry)| (entry.name.as_str(), index))
        .collect();
    let mut entry_acc: Vec<(i64, i64, ReasonAccumulator)> =
        vec![(0, 0, std::collections::BTreeMap::new()); directory_entries.len()];
    for (review, relative) in &normalized_reviews {
        accumulate_reason(
            &mut total_reasons,
            &review.reason_code,
            &review.missing_fields,
        );
        if path_is_direct(relative, &current) {
            direct_count = direct_count.saturating_add(1);
        }
        let child_relative = if current.is_empty() {
            relative.as_str()
        } else {
            relative
                .strip_prefix(&format!("{current}/"))
                .unwrap_or_default()
        };
        let child_name = child_relative.split('/').next().unwrap_or_default();
        if let Some(index) = entry_names.get(child_name).copied() {
            let entry_relative = if current.is_empty() {
                directory_entries[index].name.clone()
            } else {
                format!("{current}/{}", directory_entries[index].name)
            };
            entry_acc[index].0 = entry_acc[index].0.saturating_add(1);
            if *relative == entry_relative {
                entry_acc[index].1 = entry_acc[index].1.saturating_add(1);
            }
            accumulate_reason(
                &mut entry_acc[index].2,
                &review.reason_code,
                &review.missing_fields,
            );
        }
    }
    let entries: Vec<InboundReviewEntryDto> = directory_entries
        .iter()
        .enumerate()
        .map(|(index, entry)| {
            let state_path = if current.is_empty() {
                entry.name.clone()
            } else {
                format!("{current}/{}", entry.name)
            };
            InboundReviewEntryDto {
                name: entry.name.clone(),
                kind: entry.kind.clone(),
                open_review_count: entry_acc[index].0,
                direct_open_review_count: entry_acc[index].1,
                reason_counts: reason_counts_dto(&entry_acc[index].2),
                ingest_state: ingest_map
                    .get(state_path.as_str())
                    .map(|state| ingest_state_dto(state)),
            }
        })
        .collect();
    let reviews: Vec<InboundReviewItemDto> = normalized_reviews
        .iter()
        .take(usize::try_from(review_limit).unwrap_or(200))
        .map(|(review, relative)| InboundReviewItemDto {
            id: review.public_id.to_hyphenated(),
            operation_id: review.operation.to_hyphenated(),
            generation: review.generation,
            subject: review.subject.clone(),
            source_path: relative.clone(),
            reason_code: review.reason_code.clone(),
            missing_fields: review.missing_fields.clone(),
            state: review.state.clone(),
            created_at_ms: review.created_at_ms,
        })
        .collect();
    let reviews_truncated =
        i64::try_from(normalized_reviews.len()).unwrap_or(i64::MAX) > i64::from(review_limit);
    let open_review_count = i64::try_from(normalized_reviews.len()).unwrap_or(i64::MAX);
    let ingest_state = if current.is_empty() {
        None
    } else {
        ingest_map
            .get(current.as_str())
            .map(|state| ingest_state_dto(state))
    };
    Ok(Json(InboundReviewSummaryDto {
        volume: location.volume.to_hyphenated(),
        path: current,
        kind: location.kind.to_owned(),
        open_review_count,
        direct_open_review_count: direct_count,
        reason_counts: reason_counts_dto(&total_reasons),
        entries,
        reviews,
        reviews_truncated,
        ingest_state,
        latest_scan: latest_scan.as_ref().map(latest_scan_dto),
    }))
}

/// `GET /api/v1/admin/storage/assets/{asset_id}`
pub async fn asset_detail(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(asset_id): Path<String>,
) -> Result<Json<AssetInventoryDto>, ApiError> {
    let api = require_capability(&state, &authenticated, CAPABILITY).await?;
    let asset = path_id::<kind::MediaAsset>(&asset_id, "asset")?;
    let item = storage_store::asset_detail(api.pool(), asset)
        .await
        .map_err(ApiError::from_store)?
        .ok_or_else(|| ApiError::not_found("asset"))?;
    Ok(Json(asset_inventory_dto(item)))
}

fn asset_inventory_dto(item: storage_store::AssetInventoryItem) -> AssetInventoryDto {
    let available = item.location_state.as_deref() == Some("verified");
    AssetInventoryDto {
        id: item.public_id.to_hyphenated(),
        track_id: item.track.to_hyphenated(),
        media_format: item.media_format,
        digest_algorithm: item.digest_algorithm,
        content_digest: item.content_digest,
        storage_volume_id: item.volume.map(PublicId::to_hyphenated),
        relative_path: item.relative_path,
        byte_size: item.byte_size,
        duration_ms: item.duration_ms,
        sample_rate_hz: item.sample_rate_hz,
        channel_count: item.channel_count,
        bitrate_kbps: item.bitrate_kbps,
        lifecycle_state: item.lifecycle_state,
        location_state: item.location_state,
        preferred: item.preferred,
        quarantined: item.quarantined,
        locked: item.locked,
        available,
        created_at_ms: item.created_at_ms,
        location_created_at_ms: item.location_created_at_ms,
        verified_at_ms: item.verified_at_ms,
        quarantined_at_ms: item.quarantined_at_ms,
    }
}
