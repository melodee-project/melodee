//! Storage persistence: volumes, locations and pins (S0-05).
//!
//! The filesystem module (`crate::storage`) owns bytes and atomic publication.
//! This module owns the database side of the contract: which volume exists, which
//! generation of an asset lives at which relative path, and what protects it from
//! reclamation.

use melodee_domain::ids::MediaAssetId;
use melodee_domain::public_id::{PublicId, kind};
use melodee_domain::reporting::Timestamp;
use sqlx::PgPool;
use sqlx::types::Uuid;

use super::StoreError;
use super::reporting::RecordOutcome;

/// Volume lifecycle state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StoredVolumeStatus {
    /// Writes and reads allowed.
    Active,
    /// Reads allowed, writes refused.
    Locked,
    /// Not present; no local fallback is attempted.
    Missing,
}

impl StoredVolumeStatus {
    /// Schema spelling.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Active => "active",
            Self::Locked => "locked",
            Self::Missing => "missing",
        }
    }
}

/// Publication state of one asset location.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LocationState {
    /// Bytes staged but not yet published.
    Staged,
    /// Bytes published at the deterministic path.
    Published,
    /// Published and verified by re-reading.
    Verified,
    /// The attempt failed; retained for diagnosis/recovery.
    Failed,
}

impl LocationState {
    /// Schema spelling.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Staged => "staged",
            Self::Published => "published",
            Self::Verified => "verified",
            Self::Failed => "failed",
        }
    }
}

/// Input for [`register_volume`].
#[derive(Debug, Clone)]
pub struct NewVolume<'a> {
    /// Stable volume public identifier.
    pub public_id: PublicId<kind::StorageVolume>,
    /// Display name.
    pub name: &'a str,
    /// Kind (`local`, `nas`, `nfs`, `other`).
    pub kind: &'a str,
    /// Absolute mount path.
    pub mount_path: &'a str,
    /// Marker filename.
    pub identity_marker: &'a str,
    /// Observed filesystem device, when identifiable.
    pub filesystem_device: Option<&'a str>,
}

/// Register a volume idempotently by public identifier.
///
/// # Errors
/// Returns [`StoreError`] for database failure or rejected values.
pub async fn register_volume(
    pool: &PgPool,
    input: &NewVolume<'_>,
) -> Result<RecordOutcome<i64>, StoreError> {
    let inserted: Option<(i64,)> = sqlx::query_as(
        "INSERT INTO storage_volume \
         (public_id, name, kind, mount_path, identity_marker, filesystem_device) \
         VALUES ($1, $2, $3, $4, $5, $6) ON CONFLICT (public_id) DO NOTHING RETURNING id",
    )
    .bind(input.public_id.as_uuid())
    .bind(input.name)
    .bind(input.kind)
    .bind(input.mount_path)
    .bind(input.identity_marker)
    .bind(input.filesystem_device)
    .fetch_optional(pool)
    .await?;
    if let Some((id,)) = inserted {
        return Ok(RecordOutcome::Recorded(id));
    }
    let (id,): (i64,) = sqlx::query_as("SELECT id FROM storage_volume WHERE public_id = $1")
        .bind(input.public_id.as_uuid())
        .fetch_one(pool)
        .await?;
    Ok(RecordOutcome::AlreadyRecorded(id))
}

/// Input for [`record_location`].
#[derive(Debug, Clone)]
pub struct NewLocation<'a> {
    /// Asset whose bytes are stored.
    pub asset: MediaAssetId,
    /// Volume id returned by [`register_volume`].
    pub volume_id: i64,
    /// Deterministic relative path.
    pub relative_path: &'a str,
    /// Verified byte size.
    pub byte_size: i64,
    /// Generation of the asset reference.
    pub generation: i32,
    /// Owner epoch presented by the publishing worker.
    pub owner_epoch: i64,
}

/// Record the location of one asset generation, idempotently.
///
/// # Errors
/// Returns [`StoreError::LocationConflict`] when the generation is already
/// recorded at a different path.
pub async fn record_location(
    pool: &PgPool,
    input: &NewLocation<'_>,
) -> Result<RecordOutcome<i64>, StoreError> {
    let inserted: Option<(i64,)> = sqlx::query_as(
        "INSERT INTO asset_location \
         (asset_id, volume_id, relative_path, byte_size, state, generation, owner_epoch) \
         VALUES ($1, $2, $3, $4, 'staged', $5, $6) \
         ON CONFLICT (asset_id, generation) DO NOTHING RETURNING id",
    )
    .bind(input.asset.raw())
    .bind(input.volume_id)
    .bind(input.relative_path)
    .bind(input.byte_size)
    .bind(input.generation)
    .bind(input.owner_epoch)
    .fetch_optional(pool)
    .await?;
    if let Some((id,)) = inserted {
        return Ok(RecordOutcome::Recorded(id));
    }
    let (id, existing_path): (i64, String) = sqlx::query_as(
        "SELECT id, relative_path FROM asset_location WHERE asset_id = $1 AND generation = $2",
    )
    .bind(input.asset.raw())
    .bind(input.generation)
    .fetch_one(pool)
    .await?;
    if existing_path != input.relative_path {
        return Err(StoreError::LocationConflict { existing_path });
    }
    Ok(RecordOutcome::AlreadyRecorded(id))
}

/// Advance a location's state, recording the transition time.
///
/// Only a forward transition from `staged` to `published`/`failed`, and from
/// `published` to `verified`/`failed`, is accepted; a stale worker cannot move a
/// verified location backwards.
///
/// # Errors
/// Returns [`StoreError::NotFound`] when no legal transition matched.
pub async fn advance_location(
    pool: &PgPool,
    asset: MediaAssetId,
    generation: i32,
    from: LocationState,
    to: LocationState,
    at: Timestamp,
) -> Result<(), StoreError> {
    let timestamp = i64::try_from(at.as_millis())
        .map_err(|_| StoreError::InvalidInput("timestamp exceeds storage range".to_owned()))?;
    let updated = sqlx::query(
        "UPDATE asset_location SET state = $1, \
           published_at = CASE WHEN $1 IN ('published','verified') THEN to_timestamp($2::bigint / 1000.0) \
                               ELSE published_at END, \
           verified_at = CASE WHEN $1 = 'verified' THEN to_timestamp($2::bigint / 1000.0) \
                              ELSE verified_at END \
         WHERE asset_id = $3 AND generation = $4 AND state = $5",
    )
    .bind(to.as_str())
    .bind(timestamp)
    .bind(asset.raw())
    .bind(generation)
    .bind(from.as_str())
    .execute(pool)
    .await?;
    if updated.rows_affected() == 0 {
        return Err(StoreError::NotFound);
    }
    Ok(())
}

/// Pin reason; the schema check keeps these values in sync.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PinReason {
    /// The Track's preferred asset.
    Preferred,
    /// A Release membership depends on the asset.
    Membership,
    /// An active playback session.
    Playback,
    /// Held for review.
    Review,
    /// The only copy of a source.
    SoleCopy,
    /// Pending import/state work.
    Import,
}

impl PinReason {
    /// Schema spelling.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Preferred => "preferred",
            Self::Membership => "membership",
            Self::Playback => "playback",
            Self::Review => "review",
            Self::SoleCopy => "sole_copy",
            Self::Import => "import",
        }
    }
}

/// Add a pin idempotently.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn add_pin(
    pool: &PgPool,
    asset: MediaAssetId,
    reason: PinReason,
    owner: &str,
    expires_at: Option<Timestamp>,
) -> Result<RecordOutcome<i64>, StoreError> {
    let expiry = match expires_at {
        Some(at) => Some(
            i64::try_from(at.as_millis())
                .map_err(|_| StoreError::InvalidInput("timestamp too large".to_owned()))?,
        ),
        None => None,
    };
    let inserted: Option<(i64,)> = sqlx::query_as(
        "INSERT INTO asset_pin (asset_id, reason, owner, expires_at) \
         SELECT a.id, $2, $3, CASE WHEN $4::bigint IS NULL THEN NULL \
                                   ELSE to_timestamp($4::bigint / 1000.0) END \
         FROM media_asset a WHERE a.id = $1 AND a.lifecycle_state = 'available' \
         ON CONFLICT (asset_id, reason, owner) DO NOTHING RETURNING id",
    )
    .bind(asset.raw())
    .bind(reason.as_str())
    .bind(owner)
    .bind(expiry)
    .fetch_optional(pool)
    .await?;
    if let Some((id,)) = inserted {
        return Ok(RecordOutcome::Recorded(id));
    }
    let state: Option<(String,)> =
        sqlx::query_as("SELECT lifecycle_state FROM media_asset WHERE id = $1")
            .bind(asset.raw())
            .fetch_optional(pool)
            .await?;
    let Some((state,)) = state else {
        return Err(StoreError::NotFound);
    };
    if state != "available" {
        return Err(StoreError::AssetNotAvailable { state });
    }
    let (id,): (i64,) = sqlx::query_as(
        "SELECT id FROM asset_pin WHERE asset_id = $1 AND reason = $2 AND owner = $3",
    )
    .bind(asset.raw())
    .bind(reason.as_str())
    .bind(owner)
    .fetch_one(pool)
    .await?;
    Ok(RecordOutcome::AlreadyRecorded(id))
}

/// Remove a pin; returns whether a row was removed.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn remove_pin(
    pool: &PgPool,
    asset: MediaAssetId,
    reason: PinReason,
    owner: &str,
) -> Result<bool, StoreError> {
    let result =
        sqlx::query("DELETE FROM asset_pin WHERE asset_id = $1 AND reason = $2 AND owner = $3")
            .bind(asset.raw())
            .bind(reason.as_str())
            .bind(owner)
            .execute(pool)
            .await?;
    Ok(result.rows_affected() > 0)
}

/// Reclamation inputs: whether any unexpired pin protects the asset.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Reclaimability {
    /// Any pin exists (any reason).
    pub pinned: bool,
    /// An unexpired playback pin exists.
    pub active_playback: bool,
}

/// Compute reclamation protection for one asset at `now`.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn reclaimability(
    pool: &PgPool,
    asset: MediaAssetId,
    now: Timestamp,
) -> Result<Reclaimability, StoreError> {
    let timestamp = i64::try_from(now.as_millis())
        .map_err(|_| StoreError::InvalidInput("timestamp too large".to_owned()))?;
    let rows: Vec<(String,)> = sqlx::query_as(
        "SELECT reason FROM asset_pin WHERE asset_id = $1 \
         AND (expires_at IS NULL OR expires_at > to_timestamp($2::bigint / 1000.0))",
    )
    .bind(asset.raw())
    .bind(timestamp)
    .fetch_all(pool)
    .await?;
    let pinned = !rows.is_empty();
    let active_playback = rows
        .iter()
        .any(|(reason,)| reason == PinReason::Playback.as_str());
    Ok(Reclaimability {
        pinned,
        active_playback,
    })
}

/// Read the recorded location of the latest generation of an asset.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn latest_location(
    pool: &PgPool,
    asset: MediaAssetId,
) -> Result<Option<(String, String, i32)>, StoreError> {
    let row: Option<(String, String, i32)> = sqlx::query_as(
        "SELECT relative_path, state, generation FROM asset_location \
         WHERE asset_id = $1 ORDER BY generation DESC LIMIT 1",
    )
    .bind(asset.raw())
    .fetch_optional(pool)
    .await?;
    Ok(row)
}

/// Look up a volume id by its public identifier.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn volume_id(
    pool: &PgPool,
    public_id: PublicId<kind::StorageVolume>,
) -> Result<Option<i64>, StoreError> {
    let row: Option<(i64,)> = sqlx::query_as("SELECT id FROM storage_volume WHERE public_id = $1")
        .bind(public_id.as_uuid())
        .fetch_optional(pool)
        .await?;
    Ok(row.map(|(id,)| id))
}

/// Set a volume's status and owner epoch (administrative transition).
///
/// # Errors
/// Returns [`StoreError::NotFound`] when the volume does not exist.
pub async fn set_volume_status(
    pool: &PgPool,
    volume: i64,
    status: StoredVolumeStatus,
    owner_epoch: i64,
) -> Result<(), StoreError> {
    if owner_epoch <= 0 {
        return Err(StoreError::InvalidInput(
            "owner epoch must be positive".to_owned(),
        ));
    }
    let updated = sqlx::query(
        "UPDATE storage_volume SET status = $1, owner_epoch = $2, updated_at = now() WHERE id = $3",
    )
    .bind(status.as_str())
    .bind(owner_epoch)
    .bind(volume)
    .execute(pool)
    .await?;
    if updated.rows_affected() == 0 {
        return Err(StoreError::NotFound);
    }
    Ok(())
}

/// A volume public identifier for tests and callers that only have a row id.
#[must_use]
pub fn generate_volume_id() -> PublicId<kind::StorageVolume> {
    PublicId::generate()
}

/// Read a volume's recorded owner epoch.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn volume_owner_epoch(pool: &PgPool, volume: i64) -> Result<Option<i64>, StoreError> {
    let row: Option<(i64,)> =
        sqlx::query_as("SELECT owner_epoch FROM storage_volume WHERE id = $1")
            .bind(volume)
            .fetch_optional(pool)
            .await?;
    Ok(row.map(|(epoch,)| epoch))
}

/// Unused re-export guard so the module's public surface stays explicit.
#[allow(dead_code)]
const _: Option<Uuid> = None;

/// Placement fields for one registered volume.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlacementVolume {
    /// Database key.
    pub id: i64,
    /// Public identifier.
    pub public_id: PublicId<kind::StorageVolume>,
    /// Lower values are preferred.
    pub priority: i32,
    /// Free-space reserve.
    pub min_free_bytes: u64,
    /// Stored status (`active`, `locked`, `missing`).
    pub status: String,
}

/// Update a volume's placement priority and free-space reserve.
///
/// # Errors
/// Returns [`StoreError::InvalidInput`] for out-of-range values and
/// [`StoreError::NotFound`] for an unknown volume.
pub async fn set_volume_placement(
    pool: &PgPool,
    volume: i64,
    priority: i32,
    min_free_bytes: u64,
) -> Result<(), StoreError> {
    if !(0..=10_000).contains(&priority) {
        return Err(StoreError::InvalidInput(
            "placement priority must be between 0 and 10000".to_owned(),
        ));
    }
    let min_free = i64::try_from(min_free_bytes)
        .map_err(|_| StoreError::InvalidInput("min_free_bytes too large".to_owned()))?;
    let updated = sqlx::query(
        "UPDATE storage_volume SET placement_priority = $2, min_free_bytes = $3, \
         updated_at = now() WHERE id = $1",
    )
    .bind(volume)
    .bind(priority)
    .bind(min_free)
    .execute(pool)
    .await?;
    if updated.rows_affected() == 0 {
        return Err(StoreError::NotFound);
    }
    Ok(())
}

/// Read volume placement candidates, including non-active volumes so the caller
/// can report why they were excluded.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn placement_volumes(pool: &PgPool) -> Result<Vec<PlacementVolume>, StoreError> {
    let rows: Vec<(i64, Uuid, i32, i64, String)> = sqlx::query_as(
        "SELECT id, public_id, placement_priority, min_free_bytes, status \
         FROM storage_volume ORDER BY placement_priority, id",
    )
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(
            |(id, public_id, priority, min_free, status)| PlacementVolume {
                id,
                public_id: PublicId::from_uuid(public_id),
                priority,
                min_free_bytes: u64::try_from(min_free).unwrap_or(0),
                status,
            },
        )
        .collect())
}

/// One owned object location selected for reclamation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReclaimLocation {
    /// Volume key.
    pub volume_id: i64,
    /// Safe relative path.
    pub relative_path: String,
    /// Generation.
    pub generation: i32,
    /// Recorded byte size.
    pub byte_size: i64,
}

/// Atomically claim an available asset for reclamation.
///
/// The `UPDATE ... WHERE lifecycle_state = 'available' AND no pin/reference`
/// statement is the coordination point: a concurrent pin or preferred reference
/// either wins first (and prevents the claim) or observes `reclaiming` and is
/// refused. Returns `None` when the asset is not eligible; a claimed asset must be
/// completed or explicitly released.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn claim_reclaim(
    pool: &PgPool,
    asset: MediaAssetId,
    owner: &str,
    now: Timestamp,
) -> Result<Option<Vec<ReclaimLocation>>, StoreError> {
    if owner.trim().is_empty() {
        return Err(StoreError::InvalidInput(
            "reclaim owner must not be blank".to_owned(),
        ));
    }
    let timestamp = i64::try_from(now.as_millis())
        .map_err(|_| StoreError::InvalidInput("timestamp too large".to_owned()))?;
    let mut tx = pool.begin().await?;
    let claimed: Option<(i64,)> = sqlx::query_as(
        "UPDATE media_asset a SET lifecycle_state = 'reclaiming', reclaim_owner = $2, \
                reclaim_claimed_at = to_timestamp($3::bigint / 1000.0) \
         WHERE a.id = $1 AND a.lifecycle_state = 'available' \
           AND NOT EXISTS (SELECT 1 FROM asset_pin p WHERE p.asset_id = a.id \
                           AND (p.expires_at IS NULL \
                                OR p.expires_at > to_timestamp($3::bigint / 1000.0))) \
           AND NOT EXISTS (SELECT 1 FROM track t WHERE t.preferred_asset_id = a.id) \
           AND NOT EXISTS ( \
             SELECT 1 FROM asset_location mine \
             JOIN asset_location other \
               ON other.volume_id = mine.volume_id \
              AND other.relative_path = mine.relative_path \
              AND other.asset_id <> mine.asset_id \
             JOIN media_asset oa ON oa.id = other.asset_id \
             WHERE mine.asset_id = a.id AND oa.lifecycle_state <> 'reclaimed') \
         RETURNING a.id",
    )
    .bind(asset.raw())
    .bind(owner)
    .bind(timestamp)
    .fetch_optional(&mut *tx)
    .await?;
    if claimed.is_none() {
        return Ok(None);
    }
    let rows: Vec<(i64, String, i32, i64)> = sqlx::query_as(
        "SELECT volume_id, relative_path, generation, byte_size FROM asset_location \
         WHERE asset_id = $1 AND state IN ('staged', 'published', 'verified') \
         ORDER BY generation",
    )
    .bind(asset.raw())
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Some(
        rows.into_iter()
            .map(
                |(volume_id, relative_path, generation, byte_size)| ReclaimLocation {
                    volume_id,
                    relative_path,
                    generation,
                    byte_size,
                },
            )
            .collect(),
    ))
}

/// Complete a claimed asset reclamation.
///
/// # Errors
/// Returns [`StoreError::NotFound`] when the asset is not claimed by this owner.
pub async fn mark_asset_reclaimed(
    pool: &PgPool,
    asset: MediaAssetId,
    owner: &str,
    now: Timestamp,
) -> Result<(), StoreError> {
    let timestamp = i64::try_from(now.as_millis())
        .map_err(|_| StoreError::InvalidInput("timestamp too large".to_owned()))?;
    let updated = sqlx::query(
        "UPDATE media_asset SET lifecycle_state = 'reclaimed', reclaimed_at = to_timestamp($3::bigint / 1000.0) \
         WHERE id = $1 AND lifecycle_state = 'reclaiming' AND reclaim_owner = $2",
    )
    .bind(asset.raw())
    .bind(owner)
    .bind(timestamp)
    .execute(pool)
    .await?;
    if updated.rows_affected() == 0 {
        return Err(StoreError::NotFound);
    }
    Ok(())
}

/// Release a reclaim claim after a verified recovery, returning the asset to
/// `available` only when no new reference/pin exists.
///
/// # Errors
/// Returns [`StoreError::NotFound`] when the asset is not claimed by this owner or
/// still has a protecting reference.
pub async fn release_reclaim(
    pool: &PgPool,
    asset: MediaAssetId,
    owner: &str,
) -> Result<(), StoreError> {
    let updated = sqlx::query(
        "UPDATE media_asset a SET lifecycle_state = 'available', reclaim_owner = NULL, \
                reclaim_claimed_at = NULL \
         WHERE a.id = $1 AND a.lifecycle_state = 'reclaiming' AND a.reclaim_owner = $2 \
           AND NOT EXISTS (SELECT 1 FROM asset_pin p WHERE p.asset_id = a.id) \
           AND NOT EXISTS (SELECT 1 FROM track t WHERE t.preferred_asset_id = a.id)",
    )
    .bind(asset.raw())
    .bind(owner)
    .execute(pool)
    .await?;
    if updated.rows_affected() == 0 {
        return Err(StoreError::NotFound);
    }
    Ok(())
}

/// The stored state needed to move one asset between volumes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssetStorage {
    /// Asset key.
    pub asset: MediaAssetId,
    /// Digest algorithm.
    pub digest_algorithm: String,
    /// Content digest.
    pub content_digest: String,
    /// Stored media format.
    pub media_format: String,
    /// Recorded byte size.
    pub byte_size: i64,
    /// Current lifecycle state.
    pub lifecycle: String,
    /// Current volume key.
    pub volume_id: i64,
    /// Current relative path.
    pub relative_path: String,
    /// Current generation.
    pub generation: i32,
    /// Current location state.
    pub state: String,
}

/// Whether another non-reclaimed asset references the same physical object.
///
/// Distinct reviewed Tracks may share one published object (DATA-02). A move or
/// reclamation must not delete bytes another Track still owns; callers use this
/// check to leave the old object in place.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn location_shared_with(
    pool: &PgPool,
    volume_id: i64,
    relative_path: &str,
    asset: MediaAssetId,
) -> Result<bool, StoreError> {
    let shared: (bool,) = sqlx::query_as(
        "SELECT EXISTS ( \
           SELECT 1 FROM asset_location l JOIN media_asset a ON a.id = l.asset_id \
           WHERE l.volume_id = $1 AND l.relative_path = $2 AND l.asset_id <> $3 \
             AND a.lifecycle_state <> 'reclaimed')",
    )
    .bind(volume_id)
    .bind(relative_path)
    .bind(asset.raw())
    .fetch_one(pool)
    .await?;
    Ok(shared.0)
}

/// Read the current verified/published location of an asset for a move.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn asset_storage(
    pool: &PgPool,
    asset: MediaAssetId,
) -> Result<Option<AssetStorage>, StoreError> {
    type RawAssetStorage = (
        String,
        String,
        String,
        i64,
        String,
        i64,
        String,
        i32,
        String,
    );
    let row: Option<RawAssetStorage> = sqlx::query_as(
        "SELECT a.digest_algorithm, a.content_digest, a.media_format, a.byte_size, \
                    a.lifecycle_state, l.volume_id, l.relative_path, l.generation, l.state \
             FROM media_asset a JOIN asset_location l ON l.asset_id = a.id \
             WHERE a.id = $1 AND l.state IN ('published', 'verified') \
             ORDER BY l.generation DESC LIMIT 1",
    )
    .bind(asset.raw())
    .fetch_optional(pool)
    .await?;
    Ok(row.map(
        |(
            digest_algorithm,
            content_digest,
            media_format,
            byte_size,
            lifecycle,
            volume_id,
            relative_path,
            generation,
            state,
        )| AssetStorage {
            asset,
            digest_algorithm,
            content_digest,
            media_format,
            byte_size,
            lifecycle,
            volume_id,
            relative_path,
            generation,
            state,
        },
    ))
}

/// Switch the recorded location to a verified copy on another volume.
///
/// The bytes must already be published and digest-verified on the target. The
/// transaction inserts the new generation as `verified` and retires the old
/// generation; the caller then removes the old object and marks it reclaimed.
///
/// # Errors
/// Returns [`StoreError::AssetNotAvailable`] for a non-available asset,
/// [`StoreError::NotFound`] for a stale generation and [`StoreError`] for database
/// failure.
#[allow(clippy::too_many_arguments)] // explicit location/ownership inputs, no hidden struct
pub async fn switch_location_after_copy(
    pool: &PgPool,
    asset: MediaAssetId,
    from_generation: i32,
    target_volume_id: i64,
    target_relative_path: &str,
    byte_size: i64,
    owner_epoch: i64,
    attempt: Option<super::jobs::AttemptFence>,
) -> Result<i32, StoreError> {
    if byte_size <= 0 || owner_epoch <= 0 {
        return Err(StoreError::InvalidInput(
            "byte size and owner epoch must be positive".to_owned(),
        ));
    }
    let mut tx = pool.begin().await?;
    // Serialize the location switch on the asset row. The job fence is verified
    // after this resource lock and immediately before the commit, so a stale move
    // cannot switch the catalog to a target object it copied before a retry
    // became authoritative.
    let lifecycle: Option<(String,)> =
        sqlx::query_as("SELECT lifecycle_state FROM media_asset WHERE id = $1 FOR UPDATE")
            .bind(asset.raw())
            .fetch_optional(&mut *tx)
            .await?;
    match lifecycle {
        None => return Err(StoreError::NotFound),
        Some((state,)) if state != "available" => {
            return Err(StoreError::AssetNotAvailable { state });
        }
        Some(_) => {}
    }
    let existing: Option<(i32, String)> = sqlx::query_as(
        "SELECT generation, state FROM asset_location \
         WHERE asset_id = $1 AND generation = $2",
    )
    .bind(asset.raw())
    .bind(from_generation)
    .fetch_optional(&mut *tx)
    .await?;
    let Some((generation, state)) = existing else {
        return Err(StoreError::NotFound);
    };
    if generation != from_generation || !matches!(state.as_str(), "published" | "verified") {
        return Err(StoreError::NotFound);
    }
    let next_generation: i32 = sqlx::query_scalar(
        "SELECT COALESCE(MAX(generation), 0) + 1 FROM asset_location WHERE asset_id = $1",
    )
    .bind(asset.raw())
    .fetch_one(&mut *tx)
    .await?;
    sqlx::query(
        "INSERT INTO asset_location \
         (asset_id, volume_id, relative_path, byte_size, state, generation, owner_epoch, \
          published_at, verified_at) \
         VALUES ($1, $2, $3, $4, 'verified', $5, $6, now(), now())",
    )
    .bind(asset.raw())
    .bind(target_volume_id)
    .bind(target_relative_path)
    .bind(byte_size)
    .bind(next_generation)
    .bind(owner_epoch)
    .execute(&mut *tx)
    .await?;
    let retired = sqlx::query(
        "UPDATE asset_location SET state = 'retired', retired_at = now() \
         WHERE asset_id = $1 AND generation = $2 AND state IN ('published', 'verified')",
    )
    .bind(asset.raw())
    .bind(from_generation)
    .execute(&mut *tx)
    .await?;
    if retired.rows_affected() == 0 {
        return Err(StoreError::NotFound);
    }
    if let Some(fence) = attempt {
        fence.verify_running(&mut tx).await?;
    }
    tx.commit().await?;
    Ok(next_generation)
}

/// Mark a retired location reclaimed after its object was removed.
///
/// # Errors
/// Returns [`StoreError::NotFound`] when no matching retired location exists.
pub async fn mark_location_reclaimed(
    pool: &PgPool,
    asset: MediaAssetId,
    generation: i32,
) -> Result<(), StoreError> {
    let updated = sqlx::query(
        "UPDATE asset_location SET state = 'reclaimed', reclaimed_at = now() \
         WHERE asset_id = $1 AND generation = $2            AND state IN ('retired', 'published', 'verified')",
    )
    .bind(asset.raw())
    .bind(generation)
    .execute(pool)
    .await?;
    if updated.rows_affected() == 0 {
        return Err(StoreError::NotFound);
    }
    Ok(())
}

/// Every retired location of an asset whose object has not yet been removed.
///
/// A move commits the new reference before it removes the old object. If the
/// removal is interrupted, the old generation stays `retired`/unreclaimed and a
/// later move must be able to finish the cleanup safely. Returns
/// `(generation, volume_id, relative_path)` in generation order.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn retired_locations(
    pool: &PgPool,
    asset: MediaAssetId,
) -> Result<Vec<(i32, i64, String)>, StoreError> {
    Ok(sqlx::query_as(
        "SELECT generation, volume_id, relative_path FROM asset_location \
         WHERE asset_id = $1 AND state = 'retired' AND reclaimed_at IS NULL \
         ORDER BY generation",
    )
    .bind(asset.raw())
    .fetch_all(pool)
    .await?)
}

/// Whether one of the asset's current (non-retired) generations still points at
/// the same volume and relative path.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn current_location_matches(
    pool: &PgPool,
    asset: MediaAssetId,
    volume_id: i64,
    relative_path: &str,
) -> Result<bool, StoreError> {
    let row: (bool,) = sqlx::query_as(
        "SELECT EXISTS (SELECT 1 FROM asset_location \
         WHERE asset_id = $1 AND volume_id = $2 AND relative_path = $3 \
           AND state IN ('published', 'verified'))",
    )
    .bind(asset.raw())
    .bind(volume_id)
    .bind(relative_path)
    .fetch_one(pool)
    .await?;
    Ok(row.0)
}

/// Public identifier of a registered volume.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn volume_public_id(
    pool: &PgPool,
    volume: i64,
) -> Result<Option<PublicId<kind::StorageVolume>>, StoreError> {
    let row: Option<(Uuid,)> = sqlx::query_as("SELECT public_id FROM storage_volume WHERE id = $1")
        .bind(volume)
        .fetch_optional(pool)
        .await?;
    Ok(row.map(|(public_id,)| PublicId::from_uuid(public_id)))
}

type RawVolumeRecord = (i64, Uuid, String, String, String, String, i64, i32, i64);

/// One registered volume's administrative view.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VolumeRecord {
    /// Internal key.
    pub id: i64,
    /// Public identifier.
    pub public_id: PublicId<kind::StorageVolume>,
    /// Display name.
    pub name: String,
    /// Kind.
    pub kind: String,
    /// Absolute mount path.
    pub mount_path: String,
    /// Status.
    pub status: String,
    /// Owner epoch.
    pub owner_epoch: i64,
    /// Placement priority.
    pub priority: i32,
    /// Free-space reserve.
    pub min_free_bytes: u64,
}

/// Bounded inventory summary for one storage volume.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct VolumeInventory {
    /// Location records attached to the volume.
    pub locations: i64,
    /// Sum of location byte sizes.
    pub bytes: i64,
    /// Locations in staged state.
    pub staged: i64,
    /// Locations in published state.
    pub published: i64,
    /// Locations in verified state.
    pub verified: i64,
    /// Locations in failed state.
    pub failed: i64,
}

/// Read one volume and its authoritative location inventory.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn volume_detail(
    pool: &PgPool,
    public_id: PublicId<kind::StorageVolume>,
) -> Result<Option<(VolumeRecord, VolumeInventory)>, StoreError> {
    #[allow(clippy::type_complexity)]
    let row: Option<(i64, Uuid, String, String, String, String, i64, i32, i64)> = sqlx::query_as(
        "SELECT id, public_id, name, kind, mount_path, status, owner_epoch, \
                    placement_priority, min_free_bytes \
             FROM storage_volume WHERE public_id = $1",
    )
    .bind(public_id.as_uuid())
    .fetch_optional(pool)
    .await?;
    let Some((id, public_id, name, kind, mount_path, status, owner_epoch, priority, min_free)) =
        row
    else {
        return Ok(None);
    };
    let (locations, bytes, staged, published, verified, failed): (i64, i64, i64, i64, i64, i64) =
        sqlx::query_as(
            "SELECT count(*)::bigint, COALESCE(sum(byte_size), 0)::bigint, \
                    count(*) FILTER (WHERE state = 'staged')::bigint, \
                    count(*) FILTER (WHERE state = 'published')::bigint, \
                    count(*) FILTER (WHERE state = 'verified')::bigint, \
                    count(*) FILTER (WHERE state = 'failed')::bigint \
             FROM asset_location WHERE volume_id = $1",
        )
        .bind(id)
        .fetch_one(pool)
        .await?;
    Ok(Some((
        VolumeRecord {
            id,
            public_id: PublicId::from_uuid(public_id),
            name,
            kind,
            mount_path,
            status,
            owner_epoch,
            priority,
            min_free_bytes: u64::try_from(min_free).unwrap_or(0),
        },
        VolumeInventory {
            locations,
            bytes,
            staged,
            published,
            verified,
            failed,
        },
    )))
}

/// List registered volumes ordered by priority then id.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn volumes(pool: &PgPool) -> Result<Vec<VolumeRecord>, StoreError> {
    let rows: Vec<RawVolumeRecord> = sqlx::query_as(
        "SELECT id, public_id, name, kind, mount_path, status, owner_epoch, \
                placement_priority, min_free_bytes \
         FROM storage_volume ORDER BY placement_priority, id",
    )
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(
            |(id, public_id, name, kind, mount_path, status, owner_epoch, priority, min_free)| {
                VolumeRecord {
                    id,
                    public_id: PublicId::from_uuid(public_id),
                    name,
                    kind,
                    mount_path,
                    status,
                    owner_epoch,
                    priority,
                    min_free_bytes: u64::try_from(min_free).unwrap_or(0),
                }
            },
        )
        .collect())
}

/// Update volume status/placement with owner-epoch optimistic checking.
///
/// A successful administrative change increments the owner epoch, fencing
/// in-flight publishers from the old configuration.
///
/// # Errors
/// Returns [`StoreError::RevisionConflict`] for a stale epoch and
/// [`StoreError::NotFound`] for an unknown volume.
pub async fn update_volume_control(
    pool: &PgPool,
    volume: PublicId<kind::StorageVolume>,
    status: StoredVolumeStatus,
    priority: i32,
    min_free_bytes: u64,
    expected_owner_epoch: i64,
) -> Result<i64, StoreError> {
    if !(0..=10_000).contains(&priority) || min_free_bytes > i64::MAX as u64 {
        return Err(StoreError::InvalidInput(
            "volume placement values are out of range".to_owned(),
        ));
    }
    let min_free = i64::try_from(min_free_bytes)
        .map_err(|_| StoreError::InvalidInput("min_free_bytes too large".to_owned()))?;
    let row: Option<(i64,)> = sqlx::query_as(
        "UPDATE storage_volume SET status = $2, placement_priority = $3, \
                min_free_bytes = $4, owner_epoch = owner_epoch + 1, updated_at = now() \
         WHERE public_id = $1 AND owner_epoch = $5 RETURNING owner_epoch",
    )
    .bind(volume.as_uuid())
    .bind(status.as_str())
    .bind(priority)
    .bind(min_free)
    .bind(expected_owner_epoch)
    .fetch_optional(pool)
    .await?;
    if let Some((epoch,)) = row {
        return Ok(epoch);
    }
    let exists: Option<(i32,)> =
        sqlx::query_as("SELECT 1 FROM storage_volume WHERE public_id = $1")
            .bind(volume.as_uuid())
            .fetch_optional(pool)
            .await?;
    if exists.is_some() {
        Err(StoreError::RevisionConflict {
            scope: "storage_volume.owner_epoch".to_owned(),
        })
    } else {
        Err(StoreError::NotFound)
    }
}

/// Resolve a Media Asset public id to its internal key.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn asset_key(
    pool: &PgPool,
    public_id: PublicId<kind::MediaAsset>,
) -> Result<Option<MediaAssetId>, StoreError> {
    let row: Option<(i64,)> = sqlx::query_as("SELECT id FROM media_asset WHERE public_id = $1")
        .bind(public_id.as_uuid())
        .fetch_optional(pool)
        .await?;
    row.map(|(id,)| {
        MediaAssetId::new(id).map_err(|error| StoreError::InvalidInput(error.to_string()))
    })
    .transpose()
}

/// Audit row written atomically with a worker quarantine transition.
#[derive(Debug, Clone, Copy)]
pub struct QuarantineAudit<'a> {
    /// Stable audit action code.
    pub action: &'a str,
    /// Audit target (the asset public identifier).
    pub target: &'a str,
    /// Human-readable detail.
    pub detail: &'a str,
}

/// Quarantine or release a media asset without deleting its bytes.
///
/// # Errors
/// Returns [`StoreError::NotFound`] for an unknown asset and
/// [`StoreError::InvalidInput`] for an invalid state transition.
pub async fn set_asset_quarantine(
    pool: &PgPool,
    asset: i64,
    quarantine: bool,
    now: Timestamp,
) -> Result<(), StoreError> {
    set_asset_quarantine_fenced(pool, asset, quarantine, now, None, None).await
}

/// Apply a quarantine transition fenced to a claimed job attempt.
///
/// The asset row lock is acquired before the job-row fence: a handler stalled on
/// a contended asset must not hold its job row while waiting. Once the asset lock
/// is ours, the job epoch is locked and verified in the same transaction, so a
/// replacement that won while we waited makes this transition fail and roll back
/// instead of committing stale state. When `audit` is supplied the audit row is
/// inserted under the same fence and transaction, so a stale attempt can neither
/// quarantine the asset nor add an audit record.
///
/// # Errors
/// Returns [`StoreError::StaleAttempt`] when a retry owns the job, plus the normal
/// state/validation errors.
pub async fn set_asset_quarantine_fenced(
    pool: &PgPool,
    asset: i64,
    quarantine: bool,
    now: Timestamp,
    attempt: Option<super::jobs::AttemptFence>,
    audit: Option<QuarantineAudit<'_>>,
) -> Result<(), StoreError> {
    let mut transaction = pool.begin().await?;
    // Potentially blocking resource lock first; never hold the job row across it.
    let row: Option<(String,)> =
        sqlx::query_as("SELECT lifecycle_state FROM media_asset WHERE id = $1 FOR UPDATE")
            .bind(asset)
            .fetch_optional(&mut *transaction)
            .await?;
    if let Some(fence) = attempt {
        fence.verify_running(&mut transaction).await?;
    }
    let Some((state,)) = row else {
        return Err(StoreError::NotFound);
    };
    if quarantine && state != "available" {
        return Err(StoreError::InvalidInput(format!(
            "asset in state {state} cannot be quarantined"
        )));
    }
    if !quarantine && state != "quarantined" {
        return Err(StoreError::InvalidInput(format!(
            "asset in state {state} is not quarantined"
        )));
    }
    if quarantine {
        sqlx::query(
            "UPDATE media_asset SET lifecycle_state = 'quarantined', \
                    quarantined_at = to_timestamp($2::bigint / 1000.0) WHERE id = $1",
        )
        .bind(asset)
        .bind(i64::try_from(now.as_millis()).unwrap_or(i64::MAX))
        .execute(&mut *transaction)
        .await?;
    } else {
        sqlx::query(
            "UPDATE media_asset SET lifecycle_state = 'available', quarantined_at = NULL \
             WHERE id = $1",
        )
        .bind(asset)
        .execute(&mut *transaction)
        .await?;
    }
    if let Some(audit) = audit {
        super::operations::insert_audit_in_tx(
            &mut transaction,
            "worker",
            audit.action,
            audit.target,
            audit.detail,
        )
        .await?;
    }
    transaction.commit().await?;
    Ok(())
}

// ------------------------------------------------------------------------- //
// Administrative Storage Asset inventory
// ------------------------------------------------------------------------- //

/// Filters for the bounded Storage Asset inventory.
#[derive(Debug, Clone, Copy)]
pub struct AssetInventoryFilter<'a> {
    /// Maximum rows (1..=100).
    pub limit: i64,
    /// Last asset public id from the previous page.
    pub cursor: Option<Uuid>,
    /// Storage Volume public id.
    pub volume: Option<Uuid>,
    /// Media format.
    pub format: Option<&'a str>,
    /// `available`, `quarantined` or `unavailable`.
    pub availability: Option<&'a str>,
    /// Exact location integrity state.
    pub integrity: Option<&'a str>,
    /// Preferred asset status.
    pub preferred: Option<bool>,
    /// Quarantine status.
    pub quarantined: Option<bool>,
    /// Active Track asset lock.
    pub locked: Option<bool>,
    /// Canonical Track public id.
    pub track: Option<Uuid>,
    /// Inclusive creation lower bound.
    pub from_ms: Option<i64>,
    /// Exclusive creation upper bound.
    pub to_ms: Option<i64>,
}

/// One safe administrative Storage Asset row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssetInventoryItem {
    /// Asset public id.
    pub public_id: PublicId<kind::MediaAsset>,
    /// Canonical Track public id.
    pub track: PublicId<kind::Track>,
    /// Media format.
    pub media_format: String,
    /// Digest algorithm.
    pub digest_algorithm: String,
    /// Content digest.
    pub content_digest: String,
    /// Current Storage Volume.
    pub volume: Option<PublicId<kind::StorageVolume>>,
    /// Safe relative path.
    pub relative_path: Option<String>,
    /// Byte size.
    pub byte_size: i64,
    /// Duration.
    pub duration_ms: Option<i64>,
    /// Sample rate.
    pub sample_rate_hz: Option<i32>,
    /// Channels.
    pub channel_count: Option<i16>,
    /// Bitrate.
    pub bitrate_kbps: Option<i32>,
    /// Lifecycle state.
    pub lifecycle_state: String,
    /// Current location state.
    pub location_state: Option<String>,
    /// Whether this is the Track's preferred asset.
    pub preferred: bool,
    /// Whether the asset is quarantined.
    pub quarantined: bool,
    /// Whether an active asset lock exists.
    pub locked: bool,
    /// Creation time.
    pub created_at_ms: i64,
    /// Current location creation time.
    pub location_created_at_ms: Option<i64>,
    /// Last verification time.
    pub verified_at_ms: Option<i64>,
    /// Quarantine time.
    pub quarantined_at_ms: Option<i64>,
}

/// Bounded Storage Asset page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssetInventoryPage {
    /// Items in reverse asset-creation order.
    pub items: Vec<AssetInventoryItem>,
    /// Cursor for the next page.
    pub next_cursor: Option<PublicId<kind::MediaAsset>>,
}

/// List the administrative Storage Asset inventory without filesystem I/O.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
#[allow(clippy::too_many_lines)] // bounded inventory query/mapping
pub async fn list_assets(
    pool: &PgPool,
    filter: AssetInventoryFilter<'_>,
) -> Result<AssetInventoryPage, StoreError> {
    let rows: Vec<(String,)> = sqlx::query_as(
        "SELECT json_build_object( \
                'assetId', a.public_id::text, 'trackId', t.public_id::text, \
                'format', a.media_format, 'digestAlgorithm', a.digest_algorithm, \
                'contentDigest', a.content_digest, \
                'volumeId', v.public_id::text, 'relativePath', l.relative_path, \
                'byteSize', a.byte_size, 'durationMs', a.duration_ms, \
                'sampleRateHz', a.sample_rate_hz, 'channelCount', a.channel_count, \
                'bitrateKbps', a.bitrate_kbps, 'lifecycleState', a.lifecycle_state, \
                'locationState', l.state, \
                'preferred', (t.preferred_asset_id = a.id), \
                'quarantined', (a.lifecycle_state = 'quarantined'), \
                'locked', EXISTS (SELECT 1 FROM track_asset_lock k \
                   WHERE k.track_id = t.id AND k.released_at IS NULL), \
                'createdAtMs', (EXTRACT(EPOCH FROM a.created_at) * 1000)::bigint, \
                'locationCreatedAtMs', (EXTRACT(EPOCH FROM l.created_at) * 1000)::bigint, \
                'verifiedAtMs', (EXTRACT(EPOCH FROM l.verified_at) * 1000)::bigint, \
                'quarantinedAtMs', (EXTRACT(EPOCH FROM a.quarantined_at) * 1000)::bigint)::text \
           FROM media_asset a \
           JOIN track t ON t.id = a.track_id \
           LEFT JOIN LATERAL ( \
                SELECT x.volume_id, x.relative_path, x.state, x.created_at, x.verified_at \
                  FROM asset_location x WHERE x.asset_id = a.id \
                 ORDER BY x.generation DESC LIMIT 1) l ON TRUE \
           LEFT JOIN storage_volume v ON v.id = l.volume_id \
          WHERE ($1::uuid IS NULL OR a.id < (SELECT id FROM media_asset WHERE public_id = $1)) \
            AND ($2::uuid IS NULL OR v.public_id = $2) \
            AND ($3::text IS NULL OR a.media_format = $3) \
            AND ($4::text IS NULL OR $4 = 'available' AND a.lifecycle_state = 'available' \
                 AND l.state = 'verified' \
                 OR $4 = 'quarantined' AND a.lifecycle_state = 'quarantined' \
                 OR $4 = 'unavailable' AND (l.state IS NULL OR l.state <> 'verified')) \
            AND ($5::text IS NULL OR l.state = $5) \
            AND ($6::bool IS NULL OR (t.preferred_asset_id = a.id) = $6) \
            AND ($7::bool IS NULL OR (a.lifecycle_state = 'quarantined') = $7) \
            AND ($8::bool IS NULL OR EXISTS (SELECT 1 FROM track_asset_lock k \
                   WHERE k.track_id = t.id AND k.released_at IS NULL) = $8) \
            AND ($9::uuid IS NULL OR t.public_id = $9) \
            AND ($10::bigint IS NULL OR a.created_at >= to_timestamp($10::bigint / 1000.0)) \
            AND ($11::bigint IS NULL OR a.created_at < to_timestamp($11::bigint / 1000.0)) \
          ORDER BY a.id DESC LIMIT $12",
    )
    .bind(filter.cursor)
    .bind(filter.volume)
    .bind(filter.format)
    .bind(filter.availability)
    .bind(filter.integrity)
    .bind(filter.preferred)
    .bind(filter.quarantined)
    .bind(filter.locked)
    .bind(filter.track)
    .bind(filter.from_ms)
    .bind(filter.to_ms)
    .bind(filter.limit)
    .fetch_all(pool)
    .await?;
    let mut items = Vec::with_capacity(rows.len());
    for (raw,) in rows {
        let row: serde_json::Value = serde_json::from_str(&raw).map_err(|error| {
            StoreError::InvalidInput(format!("invalid asset inventory row: {error}"))
        })?;
        let text = |key: &str| row.get(key).and_then(serde_json::Value::as_str);
        let number = |key: &str| row.get(key).and_then(serde_json::Value::as_i64);
        let boolean = |key: &str| {
            row.get(key)
                .and_then(serde_json::Value::as_bool)
                .unwrap_or(false)
        };
        let asset = text("assetId")
            .and_then(|value| Uuid::parse_str(value).ok())
            .ok_or_else(|| StoreError::InvalidInput("asset inventory missing id".to_owned()))?;
        let track = text("trackId")
            .and_then(|value| Uuid::parse_str(value).ok())
            .ok_or_else(|| StoreError::InvalidInput("asset inventory missing track".to_owned()))?;
        items.push(AssetInventoryItem {
            public_id: PublicId::<kind::MediaAsset>::from_uuid(asset),
            track: PublicId::<kind::Track>::from_uuid(track),
            media_format: text("format").unwrap_or_default().to_owned(),
            digest_algorithm: text("digestAlgorithm").unwrap_or_default().to_owned(),
            content_digest: text("contentDigest").unwrap_or_default().to_owned(),
            volume: text("volumeId")
                .and_then(|value| Uuid::parse_str(value).ok())
                .map(PublicId::<kind::StorageVolume>::from_uuid),
            relative_path: text("relativePath").map(ToOwned::to_owned),
            byte_size: number("byteSize").unwrap_or(0),
            duration_ms: number("durationMs"),
            sample_rate_hz: number("sampleRateHz").and_then(|value| i32::try_from(value).ok()),
            channel_count: number("channelCount").and_then(|value| i16::try_from(value).ok()),
            bitrate_kbps: number("bitrateKbps").and_then(|value| i32::try_from(value).ok()),
            lifecycle_state: text("lifecycleState").unwrap_or_default().to_owned(),
            location_state: text("locationState").map(ToOwned::to_owned),
            preferred: boolean("preferred"),
            quarantined: boolean("quarantined"),
            locked: boolean("locked"),
            created_at_ms: number("createdAtMs").unwrap_or(0),
            location_created_at_ms: number("locationCreatedAtMs"),
            verified_at_ms: number("verifiedAtMs"),
            quarantined_at_ms: number("quarantinedAtMs"),
        });
    }
    let next_cursor = (i64::try_from(items.len()).unwrap_or(i64::MAX) >= filter.limit)
        .then(|| items.last().map(|item| item.public_id))
        .flatten();
    Ok(AssetInventoryPage { items, next_cursor })
}

// ------------------------------------------------------------------------- //
// PROD-06 — self-contained single-asset read
// ------------------------------------------------------------------------- //

/// Read one Storage Asset by public id for an authorized operator.
///
/// The projection is identical to the bounded inventory row: scalar metadata and
/// a volume-relative path only, never an absolute filesystem path.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn asset_detail(
    pool: &PgPool,
    asset: PublicId<kind::MediaAsset>,
) -> Result<Option<AssetInventoryItem>, StoreError> {
    let row: Option<(String,)> = sqlx::query_as(
        "SELECT json_build_object( \
                'assetId', a.public_id::text, 'trackId', t.public_id::text, \
                'format', a.media_format, 'digestAlgorithm', a.digest_algorithm, \
                'contentDigest', a.content_digest, \
                'volumeId', v.public_id::text, 'relativePath', l.relative_path, \
                'byteSize', a.byte_size, 'durationMs', a.duration_ms, \
                'sampleRateHz', a.sample_rate_hz, 'channelCount', a.channel_count, \
                'bitrateKbps', a.bitrate_kbps, 'lifecycleState', a.lifecycle_state, \
                'locationState', l.state, \
                'preferred', (t.preferred_asset_id = a.id), \
                'quarantined', (a.lifecycle_state = 'quarantined'), \
                'locked', EXISTS (SELECT 1 FROM track_asset_lock k \
                   WHERE k.track_id = t.id AND k.released_at IS NULL), \
                'createdAtMs', (EXTRACT(EPOCH FROM a.created_at) * 1000)::bigint, \
                'locationCreatedAtMs', (EXTRACT(EPOCH FROM l.created_at) * 1000)::bigint, \
                'verifiedAtMs', (EXTRACT(EPOCH FROM l.verified_at) * 1000)::bigint, \
                'quarantinedAtMs', (EXTRACT(EPOCH FROM a.quarantined_at) * 1000)::bigint)::text \
           FROM media_asset a \
           JOIN track t ON t.id = a.track_id \
           LEFT JOIN LATERAL ( \
                SELECT x.volume_id, x.relative_path, x.state, x.created_at, x.verified_at \
                  FROM asset_location x WHERE x.asset_id = a.id \
                 ORDER BY x.generation DESC LIMIT 1) l ON TRUE \
           LEFT JOIN storage_volume v ON v.id = l.volume_id \
          WHERE a.public_id = $1",
    )
    .bind(asset.as_uuid())
    .fetch_optional(pool)
    .await?;
    let Some((raw,)) = row else {
        return Ok(None);
    };
    let row: serde_json::Value = serde_json::from_str(&raw)
        .map_err(|error| StoreError::InvalidInput(format!("invalid asset detail row: {error}")))?;
    let text = |key: &str| row.get(key).and_then(serde_json::Value::as_str);
    let number = |key: &str| row.get(key).and_then(serde_json::Value::as_i64);
    let boolean = |key: &str| {
        row.get(key)
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(false)
    };
    let public_id = text("assetId")
        .and_then(|value| Uuid::parse_str(value).ok())
        .ok_or_else(|| StoreError::InvalidInput("asset detail missing id".to_owned()))?;
    let track = text("trackId")
        .and_then(|value| Uuid::parse_str(value).ok())
        .ok_or_else(|| StoreError::InvalidInput("asset detail missing track".to_owned()))?;
    Ok(Some(AssetInventoryItem {
        public_id: PublicId::<kind::MediaAsset>::from_uuid(public_id),
        track: PublicId::<kind::Track>::from_uuid(track),
        media_format: text("format").unwrap_or_default().to_owned(),
        digest_algorithm: text("digestAlgorithm").unwrap_or_default().to_owned(),
        content_digest: text("contentDigest").unwrap_or_default().to_owned(),
        volume: text("volumeId")
            .and_then(|value| Uuid::parse_str(value).ok())
            .map(PublicId::<kind::StorageVolume>::from_uuid),
        relative_path: text("relativePath").map(ToOwned::to_owned),
        byte_size: number("byteSize").unwrap_or(0),
        duration_ms: number("durationMs"),
        sample_rate_hz: number("sampleRateHz").and_then(|value| i32::try_from(value).ok()),
        channel_count: number("channelCount").and_then(|value| i16::try_from(value).ok()),
        bitrate_kbps: number("bitrateKbps").and_then(|value| i32::try_from(value).ok()),
        lifecycle_state: text("lifecycleState").unwrap_or_default().to_owned(),
        location_state: text("locationState").map(ToOwned::to_owned),
        preferred: boolean("preferred"),
        quarantined: boolean("quarantined"),
        locked: boolean("locked"),
        created_at_ms: number("createdAtMs").unwrap_or(0),
        location_created_at_ms: number("locationCreatedAtMs"),
        verified_at_ms: number("verifiedAtMs"),
        quarantined_at_ms: number("quarantinedAtMs"),
    }))
}
