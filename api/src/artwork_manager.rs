//! Artwork discovery manager: owner checks, provider selection, candidate
//! validation and conditional publication (ADR-0100).
//!
//! Provider adapters only return candidate references. This module owns every
//! decision: it applies owner locks and exclusions, requires verified identity,
//! downloads a bounded number of candidates, validates decoded pixels through
//! the ordinary artwork pipeline, and publishes with an expected primary or
//! additional identity so a manual upload always wins.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

use melodee_domain::reporting::Timestamp;
use sha2::{Digest, Sha256};
use sqlx::PgPool;
use sqlx::types::Uuid;

use crate::artwork::{
    self, ArtworkPurpose, ArtworkRole, OwnerKind, PublicationExpectation, PublicationOutcome,
    PublicationProvenance,
};
use crate::artwork_providers::{
    ArtworkRemoteSettings, ProviderCandidate, ProviderOutcome, ProviderStatus, download_candidate,
    resolve_identities_with_status, search_one_with_identity,
};
use crate::storage::Volume;
use crate::store::StoreError;
use crate::store::artwork_search::{self, TargetResult};

/// Minimum remote dimensions, independent per purpose.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct QualityFloor {
    /// Minimum width.
    pub width: u32,
    /// Minimum height.
    pub height: u32,
    /// Maximum aspect ratio deviation from square.
    pub max_aspect: f64,
}

/// Result of processing one durable target.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ManagerOutcome {
    /// A missing primary was filled.
    Filled {
        /// Artwork public id.
        artwork_id: Uuid,
        /// New revision.
        revision: i32,
        /// Winning provider.
        provider: String,
    },
    /// A current image was replaced.
    Replaced {
        /// Artwork public id.
        artwork_id: Uuid,
        /// New revision.
        revision: i32,
        /// Winning provider.
        provider: String,
    },
    /// Nothing changed because the target was already satisfied or no better
    /// candidate existed.
    Unchanged {
        /// Stable reason code.
        code: &'static str,
    },
    /// The target was skipped (stale, locked or disabled).
    Skipped {
        /// Stable reason code.
        code: &'static str,
        /// Optional retry delay.
        retry_after_ms: Option<i64>,
    },
    /// A temporary or provider failure left the current image in place.
    Failed {
        /// Stable reason code.
        code: &'static str,
        /// Optional retry delay.
        retry_after_ms: Option<i64>,
    },
    /// An operator decision is required.
    NeedsReview {
        /// Stable reason code.
        code: &'static str,
    },
}

impl ManagerOutcome {
    /// Map to the durable target result and safe outcome code.
    #[must_use]
    pub fn parts(&self) -> (TargetResult, &'static str, Option<i64>) {
        match self {
            Self::Filled { .. } => (TargetResult::Filled, "artwork.filled", None),
            Self::Replaced { .. } => (TargetResult::Replaced, "artwork.replaced", None),
            Self::Unchanged { code } => (TargetResult::Unchanged, code, None),
            Self::Skipped {
                code,
                retry_after_ms,
            } => (TargetResult::Skipped, code, *retry_after_ms),
            Self::Failed {
                code,
                retry_after_ms,
            } => (TargetResult::Failed, code, *retry_after_ms),
            Self::NeedsReview { code } => (TargetResult::NeedsReview, code, None),
        }
    }
}

fn owner_kind(value: &str) -> Option<OwnerKind> {
    match value {
        "artist" => Some(OwnerKind::Artist),
        "release" => Some(OwnerKind::Release),
        _ => None,
    }
}

fn purpose(value: &str) -> Option<ArtworkPurpose> {
    artwork::approved_purpose(value)
}

/// Remote quality floor for an owner kind and purpose.
#[must_use]
pub fn remote_floor(
    settings: &ArtworkRemoteSettings,
    owner: OwnerKind,
    purpose: ArtworkPurpose,
) -> QualityFloor {
    let quality = &settings.quality;
    let (width, height, aspect_percent) = match (owner, purpose) {
        (OwnerKind::Release, ArtworkPurpose::Front) => (
            quality.remote_release_width,
            quality.remote_release_height,
            quality.remote_release_aspect_percent,
        ),
        (OwnerKind::Artist, ArtworkPurpose::ArtistLogo) => (
            quality.remote_artist_logo_width,
            quality.remote_artist_logo_height,
            quality.remote_artist_logo_aspect_percent,
        ),
        _ => (
            quality.remote_artist_portrait_width,
            quality.remote_artist_portrait_height,
            quality.remote_artist_portrait_aspect_percent,
        ),
    };
    QualityFloor {
        width,
        height,
        max_aspect: f64::from(aspect_percent) / 100.0,
    }
}

/// Validate that an owner is active and eligible for artwork discovery.
async fn eligible_owner(
    pool: &PgPool,
    kind: OwnerKind,
    public_id: Uuid,
) -> Result<Result<(), &'static str>, StoreError> {
    match kind {
        OwnerKind::Artist => {
            let row: Option<(String,)> = sqlx::query_as(
                "SELECT kind FROM artist WHERE public_id = $1 AND retired_at IS NULL",
            )
            .bind(public_id)
            .fetch_optional(pool)
            .await?;
            Ok(match row {
                Some((kind,)) if kind == "system" => Err("artwork.owner.system"),
                Some(_) => Ok(()),
                None => Err("artwork.owner.missing"),
            })
        }
        OwnerKind::Release => {
            let row: Option<(i32,)> =
                sqlx::query_as("SELECT 1 FROM release WHERE public_id = $1 AND retired_at IS NULL")
                    .bind(public_id)
                    .fetch_optional(pool)
                    .await?;
            Ok(if row.is_some() {
                Ok(())
            } else {
                Err("artwork.owner.missing")
            })
        }
        _ => Ok(Err("artwork.owner.unsupported")),
    }
}

type CurrentImageRow = (
    Uuid,
    i32,
    String,
    Option<String>,
    i32,
    i32,
    String,
    i64,
    String,
);

#[derive(Debug, Clone)]
struct CurrentImage {
    public_id: Uuid,
    revision: i32,
    digest: String,
    fingerprint: Option<String>,
    width: u32,
    height: u32,
    media_type: String,
    storage_volume_id: i64,
    relative_path: String,
}

async fn current_primary_image(
    pool: &PgPool,
    kind: OwnerKind,
    owner: Uuid,
    purpose: ArtworkPurpose,
) -> Result<Option<CurrentImage>, StoreError> {
    let row: Option<CurrentImageRow> = sqlx::query_as(
        "SELECT public_id, revision, content_digest, visual_fingerprint, width, height, \
                media_type, storage_volume_id, relative_path \
         FROM artwork WHERE owner_kind = $1 AND owner_public_id = $2 \
           AND role = 'primary' AND purpose = $3 AND retired_at IS NULL",
    )
    .bind(kind.as_str())
    .bind(owner)
    .bind(purpose.as_str())
    .fetch_optional(pool)
    .await?;
    Ok(row.map(
        |(
            public_id,
            revision,
            digest,
            fingerprint,
            width,
            height,
            media_type,
            storage_volume_id,
            relative_path,
        )| CurrentImage {
            public_id,
            revision,
            digest,
            fingerprint,
            width: u32::try_from(width).unwrap_or(0),
            height: u32::try_from(height).unwrap_or(0),
            media_type,
            storage_volume_id,
            relative_path,
        },
    ))
}

async fn current_additional_image(
    pool: &PgPool,
    kind: OwnerKind,
    owner: Uuid,
    purpose: ArtworkPurpose,
    public_id: Uuid,
    revision: i32,
) -> Result<Option<CurrentImage>, StoreError> {
    let row: Option<CurrentImageRow> = sqlx::query_as(
        "SELECT public_id, revision, content_digest, visual_fingerprint, width, height, \
                media_type, storage_volume_id, relative_path \
         FROM artwork WHERE public_id = $1 AND revision = $2 \
           AND owner_kind = $3 AND owner_public_id = $4 AND role = 'additional' \
           AND purpose = $5 AND retired_at IS NULL",
    )
    .bind(public_id)
    .bind(revision)
    .bind(kind.as_str())
    .bind(owner)
    .bind(purpose.as_str())
    .fetch_optional(pool)
    .await?;
    Ok(row.map(
        |(
            public_id,
            revision,
            digest,
            fingerprint,
            width,
            height,
            media_type,
            storage_volume_id,
            relative_path,
        )| CurrentImage {
            public_id,
            revision,
            digest,
            fingerprint,
            width: u32::try_from(width).unwrap_or(0),
            height: u32::try_from(height).unwrap_or(0),
            media_type,
            storage_volume_id,
            relative_path,
        },
    ))
}

async fn additional_images(
    pool: &PgPool,
    kind: OwnerKind,
    owner: Uuid,
    purpose: ArtworkPurpose,
) -> Result<Vec<CurrentImage>, StoreError> {
    let rows: Vec<CurrentImageRow> = sqlx::query_as(
        "SELECT public_id, revision, content_digest, visual_fingerprint, width, height, \
                media_type, storage_volume_id, relative_path \
         FROM artwork WHERE owner_kind = $1 AND owner_public_id = $2 \
           AND role = 'additional' AND purpose = $3 AND retired_at IS NULL \
         ORDER BY width * height DESC, id",
    )
    .bind(kind.as_str())
    .bind(owner)
    .bind(purpose.as_str())
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(
            |(
                public_id,
                revision,
                digest,
                fingerprint,
                width,
                height,
                media_type,
                storage_volume_id,
                relative_path,
            )| CurrentImage {
                public_id,
                revision,
                digest,
                fingerprint,
                width: u32::try_from(width).unwrap_or(0),
                height: u32::try_from(height).unwrap_or(0),
                media_type,
                storage_volume_id,
                relative_path,
            },
        )
        .collect())
}

async fn read_current_bytes(
    pool: &PgPool,
    volume: &crate::storage::Volume,
    volume_id: i64,
    current: &CurrentImage,
) -> Option<Vec<u8>> {
    if current.storage_volume_id == volume_id {
        return volume.read_object(&current.relative_path).ok();
    }
    let volumes = crate::store::storage::volumes(pool).await.ok()?;
    let record = volumes
        .into_iter()
        .find(|record| record.id == current.storage_volume_id)?;
    let status = crate::storage::VolumeStatus::parse(&record.status)?;
    let epoch = u64::try_from(record.owner_epoch).ok()?;
    let relative_path = current.relative_path.clone();
    tokio::task::spawn_blocking(move || {
        let opened =
            crate::storage::Volume::open(&record.mount_path, record.public_id, epoch, status)
                .ok()?;
        opened.read_object(&relative_path).ok()
    })
    .await
    .ok()
    .flatten()
}

async fn ensure_current_fingerprint(
    pool: &PgPool,
    volume: &crate::storage::Volume,
    volume_id: i64,
    current: &mut CurrentImage,
) -> bool {
    let Some(bytes) = read_current_bytes(pool, volume, volume_id, current).await else {
        return false;
    };
    if current.fingerprint.is_some() {
        return true;
    }
    let media_type = current.media_type.clone();
    let fingerprint = tokio::task::spawn_blocking(move || {
        crate::artwork::visual_fingerprint_bytes(&bytes, &media_type)
    })
    .await
    .ok()
    .flatten();
    let Some(fingerprint) = fingerprint else {
        return true;
    };
    let _ = sqlx::query("UPDATE artwork SET visual_fingerprint = $2 WHERE public_id = $1")
        .bind(current.public_id)
        .bind(&fingerprint)
        .execute(pool)
        .await;
    current.fingerprint = Some(fingerprint);
    true
}

type ActiveExclusion = (i64, Option<String>, Option<String>, String);

async fn active_exclusion_rows(
    pool: &PgPool,
    kind: OwnerKind,
    owner: Uuid,
    purpose: ArtworkPurpose,
) -> Result<Vec<ActiveExclusion>, StoreError> {
    artwork_search::active_exclusions(pool, kind, owner, purpose).await
}

fn candidate_matches_exclusion(
    exclusions: &[ActiveExclusion],
    digest: &str,
    fingerprint: Option<&str>,
) -> bool {
    exclusions
        .iter()
        .any(|(_, excluded_digest, excluded_fingerprint, _)| {
            excluded_digest.as_deref() == Some(digest)
                || match (fingerprint, excluded_fingerprint.as_deref()) {
                    (Some(left), Some(right)) => artwork::visual_fingerprints_similar(left, right),
                    _ => false,
                }
        })
}

async fn other_primary_exists(
    pool: &PgPool,
    kind: OwnerKind,
    owner: Uuid,
) -> Result<bool, StoreError> {
    let row: Option<(i32,)> = sqlx::query_as(
        "SELECT 1 FROM artwork WHERE owner_kind = $1 AND owner_public_id = $2 \
           AND role = 'primary' AND retired_at IS NULL",
    )
    .bind(kind.as_str())
    .bind(owner)
    .fetch_optional(pool)
    .await?;
    Ok(row.is_some())
}

fn candidate_evidence(candidates: &[ProviderCandidate]) -> String {
    candidates
        .iter()
        .take(5)
        .map(|candidate| format!("{}:{}", candidate.provider, candidate.confidence))
        .collect::<Vec<_>>()
        .join(",")
}

type ProviderSemaphoreMap = Mutex<HashMap<(String, usize), Arc<tokio::sync::Semaphore>>>;

pub(crate) fn provider_semaphore(provider: &str, limit: usize) -> Arc<tokio::sync::Semaphore> {
    static PROVIDER_SEMAPHORES: OnceLock<ProviderSemaphoreMap> = OnceLock::new();
    let limit = limit.max(1);
    let map = PROVIDER_SEMAPHORES.get_or_init(|| Mutex::new(HashMap::new()));
    let mut guard = map
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    guard
        .entry((provider.to_owned(), limit))
        .or_insert_with(|| Arc::new(tokio::sync::Semaphore::new(limit)))
        .clone()
}

async fn record_provider_attempt_or_warn(
    pool: &PgPool,
    target_public_id: Uuid,
    provider: &str,
    outcome: &str,
    code: Option<&str>,
    retry_after_ms: Option<i64>,
) {
    if let Err(error) = artwork_search::record_provider_attempt(
        pool,
        target_public_id,
        provider,
        outcome,
        code,
        retry_after_ms,
    )
    .await
    {
        tracing::warn!(
            target_id = %target_public_id,
            provider,
            outcome,
            error = %error,
            "artwork provider attempt record failed"
        );
    }
}

/// Automatic fills yield to explicit refresh work for the same owner and
/// purpose, including a target that was claimed before the refresh arrived.
async fn refresh_waiting_outcome(
    pool: &PgPool,
    target: &artwork_search::SearchTarget,
    kind: OwnerKind,
    purpose: ArtworkPurpose,
) -> Option<ManagerOutcome> {
    if target.intent != "fill" || matches!(target.trigger.as_str(), "manual" | "replacement") {
        return None;
    }
    match artwork_search::explicit_refresh_waiting(
        pool,
        kind,
        target.owner_public_id,
        purpose,
        target.batch_public_id,
    )
    .await
    {
        Ok(true) => Some(ManagerOutcome::Skipped {
            code: "artwork.target.refresh_pending",
            retry_after_ms: None,
        }),
        Ok(false) => None,
        Err(_) => Some(ManagerOutcome::Failed {
            code: "artwork.target.refresh_read",
            retry_after_ms: Some(60_000),
        }),
    }
}

#[allow(clippy::too_many_arguments)] // explicit branch order and input breadth
#[allow(clippy::too_many_lines)] // explicit branch order and input breadth
async fn try_local_alternatives(
    pool: &PgPool,
    volume: &Volume,
    volume_id: i64,
    target: &artwork_search::SearchTarget,
    current: Option<&CurrentImage>,
    exclusions: &[ActiveExclusion],
    kind: OwnerKind,
    purpose: ArtworkPurpose,
    now: Timestamp,
    fence: Option<&crate::store::jobs::AttemptFence>,
) -> Option<ManagerOutcome> {
    if target.expected_additional_public_id.is_some()
        || !matches!(
            purpose,
            ArtworkPurpose::Front | ArtworkPurpose::ArtistPortrait
        )
    {
        return None;
    }
    if let Some(outcome) = refresh_waiting_outcome(pool, target, kind, purpose).await {
        return Some(outcome);
    }
    let Ok(resolved) = additional_images(pool, kind, target.owner_public_id, purpose).await else {
        return None;
    };
    if resolved.is_empty() {
        return None;
    }
    let current_bytes = if target.reason.as_deref() == Some("poor_quality") {
        match current {
            Some(image) => read_current_bytes(pool, volume, volume_id, image).await,
            None => None,
        }
    } else {
        None
    };
    for additional in resolved {
        let Some(bytes) = read_current_bytes(pool, volume, volume_id, &additional).await else {
            continue;
        };
        let media_type = additional.media_type.clone();
        let Ok(Ok(prepared)) = tokio::task::spawn_blocking(move || {
            artwork::prepare_catalog_upload(&bytes, &media_type)
        })
        .await
        else {
            continue;
        };
        if candidate_matches_exclusion(
            exclusions,
            &prepared.digest,
            prepared.visual_fingerprint.as_deref(),
        ) {
            continue;
        }
        if let Some(current) = current {
            let same_visual = current.digest == prepared.digest
                || match (
                    current.fingerprint.as_deref(),
                    prepared.visual_fingerprint.as_deref(),
                ) {
                    (Some(left), Some(right)) => artwork::visual_fingerprints_similar(left, right),
                    _ => false,
                };
            if target.reason.as_deref() == Some("poor_quality") {
                if !same_visual {
                    continue;
                }
                let current_pixels = u64::from(current.width) * u64::from(current.height);
                let candidate_pixels = u64::from(prepared.width) * u64::from(prepared.height);
                if prepared.width < current.width
                    || prepared.height < current.height
                    || candidate_pixels < current_pixels.saturating_mul(4)
                {
                    continue;
                }
                let Some(current_bytes) = current_bytes.as_ref() else {
                    continue;
                };
                let current_media_type = current.media_type.clone();
                let current_bytes = current_bytes.clone();
                let candidate_bytes = prepared.original.clone();
                let candidate_media_type = prepared.media_type.clone();
                let detail = tokio::task::spawn_blocking(move || {
                    (
                        artwork::detail_score_bytes(&current_bytes, &current_media_type),
                        artwork::detail_score_bytes(&candidate_bytes, &candidate_media_type),
                    )
                })
                .await
                .ok();
                let improved = matches!(
                    detail,
                    Some((Some(current_score), Some(candidate_score)))
                        if candidate_score >= current_score * 1.10
                );
                if !improved {
                    continue;
                }
            } else if same_visual || current.digest == prepared.digest {
                continue;
            }
        }
        let public_id = additional.public_id.to_string();
        let evidence = format!(
            "local-additional={public_id};reason={}",
            target.reason.as_deref().unwrap_or("none")
        );
        let provenance = PublicationProvenance {
            provider: "local",
            entity_kind: Some("local"),
            external_id: Some(&public_id),
            provider_image_id: None,
            source_reference: Some("local_additional"),
            attribution: None,
            decision_evidence: Some(&evidence),
            policy_version: "artwork-policy-v1",
            match_confidence: Some("verified"),
        };
        let expectation = if target.intent == "fill" {
            PublicationExpectation::Missing
        } else {
            PublicationExpectation::ReplacePrimary {
                public_id: melodee_domain::public_id::PublicId::from_uuid(
                    target.expected_artwork_public_id.unwrap_or_default(),
                ),
                revision: target.expected_revision.unwrap_or_default(),
            }
        };
        return Some(
            match artwork::import_classified_with_fence(
                pool,
                volume,
                volume_id,
                kind,
                target.owner_public_id,
                &prepared,
                "auto_ingest",
                ArtworkRole::Primary,
                purpose,
                expectation,
                Some(provenance),
                Some(target.batch_public_id),
                now,
                fence,
                None,
            )
            .await
            {
                Ok(PublicationOutcome::Published(record)) => {
                    if target.intent == "fill" {
                        ManagerOutcome::Filled {
                            artwork_id: record.public_id.as_uuid(),
                            revision: record.revision,
                            provider: "local".to_owned(),
                        }
                    } else {
                        ManagerOutcome::Replaced {
                            artwork_id: record.public_id.as_uuid(),
                            revision: record.revision,
                            provider: "local".to_owned(),
                        }
                    }
                }
                Ok(PublicationOutcome::AlreadySatisfied) => ManagerOutcome::Unchanged {
                    code: "artwork.current.present",
                },
                Ok(PublicationOutcome::Stale { reason }) => ManagerOutcome::Skipped {
                    code: reason,
                    retry_after_ms: None,
                },
                Err(
                    artwork::ArtworkError::NotFound
                    | artwork::ArtworkError::Store(StoreError::NotFound),
                ) => ManagerOutcome::Skipped {
                    code: "artwork.target.owner_changed",
                    retry_after_ms: None,
                },
                Err(_) => ManagerOutcome::Failed {
                    code: "artwork.publish.failed",
                    retry_after_ms: Some(300_000),
                },
            },
        );
    }
    None
}

/// Process one target from durable work.
///
/// The current primary/additional image remains visible until a qualified
/// replacement is published under the owner lock with the expected revision.
///
/// # Errors
/// Returns a safe manager outcome; storage/database infrastructure failures are
/// reported as a failed/deferred result rather than propagated as a target
/// success.
#[allow(clippy::too_many_lines)] // explicit branch order and input breadth
pub async fn process_target(
    pool: &PgPool,
    volume: &Volume,
    volume_id: i64,
    settings: &ArtworkRemoteSettings,
    target: &artwork_search::SearchTarget,
    now: Timestamp,
    fence: Option<&crate::store::jobs::AttemptFence>,
) -> ManagerOutcome {
    let mut detail = None;
    process_target_with_detail(
        pool,
        volume,
        volume_id,
        settings,
        target,
        now,
        fence,
        &mut detail,
    )
    .await
}

#[allow(clippy::too_many_arguments, clippy::too_many_lines)]
async fn process_target_with_detail(
    pool: &PgPool,
    volume: &Volume,
    volume_id: i64,
    settings: &ArtworkRemoteSettings,
    target: &artwork_search::SearchTarget,
    now: Timestamp,
    fence: Option<&crate::store::jobs::AttemptFence>,
    outcome_detail: &mut Option<String>,
) -> ManagerOutcome {
    let Some(kind) = owner_kind(&target.owner_kind) else {
        return ManagerOutcome::Failed {
            code: "artwork.target.owner",
            retry_after_ms: None,
        };
    };
    let Some(purpose) = purpose(&target.purpose) else {
        return ManagerOutcome::Failed {
            code: "artwork.target.purpose",
            retry_after_ms: None,
        };
    };
    if let Some(outcome) = refresh_waiting_outcome(pool, target, kind, purpose).await {
        return outcome;
    }
    match eligible_owner(pool, kind, target.owner_public_id).await {
        Ok(Ok(())) => {}
        Ok(Err(code)) => {
            return ManagerOutcome::Skipped {
                code,
                retry_after_ms: None,
            };
        }
        Err(_) => {
            return ManagerOutcome::Failed {
                code: "artwork.owner.read",
                retry_after_ms: None,
            };
        }
    }
    match artwork_search::batch_cancelled(pool, target.batch_public_id).await {
        Ok(true) => {
            return ManagerOutcome::Skipped {
                code: "artwork.cancelled",
                retry_after_ms: None,
            };
        }
        Ok(false) => {}
        Err(_) => {
            return ManagerOutcome::Failed {
                code: "artwork.batch.read",
                retry_after_ms: None,
            };
        }
    }
    match artwork_search::is_locked(pool, kind, target.owner_public_id, purpose).await {
        Ok(true) => {
            return ManagerOutcome::Skipped {
                code: "artwork.target.locked",
                retry_after_ms: None,
            };
        }
        Ok(false) => {}
        Err(_) => {
            return ManagerOutcome::Failed {
                code: "artwork.target.lock_read",
                retry_after_ms: None,
            };
        }
    }

    let mut current = match target.intent.as_str() {
        "fill" => {
            if purpose == ArtworkPurpose::ArtistLogo {
                // Logos are additional artwork by default and must not be blocked
                // by the Artist's portrait primary.
                None
            } else {
                if other_primary_exists(pool, kind, target.owner_public_id)
                    .await
                    .unwrap_or(false)
                {
                    // A current primary of another purpose is not silently replaced;
                    // purpose ambiguity needs operator review.
                    let same_purpose =
                        current_primary_image(pool, kind, target.owner_public_id, purpose)
                            .await
                            .ok()
                            .flatten();
                    if same_purpose.is_none() {
                        return ManagerOutcome::NeedsReview {
                            code: "artwork.current.purpose",
                        };
                    }
                }
                match current_primary_image(pool, kind, target.owner_public_id, purpose).await {
                    Ok(Some(_)) => {
                        return ManagerOutcome::Unchanged {
                            code: "artwork.current.present",
                        };
                    }
                    Ok(None) => None,
                    Err(_) => {
                        return ManagerOutcome::Failed {
                            code: "artwork.current.read",
                            retry_after_ms: None,
                        };
                    }
                }
            }
        }
        "replace" => {
            if let (Some(public_id), Some(revision)) =
                (target.expected_artwork_public_id, target.expected_revision)
            {
                match current_primary_image(pool, kind, target.owner_public_id, purpose).await {
                    Ok(Some(image))
                        if image.public_id == public_id && image.revision == revision =>
                    {
                        Some(image)
                    }
                    Ok(_) => {
                        return ManagerOutcome::Skipped {
                            code: "artwork.target.changed",
                            retry_after_ms: None,
                        };
                    }
                    Err(_) => {
                        return ManagerOutcome::Failed {
                            code: "artwork.current.read",
                            retry_after_ms: None,
                        };
                    }
                }
            } else if let (Some(public_id), Some(revision)) = (
                target.expected_additional_public_id,
                target.expected_additional_revision,
            ) {
                match current_additional_image(
                    pool,
                    kind,
                    target.owner_public_id,
                    purpose,
                    public_id,
                    revision,
                )
                .await
                {
                    Ok(Some(image)) => Some(image),
                    Ok(None) => {
                        return ManagerOutcome::Skipped {
                            code: "artwork.target.changed",
                            retry_after_ms: None,
                        };
                    }
                    Err(_) => {
                        return ManagerOutcome::Failed {
                            code: "artwork.current.read",
                            retry_after_ms: None,
                        };
                    }
                }
            } else {
                return ManagerOutcome::Failed {
                    code: "artwork.target.invalid",
                    retry_after_ms: None,
                };
            }
        }
        _ => {
            return ManagerOutcome::Failed {
                code: "artwork.target.invalid",
                retry_after_ms: None,
            };
        }
    };

    let current_readable = if let Some(image) = &mut current {
        ensure_current_fingerprint(pool, volume, volume_id, image).await
    } else {
        true
    };
    if target.intent.as_str() == "replace" && !current_readable {
        return ManagerOutcome::Failed {
            code: "artwork.storage.current_unavailable",
            retry_after_ms: Some(300_000),
        };
    }

    // An explicit "incorrect image" replacement records a durable, reversible
    // owner/purpose exclusion for this exact original and its visual identity.
    // "Different image" skips only for this request; "poor quality" may accept a
    // sharper copy of the same composition.
    if target.reason.as_deref() == Some("incorrect")
        && let Some(image) = &current
        && artwork_search::add_exclusion(
            pool,
            kind,
            target.owner_public_id,
            purpose,
            Some(&image.digest),
            image.fingerprint.as_deref(),
            "incorrect",
            Some(target.batch_public_id),
            "artwork-worker",
        )
        .await
        .is_err()
    {
        return ManagerOutcome::Failed {
            code: "artwork.exclusion.write",
            retry_after_ms: Some(60_000),
        };
    }
    let Ok(exclusions) = active_exclusion_rows(pool, kind, target.owner_public_id, purpose).await
    else {
        return ManagerOutcome::Failed {
            code: "artwork.exclusion.read",
            retry_after_ms: Some(60_000),
        };
    };
    if current.as_ref().is_some_and(|image| {
        candidate_matches_exclusion(&exclusions, &image.digest, image.fingerprint.as_deref())
    }) && target.intent == "fill"
    {
        return ManagerOutcome::NeedsReview {
            code: "artwork.current.excluded",
        };
    }

    if let Some(outcome) = try_local_alternatives(
        pool,
        volume,
        volume_id,
        target,
        current.as_ref(),
        &exclusions,
        kind,
        purpose,
        now,
        fence,
    )
    .await
    {
        return outcome;
    }

    let provider_status = settings.status();
    for (provider, mode) in settings.ordered_for(purpose) {
        if mode == crate::artwork_providers::ProviderMode::Automatic
            && !settings.automatic_ready(provider)
        {
            let reason = provider_status
                .iter()
                .find(|status| status.id == provider)
                .map_or("provider.not_ready", |status| status.reason);
            let code = format!("provider.{reason}");
            record_provider_attempt_or_warn(
                pool,
                target.public_id,
                provider,
                "not_ready",
                Some(&code),
                None,
            )
            .await;
        }
    }
    let enabled: Vec<(&str, crate::artwork_providers::ProviderMode)> = settings
        .ordered_for(purpose)
        .into_iter()
        .filter(|(provider, mode)| {
            *mode == crate::artwork_providers::ProviderMode::Automatic
                && settings.automatic_ready(provider)
        })
        .collect();
    if enabled.is_empty() {
        return ManagerOutcome::NeedsReview {
            code: if settings.ordered_for(purpose).is_empty() {
                "artwork.provider.disabled"
            } else {
                "artwork.provider.not_ready"
            },
        };
    }

    // Cached proposed evidence is local and needs no provider call, so it is
    // usable even when the MusicBrainz resolver is disabled.
    let (identity, resolution_deferred) =
        resolve_identities_with_status(pool, settings, kind, target.owner_public_id, false).await;
    let identity = identity.unwrap_or_default();
    let evidence_key = format!(
        "v1:{}:{}:{}:{}:{}",
        purpose.as_str(),
        current
            .as_ref()
            .map_or("none", |image| image.digest.as_str()),
        settings
            .ordered_for(purpose)
            .iter()
            .map(|(provider, mode)| format!("{provider}:{}", mode.as_str()))
            .collect::<Vec<_>>()
            .join(","),
        settings.configuration_fingerprint(),
        identity.evidence.as_deref().unwrap_or("identity=none")
    );
    let explicit = matches!(target.trigger.as_str(), "manual" | "replacement");
    let cached: Vec<bool> = if explicit {
        vec![false; enabled.len()]
    } else {
        let mut values = Vec::new();
        for (provider, _) in &enabled {
            let hit = artwork_search::cached_lookup(
                pool,
                kind,
                target.owner_public_id,
                purpose,
                provider,
                &evidence_key,
            )
            .await
            .unwrap_or(None);
            values.push(hit.as_deref() == Some("no_match"));
        }
        values
    };
    if !cached.is_empty() && cached.iter().all(|hit| *hit) {
        return ManagerOutcome::Skipped {
            code: "artwork.cached.no_match",
            retry_after_ms: None,
        };
    }

    let floor = remote_floor(settings, kind, purpose);
    let mut deferred: Option<(&'static str, i64)> = None;
    let mut no_match_providers: Vec<&str> = Vec::new();
    let mut saw_identity = false;
    let mut quality_review = false;
    let mut incomplete: Option<&'static str> = None;
    let mut rejection_details: Vec<String> = Vec::new();
    let now_ms = i64::try_from(now.as_millis()).unwrap_or(i64::MAX);
    for (provider_index, (provider, _)) in enabled.iter().enumerate() {
        if cached.get(provider_index).copied().unwrap_or(false) {
            record_provider_attempt_or_warn(
                pool,
                target.public_id,
                provider,
                "cached_no_match",
                Some("artwork.cached.no_match"),
                None,
            )
            .await;
            continue;
        }
        let provider = *provider;
        if artwork_search::batch_cancelled(pool, target.batch_public_id)
            .await
            .unwrap_or(false)
        {
            return ManagerOutcome::Skipped {
                code: "artwork.cancelled",
                retry_after_ms: None,
            };
        }
        if artwork_search::provider_credentials_blocked(pool, provider, now_ms)
            .await
            .unwrap_or(false)
        {
            record_provider_attempt_or_warn(
                pool,
                target.public_id,
                provider,
                "credentials_rejected",
                Some("provider.credentials_rejected"),
                None,
            )
            .await;
            incomplete = Some("provider.credentials_rejected");
            continue;
        }
        let (allowance, cost, max_spend) = settings.provider_budget(provider);
        match artwork_search::consume_provider_budget(pool, provider, allowance, cost, max_spend)
            .await
        {
            Ok(true) => {}
            Ok(false) => {
                record_provider_attempt_or_warn(
                    pool,
                    target.public_id,
                    provider,
                    "budget_exhausted",
                    Some("provider.budget_exhausted"),
                    Some(300_000),
                )
                .await;
                deferred = Some(("provider.budget_exhausted", 300_000));
                continue;
            }
            Err(_) => {
                record_provider_attempt_or_warn(
                    pool,
                    target.public_id,
                    provider,
                    "budget_read",
                    Some("provider.budget_read"),
                    Some(60_000),
                )
                .await;
                deferred = Some(("provider.budget_read", 60_000));
                continue;
            }
        }
        let _provider_permit = provider_semaphore(provider, settings.provider_concurrency)
            .acquire_owned()
            .await
            .ok();
        let outcome = search_one_with_identity(
            pool,
            settings,
            kind,
            target.owner_public_id,
            purpose,
            provider,
            &identity,
        )
        .await;
        match outcome {
            ProviderOutcome::Found(mut candidates) => {
                let preferred = match purpose {
                    ArtworkPurpose::Front => Some((
                        settings.quality.remote_release_preferred_width,
                        settings.quality.remote_release_preferred_height,
                    )),
                    ArtworkPurpose::ArtistPortrait => Some((
                        settings.quality.remote_artist_portrait_preferred_width,
                        settings.quality.remote_artist_portrait_preferred_height,
                    )),
                    _ => None,
                };
                if let Some((preferred_width, preferred_height)) = preferred {
                    candidates.sort_by_key(|candidate| {
                        match (candidate.expected_width, candidate.expected_height) {
                            (Some(width), Some(height)) => {
                                let shortfall = preferred_width.saturating_sub(width)
                                    + preferred_height.saturating_sub(height);
                                let overshoot = width.saturating_sub(preferred_width)
                                    + height.saturating_sub(preferred_height);
                                (u64::from(shortfall), u64::from(overshoot))
                            }
                            _ => (u64::MAX, u64::MAX),
                        }
                    });
                }
                record_provider_attempt_or_warn(
                    pool,
                    target.public_id,
                    provider,
                    "found",
                    None,
                    None,
                )
                .await;
                let evidence = candidate_evidence(&candidates);
                let mut provider_rejected = true;
                let mut provider_reject_code = "artwork.candidate_rejected";
                let mut provider_reject_detail: Option<String> = None;
                for candidate in candidates.into_iter().take(settings.max_candidates) {
                    if artwork_search::batch_cancelled(pool, target.batch_public_id)
                        .await
                        .unwrap_or(false)
                    {
                        return ManagerOutcome::Skipped {
                            code: "artwork.cancelled",
                            retry_after_ms: None,
                        };
                    }
                    match artwork_search::consume_provider_budget(
                        pool,
                        provider,
                        allowance,
                        cost,
                        settings.max_spend_micros,
                    )
                    .await
                    {
                        Ok(true) => {}
                        Ok(false) => {
                            provider_rejected = false;
                            deferred = Some(("provider.budget_exhausted", 300_000));
                            break;
                        }
                        Err(_) => {
                            provider_rejected = false;
                            deferred = Some(("provider.budget_read", 60_000));
                            break;
                        }
                    }
                    let prepared = match download_candidate(
                        pool,
                        settings,
                        &candidate,
                        floor.width,
                        floor.height,
                        floor.max_aspect,
                    )
                    .await
                    {
                        Ok(value) => value.2,
                        Err(error) => {
                            if let Some(retry_after) = error.retry_after_ms {
                                provider_rejected = false;
                                deferred = Some((error.code, retry_after));
                                break;
                            }
                            if matches!(
                                error.code,
                                "provider.candidate_fetch" | "provider.candidate_prepare"
                            ) {
                                provider_rejected = false;
                                incomplete = Some(error.code);
                            } else {
                                provider_reject_code = error.code;
                                if error.detail.is_some() {
                                    provider_reject_detail = error.detail;
                                }
                            }
                            continue;
                        }
                    };
                    let candidate_fingerprint = prepared.visual_fingerprint.as_deref();
                    if candidate_matches_exclusion(
                        &exclusions,
                        &prepared.digest,
                        candidate_fingerprint,
                    ) {
                        provider_reject_code = "artwork.exclusion";
                        provider_reject_detail =
                            Some("candidate matched an excluded image".to_owned());
                        continue;
                    }
                    if let Some(current) = &current {
                        let same_visual = current.digest == prepared.digest
                            || match (current.fingerprint.as_deref(), candidate_fingerprint) {
                                (Some(left), Some(right)) => {
                                    artwork::visual_fingerprints_similar(left, right)
                                }
                                _ => false,
                            };
                        let poor_quality = target.reason.as_deref() == Some("poor_quality");
                        if poor_quality {
                            // A sharper copy must be the same composition; a
                            // larger unrelated image is never a quality upgrade.
                            if !same_visual {
                                provider_reject_code = "artwork.quality.composition";
                                provider_reject_detail = Some(
                                    "candidate has a different composition than the current image"
                                        .to_owned(),
                                );
                                continue;
                            }
                            let current_pixels =
                                u64::from(current.width) * u64::from(current.height);
                            let candidate_pixels =
                                u64::from(prepared.width) * u64::from(prepared.height);
                            let strong_improvement = prepared.width >= current.width
                                && prepared.height >= current.height
                                && candidate_pixels >= current_pixels.saturating_mul(4);
                            if !strong_improvement {
                                provider_reject_code = "artwork.quality.review";
                                provider_reject_detail = Some(format!(
                                    "{}×{} is not a clear resolution upgrade over current {}×{}",
                                    prepared.width, prepared.height, current.width, current.height
                                ));
                                quality_review = true;
                                continue;
                            }
                            let Some(current_bytes) =
                                read_current_bytes(pool, volume, volume_id, current).await
                            else {
                                quality_review = true;
                                continue;
                            };
                            let current_media_type = current.media_type.clone();
                            let candidate_bytes = prepared.original.clone();
                            let candidate_media_type = prepared.media_type.clone();
                            let detail = tokio::task::spawn_blocking(move || {
                                (
                                    artwork::detail_score_bytes(
                                        &current_bytes,
                                        &current_media_type,
                                    ),
                                    artwork::detail_score_bytes(
                                        &candidate_bytes,
                                        &candidate_media_type,
                                    ),
                                )
                            })
                            .await
                            .ok();
                            let detail_improved = matches!(
                                detail,
                                Some((Some(current_score), Some(candidate_score)))
                                    if candidate_score >= current_score * 1.10
                            );
                            if !detail_improved {
                                provider_reject_code = "artwork.quality.review";
                                provider_reject_detail = Some(
                                    "candidate did not improve visual detail over the current image"
                                        .to_owned(),
                                );
                                quality_review = true;
                                continue;
                            }
                        } else if same_visual {
                            provider_reject_code = "artwork.duplicate";
                            provider_reject_detail =
                                Some("candidate matches the current artwork".to_owned());
                            continue;
                        }
                        if current.digest == prepared.digest {
                            provider_reject_code = "artwork.duplicate";
                            provider_reject_detail =
                                Some("candidate matches the current artwork".to_owned());
                            continue;
                        }
                    }
                    let logo = purpose == ArtworkPurpose::ArtistLogo;
                    let is_additional = target.expected_additional_public_id.is_some() || logo;
                    let role = if is_additional {
                        ArtworkRole::Additional
                    } else {
                        ArtworkRole::Primary
                    };
                    let expectation = if target.intent == "fill" {
                        if logo {
                            PublicationExpectation::Unconditional
                        } else {
                            PublicationExpectation::Missing
                        }
                    } else if is_additional && target.expected_additional_public_id.is_some() {
                        PublicationExpectation::ReplaceAdditional {
                            public_id: melodee_domain::public_id::PublicId::from_uuid(
                                target.expected_additional_public_id.unwrap_or_default(),
                            ),
                            revision: target.expected_additional_revision.unwrap_or_default(),
                        }
                    } else if is_additional {
                        PublicationExpectation::Unconditional
                    } else {
                        PublicationExpectation::ReplacePrimary {
                            public_id: melodee_domain::public_id::PublicId::from_uuid(
                                target.expected_artwork_public_id.unwrap_or_default(),
                            ),
                            revision: target.expected_revision.unwrap_or_default(),
                        }
                    };
                    let provenance_evidence =
                        format!("{evidence};candidate={}", candidate.evidence);
                    let provenance_evidence: String =
                        provenance_evidence.chars().take(1900).collect();
                    if let Some(outcome) =
                        refresh_waiting_outcome(pool, target, kind, purpose).await
                    {
                        return outcome;
                    }
                    let provenance = PublicationProvenance {
                        provider: &candidate.provider,
                        entity_kind: Some(candidate.entity_kind),
                        external_id: Some(&candidate.external_id),
                        provider_image_id: candidate.provider_image_id.as_deref(),
                        source_reference: Some("provider"),
                        attribution: candidate.attribution.as_deref(),
                        decision_evidence: Some(&provenance_evidence),
                        policy_version: "artwork-policy-v1",
                        match_confidence: Some(candidate.confidence),
                    };
                    match artwork::import_classified_with_fence(
                        pool,
                        volume,
                        volume_id,
                        kind,
                        target.owner_public_id,
                        &prepared,
                        "provider",
                        role,
                        purpose,
                        expectation,
                        Some(provenance),
                        Some(target.batch_public_id),
                        now,
                        fence,
                        identity.publication_evidence(),
                    )
                    .await
                    {
                        Ok(PublicationOutcome::Published(record)) => {
                            return if target.intent == "fill" {
                                ManagerOutcome::Filled {
                                    artwork_id: record.public_id.as_uuid(),
                                    revision: record.revision,
                                    provider: candidate.provider,
                                }
                            } else {
                                ManagerOutcome::Replaced {
                                    artwork_id: record.public_id.as_uuid(),
                                    revision: record.revision,
                                    provider: candidate.provider,
                                }
                            };
                        }
                        Ok(PublicationOutcome::AlreadySatisfied) => {
                            return ManagerOutcome::Unchanged {
                                code: "artwork.current.present",
                            };
                        }
                        Ok(PublicationOutcome::Stale { reason }) => {
                            return ManagerOutcome::Skipped {
                                code: reason,
                                retry_after_ms: None,
                            };
                        }
                        Err(
                            artwork::ArtworkError::NotFound
                            | artwork::ArtworkError::Store(StoreError::NotFound),
                        ) => {
                            return ManagerOutcome::Skipped {
                                code: "artwork.target.owner_changed",
                                retry_after_ms: None,
                            };
                        }
                        Err(_) => {
                            return ManagerOutcome::Failed {
                                code: "artwork.publish.failed",
                                retry_after_ms: Some(300_000),
                            };
                        }
                    }
                }
                // Candidate downloads were exhausted for this provider; record
                // the rejection reason and cache a conclusive miss so the next
                // nightly sweep does not re-admit the same owner.
                if provider_rejected {
                    if let Some(detail) = provider_reject_detail {
                        rejection_details.push(format!("{provider}: {detail}"));
                    } else {
                        rejection_details.push(format!("{provider}: {provider_reject_code}"));
                    }
                    record_provider_attempt_or_warn(
                        pool,
                        target.public_id,
                        provider,
                        "rejected",
                        Some(provider_reject_code),
                        None,
                    )
                    .await;
                    let _ = artwork_search::cache_lookup(
                        pool,
                        kind,
                        target.owner_public_id,
                        purpose,
                        provider,
                        &evidence_key,
                        "no_match",
                        "artwork.no_match",
                        7,
                    )
                    .await;
                }
            }
            ProviderOutcome::NoMatch => {
                record_provider_attempt_or_warn(
                    pool,
                    target.public_id,
                    provider,
                    "no_match",
                    Some("artwork.no_match"),
                    None,
                )
                .await;
                no_match_providers.push(provider);
            }
            ProviderOutcome::NoIdentity(code) => {
                record_provider_attempt_or_warn(
                    pool,
                    target.public_id,
                    provider,
                    "no_identity",
                    Some(code),
                    None,
                )
                .await;
                saw_identity = true;
                let _ = artwork_search::cache_lookup(
                    pool,
                    kind,
                    target.owner_public_id,
                    purpose,
                    provider,
                    &evidence_key,
                    "needs_review",
                    code,
                    1,
                )
                .await;
            }
            ProviderOutcome::NotReady(code) | ProviderOutcome::Failed(code) => {
                record_provider_attempt_or_warn(
                    pool,
                    target.public_id,
                    provider,
                    "failed",
                    Some(code),
                    None,
                )
                .await;
                if code == "provider.credentials_rejected" {
                    let _ = artwork_search::record_provider_credential_failure(
                        pool,
                        provider,
                        now_ms.saturating_add(60 * 60 * 1_000),
                    )
                    .await;
                }
                incomplete = Some(code);
                let _ = artwork_search::cache_lookup(
                    pool,
                    kind,
                    target.owner_public_id,
                    purpose,
                    provider,
                    &evidence_key,
                    "needs_review",
                    code,
                    1,
                )
                .await;
            }
            ProviderOutcome::Deferred {
                code,
                retry_after_ms,
            } => {
                record_provider_attempt_or_warn(
                    pool,
                    target.public_id,
                    provider,
                    "deferred",
                    Some(code),
                    Some(retry_after_ms),
                )
                .await;
                deferred = Some((code, retry_after_ms));
                let _ = artwork_search::cache_lookup(
                    pool,
                    kind,
                    target.owner_public_id,
                    purpose,
                    provider,
                    &evidence_key,
                    "deferred",
                    code,
                    1,
                )
                .await;
            }
        }
    }
    if let Some((code, retry)) = deferred {
        return ManagerOutcome::Failed {
            code,
            retry_after_ms: Some(retry),
        };
    }
    if quality_review {
        if !rejection_details.is_empty() {
            *outcome_detail = Some(
                rejection_details
                    .join("; ")
                    .chars()
                    .take(500)
                    .collect::<String>(),
            );
        }
        return ManagerOutcome::NeedsReview {
            code: "artwork.quality.review",
        };
    }
    if let Some(retry_after_ms) = resolution_deferred {
        return ManagerOutcome::Failed {
            code: "provider.musicbrainz.deferred",
            retry_after_ms: Some(retry_after_ms),
        };
    }
    if saw_identity {
        return ManagerOutcome::NeedsReview {
            code: "artwork.identity.required",
        };
    }
    for provider in no_match_providers {
        let _ = artwork_search::cache_lookup(
            pool,
            kind,
            target.owner_public_id,
            purpose,
            provider,
            &evidence_key,
            "no_match",
            "artwork.no_match",
            7,
        )
        .await;
    }
    if let Some(code) = incomplete {
        if code == "provider.credentials_rejected" {
            return ManagerOutcome::NeedsReview { code };
        }
        return ManagerOutcome::Failed {
            code,
            retry_after_ms: Some(300_000),
        };
    }
    if !rejection_details.is_empty() {
        *outcome_detail = Some(
            rejection_details
                .join("; ")
                .chars()
                .take(500)
                .collect::<String>(),
        );
    }
    ManagerOutcome::Unchanged {
        code: "artwork.no_suitable_image",
    }
}

fn transient_retry_ms(delay_ms: i64, target: Uuid) -> i64 {
    if delay_ms <= 0 {
        return delay_ms;
    }
    let mut hasher = Sha256::new();
    hasher.update(target.as_bytes());
    hasher.update(delay_ms.to_le_bytes());
    let digest = hasher.finalize();
    let jitter_percent = i64::from(digest[0] % 21);
    delay_ms.saturating_add(delay_ms.saturating_mul(jitter_percent) / 100)
}

/// Process one durable target and commit its outcome/counters.
///
/// # Errors
/// Returns [`StoreError`] for database failure while reading or recording the
/// durable state. Publication infrastructure failures are recorded as a target
/// failure, not propagated as a successful result.
pub async fn run_target(
    pool: &PgPool,
    volume: &Volume,
    volume_id: i64,
    settings: &ArtworkRemoteSettings,
    target: &artwork_search::SearchTarget,
    now: Timestamp,
    fence: Option<&crate::store::jobs::AttemptFence>,
) -> Result<ManagerOutcome, StoreError> {
    let mut outcome_detail = None;
    let outcome = process_target_with_detail(
        pool,
        volume,
        volume_id,
        settings,
        target,
        now,
        fence,
        &mut outcome_detail,
    )
    .await;
    let (result, code, retry) = outcome.parts();
    let retry = if matches!(outcome, ManagerOutcome::Failed { .. }) {
        retry.map(|delay| transient_retry_ms(delay, target.public_id))
    } else {
        retry
    };
    let (artwork, provider) = match &outcome {
        ManagerOutcome::Filled {
            artwork_id,
            revision,
            provider,
        }
        | ManagerOutcome::Replaced {
            artwork_id,
            revision,
            provider,
        } => (Some((*artwork_id, *revision)), Some(provider.as_str())),
        _ => (None, None),
    };
    let next_attempt_at_ms = retry.map(|delay| {
        i64::try_from(now.as_millis())
            .unwrap_or(i64::MAX)
            .saturating_add(delay)
    });
    artwork_search::complete_target(
        pool,
        target.public_id,
        result,
        code,
        outcome_detail.as_deref(),
        provider,
        artwork,
        next_attempt_at_ms,
    )
    .await?;
    Ok(outcome)
}

/// Sanitized provider status list.
#[must_use]
pub fn provider_status(settings: &ArtworkRemoteSettings) -> Vec<ProviderStatus> {
    settings.status()
}

/// Load the first active writable volume for a provider/local publication.
///
/// # Errors
/// Returns `None` when no active mount is available.
pub async fn writable_volume(
    pool: &PgPool,
) -> Result<Option<(crate::storage::Volume, i64)>, StoreError> {
    let records = crate::store::storage::volumes(pool).await?;
    for record in records {
        if record.status != crate::storage::VolumeStatus::Active.as_str() {
            continue;
        }
        let public_id = record.public_id;
        let epoch = u64::try_from(record.owner_epoch).unwrap_or(0);
        let mount = record.mount_path.clone();
        let volume = tokio::task::spawn_blocking(move || {
            crate::storage::Volume::open(
                std::path::Path::new(&mount),
                public_id,
                epoch,
                crate::storage::VolumeStatus::Active,
            )
        })
        .await;
        if let Ok(Ok(volume)) = volume
            && volume.verify_identity().is_ok()
        {
            return Ok(Some((volume, record.id)));
        }
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[tokio::test]
    async fn provider_concurrency_limits_concurrent_permit_holders() {
        let semaphore = provider_semaphore("concurrency-test-provider", 1);
        let first = semaphore
            .clone()
            .acquire_owned()
            .await
            .expect("first permit");
        let second =
            tokio::time::timeout(Duration::from_millis(50), semaphore.clone().acquire_owned())
                .await;
        assert!(
            second.is_err(),
            "a second provider request must wait for the first permit"
        );
        drop(first);
        let third = tokio::time::timeout(Duration::from_secs(1), semaphore.acquire_owned()).await;
        assert!(
            third.is_ok(),
            "releasing a permit must unblock the next request"
        );
    }
}

#[cfg(test)]
mod transient_retry_tests {
    use super::transient_retry_ms;
    use sqlx::types::Uuid;

    #[test]
    fn transient_retry_jitter_is_bounded_and_deterministic() {
        let target = Uuid::from_u128(7);
        let base = 60_000_i64;
        let first = transient_retry_ms(base, target);
        assert_eq!(first, transient_retry_ms(base, target));
        assert!((base..=base + base / 5).contains(&first));
        assert_eq!(transient_retry_ms(0, target), 0);
    }
}
