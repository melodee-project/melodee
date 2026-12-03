//! Cross-volume moves and atomic asset reclamation (S2-02).
//!
//! A move is **copy → verify → switch reference → reclaim**, never an assumed
//! rename. The target copy is digest-verified before the database switches to a
//! new location generation; the old generation is retired, then removed with the
//! volume owner epoch. A reclaimed asset is claimed atomically first, so a new pin
//! or preferred reference either wins or is refused.
//!
//! Failure at any checkpoint leaves a recoverable state:
//! * target copy exists but DB switch failed → deterministic object can be reused;
//! * DB switched but old unlink failed → old row stays `retired` for retry;
//! * reclaim claimed but unlink failed → asset stays `reclaiming` and is retried,
//!   never silently returned to service.

use melodee_domain::ids::MediaAssetId;
use melodee_domain::reporting::Timestamp;
use sqlx::PgPool;

use crate::storage::{
    MediaFormat, PublishedObject, ReclaimAuthorization, ReclaimRefusal, StorageError, Volume,
};
use crate::store::StoreError;
use crate::store::storage as storage_store;

/// Failure of a move/reclaim operation.
#[derive(Debug)]
pub enum LifecycleError {
    /// Database/catalog failure.
    Store(StoreError),
    /// Filesystem/storage failure.
    Storage(StorageError),
    /// The volume handle is not mounted in this process.
    VolumeUnavailable {
        /// Database volume key.
        volume_id: i64,
    },
    /// The recorded format is not supported by this build.
    UnsupportedFormat {
        /// Stored format.
        format: String,
    },
    /// Available capacity cannot satisfy the required bytes plus reserve.
    InsufficientCapacity {
        /// Required bytes including reserve.
        needed: u64,
        /// Measured free bytes.
        available: u64,
    },
    /// A mounted handle does not match the recorded volume identity.
    VolumeIdentityMismatch {
        /// Database volume key.
        volume_id: i64,
    },
    /// The object size differs from the recorded metadata.
    SizeMismatch {
        /// Expected size.
        expected: u64,
        /// Measured size.
        actual: u64,
    },
}

impl LifecycleError {
    /// Stable reason code.
    #[must_use]
    pub fn reason_code(&self) -> &'static str {
        match self {
            Self::Store(error) => error.reason_code(),
            Self::Storage(error) => error.reason_code(),
            Self::VolumeUnavailable { .. } => "storage.volume_unavailable",
            Self::UnsupportedFormat { .. } => "storage.unsupported_format",
            Self::InsufficientCapacity { .. } => "storage.insufficient_capacity",
            Self::VolumeIdentityMismatch { .. } => "storage.volume_identity_mismatch",
            Self::SizeMismatch { .. } => "storage.size_mismatch",
        }
    }
}

impl core::fmt::Display for LifecycleError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Store(error) => write!(formatter, "{error}"),
            Self::Storage(error) => write!(formatter, "{error}"),
            Self::VolumeUnavailable { volume_id } => {
                write!(formatter, "storage volume {volume_id} is not mounted")
            }
            Self::UnsupportedFormat { format } => {
                write!(formatter, "stored format {format:?} is not supported")
            }
            Self::InsufficientCapacity { needed, available } => write!(
                formatter,
                "volume needs {needed} bytes (including reserve) but has {available}"
            ),
            Self::VolumeIdentityMismatch { volume_id } => {
                write!(
                    formatter,
                    "mounted handle does not match storage volume {volume_id}"
                )
            }
            Self::SizeMismatch { expected, actual } => write!(
                formatter,
                "published object is {actual} bytes, expected {expected}"
            ),
        }
    }
}

impl core::error::Error for LifecycleError {}

impl From<StoreError> for LifecycleError {
    fn from(error: StoreError) -> Self {
        Self::Store(error)
    }
}

impl From<StorageError> for LifecycleError {
    fn from(error: StorageError) -> Self {
        Self::Storage(error)
    }
}

fn blocking_join_error(operation: &'static str, error: &tokio::task::JoinError) -> LifecycleError {
    LifecycleError::Storage(StorageError::Io {
        operation,
        path: None,
        source: std::io::Error::other(format!("blocking task failed: {error}")),
    })
}

/// Result of one cross-volume move.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MoveOutcome {
    /// New location generation.
    pub generation: i32,
    /// Published target object.
    pub target: PublishedObject,
    /// Whether the old object was reclaimed immediately.
    pub old_reclaimed: bool,
}

/// Result of one asset reclamation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReclaimOutcome {
    /// Locations removed or already absent.
    pub locations: u64,
    /// Bytes measured before unlink.
    pub bytes: u64,
}

/// Copy, verify, switch and reclaim one asset between two mounted volumes.
///
/// `min_free_bytes` is the target volume's configured reserve. The target must
/// already be writable and identity-verified by [`Volume::open`].
///
/// # Errors
/// Returns [`LifecycleError`] for capacity, filesystem, format or database failure.
#[allow(clippy::too_many_arguments, clippy::too_many_lines)] // explicit storage inputs and copy/verify/switch/reclaim sequence
pub async fn move_asset(
    pool: &PgPool,
    source: &Volume,
    target_volume_id: i64,
    target: &Volume,
    asset: MediaAssetId,
    target_owner_epoch: u64,
    min_free_bytes: u64,
    now: Timestamp,
    attempt: Option<crate::store::jobs::AttemptFence>,
) -> Result<MoveOutcome, LifecycleError> {
    let facts = storage_store::asset_storage(pool, asset)
        .await?
        .ok_or(StoreError::NotFound)?;
    let source_public = storage_store::volume_public_id(pool, facts.volume_id)
        .await?
        .ok_or(StoreError::NotFound)?;
    if source_public != source.public_id() {
        return Err(LifecycleError::VolumeIdentityMismatch {
            volume_id: facts.volume_id,
        });
    }
    let target_public = storage_store::volume_public_id(pool, target_volume_id)
        .await?
        .ok_or(StoreError::NotFound)?;
    if target_public != target.public_id() {
        return Err(LifecycleError::VolumeIdentityMismatch {
            volume_id: target_volume_id,
        });
    }
    if facts.lifecycle != "available" {
        return Err(StoreError::AssetNotAvailable {
            state: facts.lifecycle,
        }
        .into());
    }
    let format = MediaFormat::parse(&facts.media_format).ok_or_else(|| {
        LifecycleError::UnsupportedFormat {
            format: facts.media_format.clone(),
        }
    })?;
    let required = u64::try_from(facts.byte_size).unwrap_or(u64::MAX);
    let needed = required.saturating_add(min_free_bytes);
    let capacity_target = target.clone();
    let available = tokio::task::spawn_blocking(move || capacity_target.available_bytes())
        .await
        .map_err(|error| blocking_join_error("measure target capacity", &error))??;
    if available < needed {
        return Err(LifecycleError::InsufficientCapacity { needed, available });
    }

    // Open the source through the no-follow containment boundary so a replaced
    // object parent cannot make the move read outside its volume.
    let source_volume = source.clone();
    let source_relative = facts.relative_path.clone();
    let publish_target = target.clone();
    let content_digest = facts.content_digest.clone();
    let published = tokio::task::spawn_blocking(move || {
        let handle = source_volume.open_object(&source_relative)?;
        publish_target.publish(target_owner_epoch, &content_digest, format, handle)
    })
    .await
    .map_err(|error| blocking_join_error("publish moved object", &error))??;
    if published.byte_size != required {
        return Err(LifecycleError::SizeMismatch {
            expected: required,
            actual: published.byte_size,
        });
    }

    let generation = storage_store::switch_location_after_copy(
        pool,
        asset,
        facts.generation,
        target_volume_id,
        &published.relative_path,
        i64::try_from(published.byte_size).unwrap_or(i64::MAX),
        i64::try_from(target_owner_epoch).unwrap_or(i64::MAX),
        attempt,
    )
    .await?;

    // The old generation may be removed once the new one is durable. Any pin or
    // preferred reference is already represented by the asset lifecycle; a
    // playback/review pin keeps the old object for safety.
    // Another Track may reference the same physical object (reviewed distinct
    // recordings sharing bytes). In that case retire only this asset's location
    // row and keep the object for its other owners.
    let shared =
        storage_store::location_shared_with(pool, facts.volume_id, &facts.relative_path, asset)
            .await?;
    // A move to the same volume reuses the content-addressed object in place.
    // The old generation must not unlink the path the new generation references.
    let same_object =
        target_volume_id == facts.volume_id && published.relative_path == facts.relative_path;
    let protection = storage_store::reclaimability(pool, asset, now).await?;
    let old_reclaimed = if same_object || shared {
        storage_store::mark_location_reclaimed(pool, asset, facts.generation).await?;
        false
    } else {
        match source.reclaim(
            &facts.relative_path,
            &ReclaimAuthorization {
                owner_epoch: source.owner_epoch(),
                pinned: protection.pinned,
                active_playback: protection.active_playback,
            },
        ) {
            Ok(_)
            | Err(StorageError::ReclaimRefused {
                reason: ReclaimRefusal::NotFound,
            }) => {
                storage_store::mark_location_reclaimed(pool, asset, facts.generation).await?;
                true
            }
            Err(StorageError::ReclaimRefused { .. }) => false,
            Err(error) => return Err(error.into()),
        }
    };
    Ok(MoveOutcome {
        generation,
        target: published,
        old_reclaimed,
    })
}

/// Finish reclaiming retired generations left by an interrupted move.
///
/// Only objects that no current generation and no other asset reference are
/// removed. Shared bytes are marked reclaimed in the database without unlinking
/// them. Missing volume handles leave the retired row in place for a later
/// attempt, so cleanup never guesses a path or deletes a referenced object.
///
/// # Errors
/// Returns [`LifecycleError`] for filesystem or database failure.
pub async fn reclaim_retired(
    pool: &PgPool,
    volumes: &[(i64, Volume)],
    asset: MediaAssetId,
    now: Timestamp,
) -> Result<u64, LifecycleError> {
    let locations = storage_store::retired_locations(pool, asset).await?;
    let mut removed = 0_u64;
    for (generation, volume_id, relative_path) in locations {
        if storage_store::current_location_matches(pool, asset, volume_id, &relative_path).await? {
            storage_store::mark_location_reclaimed(pool, asset, generation).await?;
            continue;
        }
        if storage_store::location_shared_with(pool, volume_id, &relative_path, asset).await? {
            storage_store::mark_location_reclaimed(pool, asset, generation).await?;
            continue;
        }
        let Some(volume) = volumes
            .iter()
            .find(|(id, _)| *id == volume_id)
            .map(|(_, volume)| volume)
        else {
            continue;
        };
        let protection = storage_store::reclaimability(pool, asset, now).await?;
        if protection.pinned || protection.active_playback {
            continue;
        }
        match volume.reclaim(
            &relative_path,
            &ReclaimAuthorization {
                owner_epoch: volume.owner_epoch(),
                pinned: false,
                active_playback: false,
            },
        ) {
            Ok(_)
            | Err(StorageError::ReclaimRefused {
                reason: ReclaimRefusal::NotFound,
            }) => {
                storage_store::mark_location_reclaimed(pool, asset, generation).await?;
                removed = removed.saturating_add(1);
            }
            Err(StorageError::ReclaimRefused { .. }) => {}
            Err(error) => return Err(error.into()),
        }
    }
    Ok(removed)
}

/// Atomically claim and remove every owned object of an unreferenced asset.
///
/// `volumes` contains the mounted handles keyed by database volume id. A missing
/// handle leaves the asset claimed (`reclaiming`) so the operation can be retried
/// after the volume returns; it never falls back to a different path.
///
/// # Errors
/// Returns [`LifecycleError`] for filesystem/database failure.
pub async fn reclaim_asset(
    pool: &PgPool,
    volumes: &[(i64, Volume)],
    asset: MediaAssetId,
    owner: &str,
    now: Timestamp,
) -> Result<Option<ReclaimOutcome>, LifecycleError> {
    let Some(locations) = storage_store::claim_reclaim(pool, asset, owner, now).await? else {
        return Ok(None);
    };
    let mut removed = 0_u64;
    let mut bytes = 0_u64;
    for location in locations {
        let volume = volumes
            .iter()
            .find(|(id, _)| *id == location.volume_id)
            .map(|(_, volume)| volume)
            .ok_or(LifecycleError::VolumeUnavailable {
                volume_id: location.volume_id,
            })?;
        match volume.reclaim(
            &location.relative_path,
            &ReclaimAuthorization {
                owner_epoch: volume.owner_epoch(),
                pinned: false,
                active_playback: false,
            },
        ) {
            Ok(reclaimed) => {
                removed = removed.saturating_add(1);
                bytes = bytes.saturating_add(reclaimed.byte_size);
            }
            Err(StorageError::ReclaimRefused {
                reason: ReclaimRefusal::NotFound,
            }) => {}
            Err(error) => return Err(error.into()),
        }
        storage_store::mark_location_reclaimed(pool, asset, location.generation).await?;
    }
    storage_store::mark_asset_reclaimed(pool, asset, owner, now).await?;
    Ok(Some(ReclaimOutcome {
        locations: removed,
        bytes,
    }))
}
