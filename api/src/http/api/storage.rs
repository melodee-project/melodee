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
    let limit = query.limit.unwrap_or(50);
    if !(1..=100).contains(&limit) {
        return Err(ApiError::bad_request(
            "invalid_page",
            "limit must be between 1 and 100",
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

/// `GET /api/v1/admin/storage/inbound`
pub async fn browse_inbound(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Query(query): Query<InboundQuery>,
) -> Result<Json<Vec<InboundEntryDto>>, ApiError> {
    let api = require_capability(&state, &authenticated, CAPABILITY).await?;
    let public = path_id::<kind::StorageVolume>(&query.volume, "volume")?;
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
    let limit = query.limit.unwrap_or(100);
    if !(1..=200).contains(&limit) {
        return Err(ApiError::bad_request(
            "invalid_page",
            "limit must be between 1 and 200",
        ));
    }
    let relative = query.path.as_deref().unwrap_or_default();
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
    // The inbound contract has exactly one root: the sibling of the volume
    // root (`/media/inbound` next to `/media/library`). The browser must not
    // see the volume root itself (media objects, staging), and the path it
    // returns is relative to the same inbound root the ingest job uses, so
    // `Album/...` cannot become `inbound/inbound/...`.
    let inbound_root = match crate::job_handlers::resolve_inbound_root(volume.root()) {
        Ok(path) => path,
        Err("job.source.missing") => return Ok(Json(Vec::new())),
        Err(reason) => {
            return Err(ApiError::internal(reason.to_owned()));
        }
    };
    let root = inbound_root;
    let requested = if relative.is_empty() {
        root.clone()
    } else {
        root.join(relative)
    };
    let requested = requested
        .canonicalize()
        .map_err(|_| ApiError::bad_request("invalid_path", "the directory does not exist"))?;
    if !requested.starts_with(&root) || !requested.is_dir() {
        return Err(ApiError::bad_request(
            "invalid_path",
            "path must remain inside the inbound area",
        ));
    }
    let entries = tokio::task::spawn_blocking(move || {
        let mut entries = Vec::new();
        for entry in std::fs::read_dir(&requested)?.flatten() {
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
        Ok::<_, std::io::Error>(entries)
    })
    .await
    .map_err(|error| ApiError::internal(error.to_string()))?
    .map_err(|error| ApiError::internal(error.to_string()))?;
    Ok(Json(entries))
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
