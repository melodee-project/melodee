//! Operator actions for stuck inbound paths (ADR-0094).
//!
//! All actions validate the inbound boundary, keep media in place on ignore, and
//! route actual ingestion through ordinary `JobKind::Ingest` jobs.

use std::path::Path;

use melodee_domain::jobs::{JobId, JobKind};
use melodee_domain::public_id::{PublicId, kind};
use melodee_domain::reporting::Timestamp;

use crate::ingest::inbound::scan::{
    auto_ingest_cover_roots, auto_ingest_current_year, auto_ingest_signature,
};
use crate::job_handlers::{resolve_inbound_entry, resolve_inbound_root, safe_inbound_relative};
use crate::store::auto_ingest;
use crate::store::jobs;
use crate::store::reporting::RecordOutcome;
use crate::store::storage;
use crate::store::{StoreError, operations};

/// Preferred child-job priority matching the watcher.
const INBOUND_ACTION_PRIORITY: i16 = 0;

/// Failure from an inbound operator action.
#[derive(Debug)]
pub enum InboundActionError {
    /// Invalid input or unsafe path.
    InvalidInput(&'static str),
    /// Volume, watcher or path not found.
    NotFound(&'static str),
    /// Persistence failure.
    Store(StoreError),
}

impl std::fmt::Display for InboundActionError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{}", self.reason_code())
    }
}

impl From<StoreError> for InboundActionError {
    fn from(error: StoreError) -> Self {
        Self::Store(error)
    }
}

impl InboundActionError {
    /// Stable API reason code.
    #[must_use]
    pub fn reason_code(&self) -> &'static str {
        match self {
            Self::InvalidInput(reason) | Self::NotFound(reason) => reason,
            Self::Store(error) => error.reason_code(),
        }
    }
}

/// Result of one operator action on an inbound path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InboundActionOutcome {
    /// Normalized inbound-relative path.
    pub path: String,
    /// Action performed: `retry`, `ignore`, `unignore`.
    pub action: String,
    /// Enqueued ingest job public id for `retry`, when created.
    pub job_id: Option<PublicId<kind::Job>>,
    /// Current content signature of the directory.
    pub signature: String,
    /// Whether the path is now ignored.
    pub ignored: bool,
}

/// Focused operator-action component for inbound drop paths.
#[derive(Debug, Clone, Copy, Default)]
pub struct InboundActionService;

impl InboundActionService {
    /// Retry a stuck inbound directory by enqueueing ordinary ingest and
    /// refreshing its watcher state (clears any ignore flag).
    ///
    /// # Errors
    /// Returns [`InboundActionError`] for invalid paths, missing volume/watcher
    /// or persistence failure.
    pub async fn retry(
        pool: &sqlx::PgPool,
        volume: PublicId<kind::StorageVolume>,
        relative_path: &str,
        actor: &str,
    ) -> Result<InboundActionOutcome, InboundActionError> {
        let resolved = ResolveContext::load(pool, volume, relative_path).await?;
        let resolved_dir = resolve_inbound_entry(&resolved.inbound, &resolved.relative, true)
            .map_err(InboundActionError::InvalidInput)?;
        if !resolved_dir.starts_with(&resolved.drop_absolute) {
            return Err(InboundActionError::InvalidInput("source.path"));
        }
        let signature = auto_ingest_signature(&resolved_dir)
            .map_err(|_| InboundActionError::InvalidInput("source.signature"))?;
        let now = Timestamp::from_millis(
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |duration| {
                    u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)
                }),
        );
        let payload = serde_json::json!({
            "action": "ingest",
            "volume": volume.to_string(),
            "sourcePath": resolved.relative,
            "generation": 1,
            "currentYear": auto_ingest_current_year(now),
            "mainArtistKind": "group",
            "creditKind": "group",
            "coverRoots": auto_ingest_cover_roots(&resolved.relative, &resolved.drop_directory),
            "automatic": true,
            "dropDirectory": resolved.drop_directory,
            "sourceSignature": signature,
        });
        let child = JobId::generate();
        let outcome = jobs::enqueue_with_argument(
            pool,
            child,
            JobKind::Ingest,
            INBOUND_ACTION_PRIORITY,
            &[],
            now,
            &payload.to_string(),
        )
        .await?;
        let internal = match outcome {
            RecordOutcome::Recorded(id) | RecordOutcome::AlreadyRecorded(id) => id,
        };
        auto_ingest::record_album_state(
            pool,
            resolved.schedule_id,
            &resolved.relative,
            &signature,
            internal,
        )
        .await?;
        operations::record_audit(
            pool,
            actor,
            "ingest.inbound.retry",
            &resolved.relative,
            &format!("job={child} signature={signature}"),
        )
        .await?;
        Ok(InboundActionOutcome {
            path: resolved.relative,
            action: "retry".to_owned(),
            job_id: Some(child.public_id()),
            signature,
            ignored: false,
        })
    }

    /// Ignore/quarantine a stuck inbound directory without deleting media.
    ///
    /// # Errors
    /// Returns [`InboundActionError`] for invalid paths, missing volume/watcher
    /// or persistence failure.
    pub async fn ignore(
        pool: &sqlx::PgPool,
        volume: PublicId<kind::StorageVolume>,
        relative_path: &str,
        actor: &str,
        reason: &str,
    ) -> Result<InboundActionOutcome, InboundActionError> {
        let resolved = ResolveContext::load(pool, volume, relative_path).await?;
        let resolved_dir = resolve_inbound_entry(&resolved.inbound, &resolved.relative, true)
            .map_err(InboundActionError::InvalidInput)?;
        if !resolved_dir.starts_with(&resolved.drop_absolute) {
            return Err(InboundActionError::InvalidInput("source.path"));
        }
        let signature = auto_ingest_signature(&resolved_dir)
            .map_err(|_| InboundActionError::InvalidInput("source.signature"))?;
        let reason = reason.trim();
        let reason = if reason.is_empty() {
            "ignored by operator"
        } else {
            reason
        };
        auto_ingest::mark_ignored(
            pool,
            resolved.schedule_id,
            &resolved.relative,
            &signature,
            actor,
            reason,
        )
        .await?;
        operations::record_audit(
            pool,
            actor,
            "ingest.inbound.ignore",
            &resolved.relative,
            &format!("reason={reason} signature={signature}"),
        )
        .await?;
        Ok(InboundActionOutcome {
            path: resolved.relative,
            action: "ignore".to_owned(),
            job_id: None,
            signature,
            ignored: true,
        })
    }

    /// Remove a directory's watcher scan state and ignore flag so the next
    /// scan re-discovers it without enqueueing immediately.
    ///
    /// # Errors
    /// Returns [`InboundActionError`] for invalid paths, missing volume/watcher
    /// or persistence failure.
    pub async fn unignore(
        pool: &sqlx::PgPool,
        volume: PublicId<kind::StorageVolume>,
        relative_path: &str,
        actor: &str,
    ) -> Result<InboundActionOutcome, InboundActionError> {
        let resolved = ResolveContext::load(pool, volume, relative_path).await?;
        let resolved_dir = resolve_inbound_entry(&resolved.inbound, &resolved.relative, true)
            .map_err(InboundActionError::InvalidInput)?;
        if !resolved_dir.starts_with(&resolved.drop_absolute) {
            return Err(InboundActionError::InvalidInput("source.path"));
        }
        let signature = auto_ingest_signature(&resolved_dir)
            .map_err(|_| InboundActionError::InvalidInput("source.signature"))?;
        auto_ingest::forget_album_state(pool, resolved.schedule_id, &resolved.relative).await?;
        operations::record_audit(
            pool,
            actor,
            "ingest.inbound.unignore",
            &resolved.relative,
            &format!("signature={signature}"),
        )
        .await?;
        Ok(InboundActionOutcome {
            path: resolved.relative,
            action: "unignore".to_owned(),
            job_id: None,
            signature,
            ignored: false,
        })
    }

    /// Apply operator-supplied metadata override JSON to a source directory and
    /// retry it. The override is written as the visible `melodee-metadata.json`
    /// sidecar, which the source manager applies authoritatively for the fields
    /// it supplies (ADR-0094).
    ///
    /// # Errors
    /// Returns [`InboundActionError`] for invalid metadata/path or persistence
    /// failure.
    pub async fn apply_metadata(
        pool: &sqlx::PgPool,
        volume: PublicId<kind::StorageVolume>,
        relative_path: &str,
        actor: &str,
        metadata: &serde_json::Value,
    ) -> Result<InboundActionOutcome, InboundActionError> {
        let resolved = ResolveContext::load(pool, volume, relative_path).await?;
        let resolved_dir = resolve_inbound_entry(&resolved.inbound, &resolved.relative, true)
            .map_err(InboundActionError::InvalidInput)?;
        if !resolved_dir.starts_with(&resolved.drop_absolute) {
            return Err(InboundActionError::InvalidInput("source.path"));
        }
        if !metadata.is_object() {
            return Err(InboundActionError::InvalidInput("metadata.object"));
        }
        let serialized = serde_json::to_vec_pretty(metadata)
            .map_err(|_| InboundActionError::InvalidInput("metadata.invalid"))?;
        if serialized.len() > usize::try_from(crate::ingest::source::MAX_SIDECAR_BYTES).unwrap_or(0)
        {
            return Err(InboundActionError::InvalidInput("metadata.too_large"));
        }
        let serialized_len = serialized.len();
        let target = resolved_dir.join("melodee-metadata.json");
        let temp = resolved_dir.join(".melodee-metadata.json.tmp");
        let target_for_write = target.clone();
        tokio::task::spawn_blocking(move || -> Result<(), &'static str> {
            if let Ok(metadata) = std::fs::symlink_metadata(&target_for_write)
                && (metadata.file_type().is_symlink() || !metadata.is_file())
            {
                return Err("metadata.path");
            }
            if let Ok(metadata) = std::fs::symlink_metadata(&temp)
                && (metadata.file_type().is_symlink() || !metadata.is_file())
            {
                return Err("metadata.path");
            }
            std::fs::write(&temp, &serialized).map_err(|_| "metadata.write")?;
            std::fs::rename(&temp, &target_for_write).map_err(|_| "metadata.write")?;
            Ok(())
        })
        .await
        .map_err(|_| InboundActionError::InvalidInput("metadata.write"))?
        .map_err(InboundActionError::InvalidInput)?;
        operations::record_audit(
            pool,
            actor,
            "ingest.inbound.metadata",
            &resolved.relative,
            &format!("bytes={serialized_len}"),
        )
        .await?;
        let mut outcome = Self::retry(pool, volume, relative_path, actor).await?;
        "metadata".clone_into(&mut outcome.action);
        Ok(outcome)
    }

    /// Re-arm a source after an operator resolves/rejects one of its review
    /// cases (ADR-0094 C08): reset watcher/reconciliation state and, when the
    /// source resolves inside an active inbound drop, enqueue an ordinary retry.
    ///
    /// # Errors
    /// Returns [`InboundActionError`] only for persistence failures; missing or
    /// unresolvable paths are re-armed in the database and reported as `Ok(None)`.
    pub async fn rearm_review_source(
        pool: &sqlx::PgPool,
        source_path: &str,
        actor: &str,
    ) -> Result<Option<PublicId<kind::Job>>, InboundActionError> {
        let variants = source_path_variants(pool, source_path).await?;
        if !variants.is_empty() {
            auto_ingest::rearm_source_paths(pool, &variants).await?;
        }
        let volumes = storage::volumes(pool).await?;
        for volume in volumes
            .iter()
            .filter(|volume| volume.status == crate::storage::VolumeStatus::Active.as_str())
        {
            let Ok(inbound) = resolve_inbound_root(Path::new(&volume.mount_path)) else {
                continue;
            };
            let Ok(Some((_, drop_directory))) =
                auto_ingest::watcher_schedule_for_volume(pool, volume.public_id).await
            else {
                continue;
            };
            for variant in &variants {
                let mut candidates = vec![variant.clone()];
                if let Some(parent) = Path::new(variant).parent().and_then(|path| path.to_str())
                    && !parent.is_empty()
                    && parent != variant
                {
                    candidates.push(parent.to_owned());
                }
                for candidate in candidates {
                    let Ok(relative) = safe_inbound_relative(&candidate) else {
                        continue;
                    };
                    let relative_text = relative.to_string_lossy().into_owned();
                    if !relative_text.starts_with(&drop_directory)
                        || relative_text == drop_directory
                    {
                        continue;
                    }
                    if resolve_inbound_entry(&inbound, &relative_text, true).is_err() {
                        continue;
                    }
                    match Self::retry(pool, volume.public_id, &relative_text, actor).await {
                        Ok(outcome) => return Ok(outcome.job_id),
                        Err(InboundActionError::InvalidInput(_)) => {}
                        Err(error) => return Err(error),
                    }
                }
            }
        }
        Ok(None)
    }
}

struct ResolveContext {
    inbound: std::path::PathBuf,
    drop_absolute: std::path::PathBuf,
    drop_directory: String,
    relative: String,
    schedule_id: i64,
}

impl ResolveContext {
    async fn load(
        pool: &sqlx::PgPool,
        volume: PublicId<kind::StorageVolume>,
        relative_path: &str,
    ) -> Result<Self, InboundActionError> {
        let volumes = storage::volumes(pool).await?;
        let record = volumes
            .iter()
            .find(|candidate| candidate.public_id == volume)
            .ok_or(InboundActionError::NotFound("volume.not_found"))?;
        if record.status != crate::storage::VolumeStatus::Active.as_str() {
            return Err(InboundActionError::InvalidInput("volume.not_active"));
        }
        let Some((schedule_id, drop_directory)) =
            auto_ingest::watcher_schedule_for_volume(pool, volume).await?
        else {
            return Err(InboundActionError::NotFound("watcher.not_found"));
        };
        let inbound = resolve_inbound_root(Path::new(&record.mount_path))
            .map_err(InboundActionError::InvalidInput)?;
        let relative = normalize_relative(relative_path)?;
        if !relative.starts_with(&drop_directory) || relative == drop_directory {
            return Err(InboundActionError::InvalidInput("source.path"));
        }
        let drop_absolute = resolve_inbound_entry(&inbound, &drop_directory, true)
            .map_err(InboundActionError::InvalidInput)?;
        Ok(Self {
            inbound,
            drop_absolute,
            drop_directory,
            relative,
            schedule_id,
        })
    }
}

fn normalize_relative(value: &str) -> Result<String, InboundActionError> {
    let trimmed = value.trim().trim_end_matches('/');
    if trimmed.is_empty() {
        return Err(InboundActionError::InvalidInput("source.path"));
    }
    let relative = safe_inbound_relative(trimmed).map_err(InboundActionError::InvalidInput)?;
    Ok(relative.to_string_lossy().into_owned())
}

async fn source_path_variants(
    pool: &sqlx::PgPool,
    source_path: &str,
) -> Result<Vec<String>, StoreError> {
    let trimmed = source_path.trim().trim_end_matches('/');
    if trimmed.is_empty() {
        return Ok(Vec::new());
    }
    let mut variants = Vec::new();
    let mut push = |value: &str| {
        let value = value.trim_start_matches("./").trim_end_matches('/');
        if !value.is_empty() && !variants.iter().any(|existing| existing == value) {
            variants.push(value.to_owned());
        }
    };
    push(trimmed);
    if let Some(rest) = trimmed.strip_prefix("/media/inbound/") {
        push(rest);
    }
    let volumes = storage::volumes(pool).await?;
    for volume in volumes
        .iter()
        .filter(|volume| volume.status == crate::storage::VolumeStatus::Active.as_str())
    {
        if let Ok(inbound) = resolve_inbound_root(Path::new(&volume.mount_path)) {
            let root = inbound.to_string_lossy();
            if let Some(rest) = trimmed.strip_prefix(&format!("{}/", root.trim_end_matches('/'))) {
                push(rest);
            }
        }
    }
    // Only inbound-relative (or normalized-relative) forms are useful.
    variants.retain(|value| safe_inbound_relative(value).is_ok());
    Ok(variants)
}
