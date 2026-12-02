//! Built-in job handlers (S2-04/S2-05).
//!
//! Handlers are library implementations the binary can register in its worker
//! loop. They use the durable per-type batch/timeout policy supplied by the runner
//! and report transient failures so retries remain bounded by job attempts.

use melodee_domain::quality::QualityPolicy;
use melodee_domain::reporting::Timestamp;

use std::fmt::Write as _;

use crate::jobs_runtime::{HandlerOutcome, JobContext, JobHandler};
use crate::store::quality;

/// Reassess bounded stale Track quality assessments.
#[derive(Debug, Clone, Copy, Default)]
pub struct ReassessHandler;

impl ReassessHandler {
    /// Build the handler.
    #[must_use]
    pub fn new() -> Self {
        Self
    }
}

impl JobHandler for ReassessHandler {
    async fn handle(&self, context: &JobContext) -> HandlerOutcome {
        let limit = i64::from(context.batch_size).max(1);
        let now = Timestamp::from_millis(
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |duration| {
                    u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)
                }),
        );
        match quality::reassess_stale(context.pool(), &QualityPolicy::reference(), limit, now).await
        {
            Ok(report) => {
                let _ = context
                    .progress("quality_reassess", Some(100), Some(report.reassessed))
                    .await;
                HandlerOutcome::Succeeded
            }
            Err(error) => HandlerOutcome::TransientFailure(error.reason_code().to_owned()),
        }
    }
}

/// Remove expired authentication metadata (sessions, links, budget windows).
#[derive(Debug, Clone, Copy, Default)]
pub struct CleanupHandler;

impl CleanupHandler {
    /// Build the handler.
    #[must_use]
    pub fn new() -> Self {
        Self
    }
}

impl JobHandler for CleanupHandler {
    async fn handle(&self, context: &JobContext) -> HandlerOutcome {
        let now = Timestamp::from_millis(
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |duration| {
                    u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)
                }),
        );
        let auth = match crate::auth::management::cleanup(context.pool(), now).await {
            Ok(report) => report,
            Err(error) => return HandlerOutcome::TransientFailure(error.reason_code().to_owned()),
        };
        let providers = match crate::metadata::purge_expired_cache(context.pool(), now).await {
            Ok(count) => count,
            Err(error) => return HandlerOutcome::TransientFailure(error.reason_code().to_owned()),
        };
        let rollups = match crate::store::reports::cleanup_rollups(context.pool(), 730).await {
            Ok(count) => count,
            Err(error) => return HandlerOutcome::TransientFailure(error.reason_code().to_owned()),
        };
        let snapshots = match crate::store::reports::cleanup_snapshots(context.pool(), 730).await {
            Ok(count) => count,
            Err(error) => return HandlerOutcome::TransientFailure(error.reason_code().to_owned()),
        };
        let nonces = match crate::auth::google::cleanup(context.pool(), now).await {
            Ok(count) => count,
            Err(error) => return HandlerOutcome::TransientFailure(error.reason_code().to_owned()),
        };
        let device_codes = match crate::auth::device::cleanup(context.pool(), now, 30).await {
            Ok(count) => count,
            Err(error) => return HandlerOutcome::TransientFailure(error.reason_code().to_owned()),
        };
        let share_access = match crate::store::shares::cleanup(context.pool()).await {
            Ok(count) => count,
            Err(error) => return HandlerOutcome::TransientFailure(error.reason_code().to_owned()),
        };
        let share_rows = match crate::store::shares::cleanup_share_rows(context.pool(), 90).await {
            Ok(count) => count,
            Err(error) => return HandlerOutcome::TransientFailure(error.reason_code().to_owned()),
        };
        let import_plans = match crate::store::portability::cleanup_plans(context.pool(), 365).await
        {
            Ok(count) => count,
            Err(error) => return HandlerOutcome::TransientFailure(error.reason_code().to_owned()),
        };
        let removed = auth
            .sessions
            .saturating_add(auth.links)
            .saturating_add(auth.budgets)
            .saturating_add(providers)
            .saturating_add(rollups)
            .saturating_add(snapshots)
            .saturating_add(nonces)
            .saturating_add(device_codes)
            .saturating_add(share_access)
            .saturating_add(share_rows)
            .saturating_add(import_plans);
        let _ = context
            .progress("retention_cleanup", Some(100), Some(removed))
            .await;
        HandlerOutcome::Succeeded
    }
}

/// Recompute ingestion report rollups for the last `batchSize` days.
#[derive(Debug, Clone, Copy, Default)]
pub struct ReportHandler;

impl ReportHandler {
    /// Build the handler.
    #[must_use]
    pub fn new() -> Self {
        Self
    }
}

impl JobHandler for ReportHandler {
    async fn handle(&self, context: &JobContext) -> HandlerOutcome {
        let days = i64::from(context.batch_size).clamp(1, 90);
        let now_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |duration| {
                u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)
            });
        let to = Timestamp::from_millis(now_ms);
        let from = Timestamp::from_millis(
            now_ms
                .saturating_sub(u64::try_from(days.saturating_mul(86_400_000)).unwrap_or(u64::MAX)),
        );
        match crate::store::reports::recompute_ingestion(context.pool(), from, to, "UTC").await {
            Ok(written) => {
                let _ = context
                    .progress("report_rollup", Some(100), Some(written))
                    .await;
                HandlerOutcome::Succeeded
            }
            Err(error) => HandlerOutcome::TransientFailure(error.reason_code().to_owned()),
        }
    }
}

/// Execute explicitly queued asset lifecycle work (`JobKind::Publish`):
/// verified move or quarantine/release.
#[derive(Debug, Clone, Copy, Default)]
pub struct MoveHandler;

impl MoveHandler {
    /// Build the handler.
    #[must_use]
    pub fn new() -> Self {
        Self
    }
}

impl JobHandler for MoveHandler {
    #[allow(clippy::too_many_lines)] // validation/open/move sequence is explicit
    async fn handle(&self, context: &JobContext) -> HandlerOutcome {
        let payload = match crate::store::jobs::argument(context.pool(), context.internal_id).await
        {
            Ok(Some(value)) => value,
            Ok(None) => {
                return HandlerOutcome::PermanentFailure("job.argument.missing".to_owned());
            }
            Err(error) => return HandlerOutcome::TransientFailure(error.reason_code().to_owned()),
        };
        let payload: serde_json::Value = match serde_json::from_str(&payload) {
            Ok(value) => value,
            Err(_) => return HandlerOutcome::PermanentFailure("job.argument.invalid".to_owned()),
        };
        let Some(asset_text) = payload["asset"].as_str() else {
            return HandlerOutcome::PermanentFailure("job.argument.invalid".to_owned());
        };
        let Ok(asset_public) = melodee_domain::public_id::PublicId::<
            melodee_domain::public_id::kind::MediaAsset,
        >::parse(asset_text) else {
            return HandlerOutcome::PermanentFailure("job.argument.invalid".to_owned());
        };
        let Some(asset) = (match crate::store::storage::asset_key(context.pool(), asset_public)
            .await
        {
            Ok(value) => value,
            Err(error) => return HandlerOutcome::TransientFailure(error.reason_code().to_owned()),
        }) else {
            return HandlerOutcome::PermanentFailure("job.asset.missing".to_owned());
        };
        let now = Timestamp::from_millis(
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |duration| {
                    u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)
                }),
        );
        let action = payload["action"].as_str();
        if matches!(action, Some("quarantine" | "release-quarantine")) {
            let quarantine = action == Some("quarantine");
            if let Err(error) = crate::store::storage::set_asset_quarantine(
                context.pool(),
                asset.raw(),
                quarantine,
                now,
            )
            .await
            {
                return HandlerOutcome::PermanentFailure(error.reason_code().to_owned());
            }
            let _ = crate::store::operations::record_audit(
                context.pool(),
                "worker",
                if quarantine {
                    "storage.asset.quarantine_job"
                } else {
                    "storage.asset.quarantine.release_job"
                },
                asset_text,
                "scheduled/admin job",
            )
            .await;
            let _ = context
                .progress("asset_quarantine", Some(100), Some(1))
                .await;
            return HandlerOutcome::Succeeded;
        }
        if action != Some("move") {
            return HandlerOutcome::PermanentFailure("job.argument.unsupported".to_owned());
        }
        let (Some(target_text), Some(target_epoch)) = (
            payload["target"].as_str(),
            payload["targetOwnerEpoch"].as_i64(),
        ) else {
            return HandlerOutcome::PermanentFailure("job.argument.invalid".to_owned());
        };
        let Ok(target_public) = melodee_domain::public_id::PublicId::<
            melodee_domain::public_id::kind::StorageVolume,
        >::parse(target_text) else {
            return HandlerOutcome::PermanentFailure("job.argument.invalid".to_owned());
        };
        let volumes = match crate::store::storage::volumes(context.pool()).await {
            Ok(value) => value,
            Err(error) => return HandlerOutcome::TransientFailure(error.reason_code().to_owned()),
        };
        let Some(target_record) = volumes
            .iter()
            .find(|volume| volume.public_id == target_public)
        else {
            return HandlerOutcome::PermanentFailure("job.volume.missing".to_owned());
        };
        if target_record.owner_epoch != target_epoch {
            return HandlerOutcome::PermanentFailure("job.volume.epoch_changed".to_owned());
        }
        let Some(source_facts) = (match crate::store::storage::asset_storage(context.pool(), asset)
            .await
        {
            Ok(value) => value,
            Err(error) => return HandlerOutcome::TransientFailure(error.reason_code().to_owned()),
        }) else {
            return HandlerOutcome::PermanentFailure("job.asset.location.missing".to_owned());
        };
        let Some(source_record) = volumes
            .iter()
            .find(|volume| volume.id == source_facts.volume_id)
        else {
            return HandlerOutcome::PermanentFailure("job.volume.missing".to_owned());
        };
        let source_mount = source_record.mount_path.clone();
        let source_public = source_record.public_id;
        let source_epoch = u64::try_from(source_record.owner_epoch).unwrap_or(0);
        let Some(source_status) = crate::storage::VolumeStatus::parse(&source_record.status) else {
            return HandlerOutcome::PermanentFailure("job.volume.status".to_owned());
        };
        let target_mount = target_record.mount_path.clone();
        let target_public_id = target_record.public_id;
        let target_epoch_value = u64::try_from(target_record.owner_epoch).unwrap_or(0);
        let Some(target_status) = crate::storage::VolumeStatus::parse(&target_record.status) else {
            return HandlerOutcome::PermanentFailure("job.volume.status".to_owned());
        };
        let Ok(Ok(source)) = context
            .run_blocking(move || {
                crate::storage::Volume::open(
                    &source_mount,
                    source_public,
                    source_epoch,
                    source_status,
                )
            })
            .await
        else {
            return HandlerOutcome::TransientFailure("job.volume.source_unavailable".to_owned());
        };
        let Ok(Ok(target)) = context
            .run_blocking(move || {
                crate::storage::Volume::open(
                    &target_mount,
                    target_public_id,
                    target_epoch_value,
                    target_status,
                )
            })
            .await
        else {
            return HandlerOutcome::TransientFailure("job.volume.target_unavailable".to_owned());
        };
        match crate::storage_lifecycle::move_asset(
            context.pool(),
            &source,
            target_record.id,
            &target,
            asset,
            target.owner_epoch(),
            target_record.min_free_bytes,
            now,
        )
        .await
        {
            Ok(outcome) => {
                let _ = context
                    .progress("storage_move", Some(100), Some(outcome.target.byte_size))
                    .await;
                let _ = crate::store::operations::record_audit(
                    context.pool(),
                    "worker",
                    "storage.asset.move_job",
                    asset_text,
                    &format!(
                        "generation={} bytes={}",
                        outcome.generation, outcome.target.byte_size
                    ),
                )
                .await;
                HandlerOutcome::Succeeded
            }
            Err(error) => HandlerOutcome::TransientFailure(format!("storage.move.{error}")),
        }
    }
}

/// Verify an asset's stored bytes against its content digest (`Probe`).
#[derive(Debug, Clone, Copy, Default)]
pub struct ProbeHandler;

impl ProbeHandler {
    /// Build the handler.
    #[must_use]
    pub fn new() -> Self {
        Self
    }
}

impl JobHandler for ProbeHandler {
    #[allow(clippy::too_many_lines, clippy::manual_let_else)] // explicit hash sequence
    async fn handle(&self, context: &JobContext) -> HandlerOutcome {
        let payload = match crate::store::jobs::argument(context.pool(), context.internal_id).await
        {
            Ok(Some(value)) => value,
            Ok(None) => return HandlerOutcome::PermanentFailure("job.argument.missing".to_owned()),
            Err(error) => return HandlerOutcome::TransientFailure(error.reason_code().to_owned()),
        };
        let payload: serde_json::Value = match serde_json::from_str(&payload) {
            Ok(value) => value,
            Err(_) => return HandlerOutcome::PermanentFailure("job.argument.invalid".to_owned()),
        };
        if payload["action"].as_str() != Some("verify") {
            return HandlerOutcome::PermanentFailure("job.argument.unsupported".to_owned());
        }
        let Some(asset_text) = payload["asset"].as_str() else {
            return HandlerOutcome::PermanentFailure("job.argument.invalid".to_owned());
        };
        let Ok(asset_public) = melodee_domain::public_id::PublicId::<
            melodee_domain::public_id::kind::MediaAsset,
        >::parse(asset_text) else {
            return HandlerOutcome::PermanentFailure("job.argument.invalid".to_owned());
        };
        let Some(asset) = (match crate::store::storage::asset_key(context.pool(), asset_public)
            .await
        {
            Ok(value) => value,
            Err(error) => return HandlerOutcome::TransientFailure(error.reason_code().to_owned()),
        }) else {
            return HandlerOutcome::PermanentFailure("job.asset.missing".to_owned());
        };
        let facts = match crate::store::storage::asset_storage(context.pool(), asset).await {
            Ok(Some(value)) => value,
            Ok(None) => {
                return HandlerOutcome::PermanentFailure("job.asset.location.missing".to_owned());
            }
            Err(error) => return HandlerOutcome::TransientFailure(error.reason_code().to_owned()),
        };
        let volumes = match crate::store::storage::volumes(context.pool()).await {
            Ok(value) => value,
            Err(error) => return HandlerOutcome::TransientFailure(error.reason_code().to_owned()),
        };
        let Some(record) = volumes.iter().find(|volume| volume.id == facts.volume_id) else {
            return HandlerOutcome::TransientFailure("job.volume.missing".to_owned());
        };
        let Ok(status) = crate::storage::VolumeStatus::parse(&record.status)
            .ok_or_else(|| "job.volume.status".to_owned())
        else {
            return HandlerOutcome::PermanentFailure("job.volume.status".to_owned());
        };
        let mount_path = record.mount_path.clone();
        let volume_public_id = record.public_id;
        let volume_epoch = u64::try_from(record.owner_epoch).unwrap_or(0);
        let Ok(Ok(volume)) = context
            .run_blocking(move || {
                crate::storage::Volume::open(&mount_path, volume_public_id, volume_epoch, status)
            })
            .await
        else {
            return HandlerOutcome::TransientFailure("job.volume.unavailable".to_owned());
        };
        let Ok(path) = volume.object_path(&facts.relative_path) else {
            return HandlerOutcome::PermanentFailure("job.asset.path".to_owned());
        };
        let (actual, size) = match tokio::task::spawn_blocking(move || {
            use sha2::Digest;
            use std::io::Read;
            let mut file = std::fs::File::open(path)?;
            let mut hasher = sha2::Sha256::new();
            let mut buffer = vec![0_u8; 64 * 1024];
            let mut size = 0_u64;
            loop {
                let read = file.read(&mut buffer)?;
                if read == 0 {
                    break;
                }
                hasher.update(&buffer[..read]);
                size = size.saturating_add(u64::try_from(read).unwrap_or(0));
            }
            let digest = hasher.finalize();
            let mut text = String::with_capacity(64);
            for byte in digest {
                let _ = write!(text, "{byte:02x}");
            }
            Ok::<(String, u64), std::io::Error>((text, size))
        })
        .await
        {
            Ok(Ok(value)) => value,
            Ok(Err(_)) | Err(_) => {
                return HandlerOutcome::TransientFailure("job.asset.read".to_owned());
            }
        };
        if actual != facts.content_digest || size != u64::try_from(facts.byte_size).unwrap_or(0) {
            let _ = crate::store::storage::set_asset_quarantine(
                context.pool(),
                asset.raw(),
                true,
                Timestamp::from_millis(
                    std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map_or(0, |duration| {
                            u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)
                        }),
                ),
            )
            .await;
            let _ = crate::store::operations::record_audit(
                context.pool(),
                "worker",
                "storage.integrity.failed",
                asset_text,
                "digest/size mismatch; quarantined",
            )
            .await;
            return HandlerOutcome::PermanentFailure("storage.integrity.mismatch".to_owned());
        }
        let _ = crate::store::operations::record_audit(
            context.pool(),
            "worker",
            "storage.integrity.ok",
            asset_text,
            "digest/size verified",
        )
        .await;
        HandlerOutcome::Succeeded
    }
}

/// Reconcile a bounded set of legacy Track rows without writing the Catalog
/// (`JobKind::Reconcile`).
#[derive(Debug, Clone, Copy, Default)]
pub struct ReconcileHandler;

impl ReconcileHandler {
    /// Build the handler.
    #[must_use]
    pub fn new() -> Self {
        Self
    }
}

impl JobHandler for ReconcileHandler {
    async fn handle(&self, context: &JobContext) -> HandlerOutcome {
        let payload = match crate::store::jobs::argument(context.pool(), context.internal_id).await
        {
            Ok(Some(value)) => value,
            Ok(None) => return HandlerOutcome::PermanentFailure("job.argument.missing".to_owned()),
            Err(error) => return HandlerOutcome::TransientFailure(error.reason_code().to_owned()),
        };
        let payload: serde_json::Value = match serde_json::from_str(&payload) {
            Ok(value) => value,
            Err(_) => return HandlerOutcome::PermanentFailure("job.argument.invalid".to_owned()),
        };
        if payload["action"].as_str() != Some("reconcile") {
            return HandlerOutcome::PermanentFailure("job.argument.unsupported".to_owned());
        }
        let rows: Vec<crate::legacy_import::PreviewTrack> =
            match serde_json::from_value(payload["rows"].clone()) {
                Ok(rows) => rows,
                Err(_) => {
                    return HandlerOutcome::PermanentFailure("job.argument.invalid".to_owned());
                }
            };
        if rows.len() > 10_000 {
            return HandlerOutcome::PermanentFailure("job.argument.too_large".to_owned());
        }
        let report = match crate::store::legacy::reconcile(context.pool(), &rows).await {
            Ok(report) => report,
            Err(error) => return HandlerOutcome::TransientFailure(error.reason_code().to_owned()),
        };
        let _ = crate::store::operations::record_audit(
            context.pool(),
            "worker",
            "legacy.reconcile_job",
            "legacy_import",
            &format!(
                "rows={} matched={} ambiguous={} unmatched={} writes={}",
                report.rows, report.matched, report.ambiguous, report.unmatched, report.writes
            ),
        )
        .await;
        let _ = context
            .progress("legacy_reconcile", Some(100), Some(report.rows))
            .await;
        HandlerOutcome::Succeeded
    }
}

/// Discover, ingest and publish one Release directory staged under a volume's
/// `inbound/` tree (`JobKind::Ingest`).
#[derive(Debug, Clone, Copy, Default)]
pub struct IngestHandler;

impl IngestHandler {
    /// Build the handler.
    #[must_use]
    pub fn new() -> Self {
        Self
    }
}

impl JobHandler for IngestHandler {
    #[allow(clippy::too_many_lines)] // explicit argument, path, discovery and pipeline sequence
    async fn handle(&self, context: &JobContext) -> HandlerOutcome {
        let payload = match crate::store::jobs::argument(context.pool(), context.internal_id).await
        {
            Ok(Some(value)) => value,
            Ok(None) => return HandlerOutcome::PermanentFailure("job.argument.missing".to_owned()),
            Err(error) => return HandlerOutcome::TransientFailure(error.reason_code().to_owned()),
        };
        let payload: serde_json::Value = match serde_json::from_str(&payload) {
            Ok(value) => value,
            Err(_) => return HandlerOutcome::PermanentFailure("job.argument.invalid".to_owned()),
        };
        if payload["action"].as_str() != Some("ingest") {
            return HandlerOutcome::PermanentFailure("job.argument.unsupported".to_owned());
        }
        if context.is_cancelled() {
            return HandlerOutcome::Cancelled;
        }
        let (Some(volume_text), Some(source_path)) =
            (payload["volume"].as_str(), payload["sourcePath"].as_str())
        else {
            return HandlerOutcome::PermanentFailure("job.argument.invalid".to_owned());
        };
        let Ok(volume_public) = melodee_domain::public_id::PublicId::<
            melodee_domain::public_id::kind::StorageVolume,
        >::parse(volume_text) else {
            return HandlerOutcome::PermanentFailure("job.argument.invalid".to_owned());
        };
        let Ok(main_artist_kind) = melodee_domain::artist::ArtistKind::parse(
            payload["mainArtistKind"].as_str().unwrap_or("group"),
        ) else {
            return HandlerOutcome::PermanentFailure("job.argument.invalid".to_owned());
        };
        let Ok(credit_kind) = melodee_domain::artist::ArtistKind::parse(
            payload["creditKind"].as_str().unwrap_or("group"),
        ) else {
            return HandlerOutcome::PermanentFailure("job.argument.invalid".to_owned());
        };
        let Some(generation) = payload["generation"]
            .as_u64()
            .and_then(|value| u32::try_from(value).ok())
            .map(melodee_domain::reporting::SourceGeneration)
        else {
            return HandlerOutcome::PermanentFailure("job.argument.invalid".to_owned());
        };
        let Some(current_year) = payload["currentYear"]
            .as_u64()
            .and_then(|value| u16::try_from(value).ok())
        else {
            return HandlerOutcome::PermanentFailure("job.argument.invalid".to_owned());
        };
        let volumes = match crate::store::storage::volumes(context.pool()).await {
            Ok(value) => value,
            Err(error) => return HandlerOutcome::TransientFailure(error.reason_code().to_owned()),
        };
        let Some(record) = volumes
            .iter()
            .find(|volume| volume.public_id == volume_public)
        else {
            return HandlerOutcome::PermanentFailure("job.volume.missing".to_owned());
        };
        let Ok(status) = crate::storage::VolumeStatus::parse(&record.status)
            .ok_or_else(|| "job.volume.status".to_owned())
        else {
            return HandlerOutcome::PermanentFailure("job.volume.status".to_owned());
        };
        let mount_path = record.mount_path.clone();
        let volume_public_id = record.public_id;
        let volume_epoch = u64::try_from(record.owner_epoch).unwrap_or(0);
        let Ok(Ok(volume)) = context
            .run_blocking(move || {
                crate::storage::Volume::open(&mount_path, volume_public_id, volume_epoch, status)
            })
            .await
        else {
            return HandlerOutcome::TransientFailure("job.volume.unavailable".to_owned());
        };
        // Only the inbound staging tree is accepted; absolute paths, traversal
        // and symlinks cannot escape the volume. Path resolution and directory
        // scanning are blocking calls, so they run off the heartbeat task.
        let volume_root = volume.root().to_path_buf();
        let requested_source = source_path.to_owned();
        let resolved = context
            .run_blocking(
                move || -> Result<(std::path::PathBuf, std::path::PathBuf), &'static str> {
                    let root = std::fs::canonicalize(&volume_root)
                        .map_err(|_| "job.volume.unavailable")?;
                    let inbound = root.join("inbound");
                    let source_root = std::fs::canonicalize(inbound.join(&requested_source))
                        .map_err(|_| "job.source.missing")?;
                    if !source_root.starts_with(&inbound) || !source_root.is_dir() {
                        return Err("job.source.unsafe");
                    }
                    Ok((inbound, source_root))
                },
            )
            .await;
        let source_root = match resolved {
            Ok(Ok((_, source_root))) => source_root,
            Ok(Err(reason)) => {
                return if reason == "job.volume.unavailable" {
                    HandlerOutcome::TransientFailure(reason.to_owned())
                } else {
                    HandlerOutcome::PermanentFailure(reason.to_owned())
                };
            }
            Err(_) => return HandlerOutcome::TransientFailure("job.volume.unavailable".to_owned()),
        };
        let describe_root = source_root.clone();
        let source = match context
            .run_blocking(move || crate::ingest::source::describe(&describe_root))
            .await
        {
            Ok(Ok(source)) => source,
            Ok(Err(error)) => {
                let _ = crate::store::operations::record_audit(
                    context.pool(),
                    "worker",
                    "ingest.source_rejected",
                    source_path,
                    error.reason_code(),
                )
                .await;
                return HandlerOutcome::PermanentFailure(error.reason_code().to_owned());
            }
            Err(_) => return HandlerOutcome::TransientFailure("job.source.read".to_owned()),
        };
        let input = match source.to_release_input(
            melodee_domain::reporting::OperationId::generate(),
            generation,
            "inbound-job",
            current_year,
            main_artist_kind,
            credit_kind,
        ) {
            Ok(input) => input,
            Err(error) => {
                let _ = crate::store::operations::record_audit(
                    context.pool(),
                    "worker",
                    "ingest.source_incomplete",
                    source_path,
                    error.reason_code(),
                )
                .await;
                return HandlerOutcome::PermanentFailure(error.reason_code().to_owned());
            }
        };
        let Ok(Ok(workspace)) = context
            .run_blocking(|| crate::media::WorkDir::create("ingest-job"))
            .await
        else {
            return HandlerOutcome::TransientFailure("job.workspace".to_owned());
        };
        let now = Timestamp::from_millis(
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |duration| {
                    u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)
                }),
        );
        if context.is_cancelled() {
            return HandlerOutcome::Cancelled;
        }
        let report = match crate::ingest::pipeline::ingest_release_with_cancel(
            context.pool(),
            &volume,
            record.id,
            volume.owner_epoch(),
            &input,
            &workspace,
            now,
            context.cancel_token(),
        )
        .await
        {
            Ok(report) => report,
            Err(crate::ingest::pipeline::IngestError::Cancelled) => {
                return HandlerOutcome::Cancelled;
            }
            Err(error) => {
                let _ = crate::store::operations::record_audit(
                    context.pool(),
                    "worker",
                    "ingest.failed",
                    source_path,
                    error.reason_code(),
                )
                .await;
                return HandlerOutcome::TransientFailure(error.reason_code().to_owned());
            }
        };
        let _ = crate::store::operations::record_audit(
            context.pool(),
            "worker",
            "ingest.completed",
            source_path,
            &format!(
                "tracks={} reviews={} elapsed_ms={}",
                report.tracks.len(),
                report.reviews.len(),
                report.elapsed_ms
            ),
        )
        .await;
        let _ = context
            .progress(
                "ingest",
                Some(100),
                i64::try_from(report.tracks.len())
                    .ok()
                    .map(|value| u64::try_from(value).unwrap_or(0)),
            )
            .await;
        HandlerOutcome::Succeeded
    }
}

/// Apply a user-state import plan in bounded, resumable batches.
#[derive(Debug, Clone, Copy, Default)]
pub struct ImportStateHandler;

impl ImportStateHandler {
    /// Build the handler.
    #[must_use]
    pub fn new() -> Self {
        Self
    }
}

impl JobHandler for ImportStateHandler {
    async fn handle(&self, context: &JobContext) -> HandlerOutcome {
        let payload = match crate::store::jobs::argument(context.pool(), context.internal_id).await
        {
            Ok(Some(payload)) => payload,
            Ok(None) => {
                return HandlerOutcome::PermanentFailure(
                    "import job has no plan argument".to_owned(),
                );
            }
            Err(error) => {
                return HandlerOutcome::TransientFailure(error.reason_code().to_owned());
            }
        };
        let value: serde_json::Value = match serde_json::from_str(&payload) {
            Ok(value) => value,
            Err(_) => {
                return HandlerOutcome::PermanentFailure(
                    "import job argument is not JSON".to_owned(),
                );
            }
        };
        let Some(plan_id) = value["planId"].as_str() else {
            return HandlerOutcome::PermanentFailure(
                "import job argument is missing planId".to_owned(),
            );
        };
        let Ok(plan_public) = melodee_domain::public_id::PublicId::<
            melodee_domain::public_id::kind::Operation,
        >::parse(plan_id) else {
            return HandlerOutcome::PermanentFailure("import planId is not a UUID".to_owned());
        };
        let batch = u32::try_from(context.batch_size)
            .unwrap_or(200)
            .clamp(1, 1_000);
        let mut applied_total = 0_u64;
        for _ in 0..10_000 {
            if context.is_cancelled() {
                return HandlerOutcome::Cancelled;
            }
            let now = Timestamp::from_millis(
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_or(0, |duration| {
                        u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)
                    }),
            );
            let summary = match crate::store::portability::plan_by_public(
                context.pool(),
                plan_public,
            )
            .await
            {
                Ok(Some(summary)) => summary,
                Ok(None) => {
                    return HandlerOutcome::PermanentFailure("import plan is unknown".to_owned());
                }
                Err(error) => {
                    return HandlerOutcome::TransientFailure(error.reason_code().to_owned());
                }
            };
            if summary.status == "applied" {
                let _ = context
                    .progress("import_state", Some(100), Some(applied_total))
                    .await;
                return HandlerOutcome::Succeeded;
            }
            match crate::store::portability::apply(
                context.pool(),
                plan_public,
                summary.plan_revision,
                batch,
                now,
            )
            .await
            {
                Ok(outcome) => {
                    applied_total = applied_total
                        .saturating_add(u64::try_from(outcome.applied_now.max(0)).unwrap_or(0));
                    let done = if outcome.status == "applied" { 100 } else { 50 };
                    let _ = context
                        .progress("import_state", Some(done), Some(applied_total))
                        .await;
                    if outcome.status == "applied" {
                        return HandlerOutcome::Succeeded;
                    }
                }
                Err(crate::store::StoreError::RevisionConflict { .. }) => {}
                Err(crate::store::StoreError::NotFound) => {
                    return HandlerOutcome::PermanentFailure("import plan is unknown".to_owned());
                }
                Err(error) => {
                    return HandlerOutcome::TransientFailure(error.reason_code().to_owned());
                }
            }
        }
        HandlerOutcome::TransientFailure("import plan did not converge".to_owned())
    }
}

/// Normalize a staged inbound audio file to the accepted MP3 profile
/// (`JobKind::Normalize`). This prepares inbound content; it does not create
/// Catalog rows.
#[derive(Debug, Clone, Copy, Default)]
pub struct NormalizeHandler;

impl NormalizeHandler {
    /// Build the handler.
    #[must_use]
    pub fn new() -> Self {
        Self
    }
}

impl JobHandler for NormalizeHandler {
    #[allow(clippy::too_many_lines)] // explicit path/plan/normalize/verify sequence
    async fn handle(&self, context: &JobContext) -> HandlerOutcome {
        let payload = match crate::store::jobs::argument(context.pool(), context.internal_id).await
        {
            Ok(Some(value)) => value,
            Ok(None) => return HandlerOutcome::PermanentFailure("job.argument.missing".to_owned()),
            Err(error) => return HandlerOutcome::TransientFailure(error.reason_code().to_owned()),
        };
        let payload: serde_json::Value = match serde_json::from_str(&payload) {
            Ok(value) => value,
            Err(_) => return HandlerOutcome::PermanentFailure("job.argument.invalid".to_owned()),
        };
        if payload["action"].as_str() != Some("normalize") {
            return HandlerOutcome::PermanentFailure("job.argument.unsupported".to_owned());
        }
        if context.is_cancelled() {
            return HandlerOutcome::Cancelled;
        }
        let (Some(volume_text), Some(source_path), Some(output_path)) = (
            payload["volume"].as_str(),
            payload["sourcePath"].as_str(),
            payload["outputPath"].as_str(),
        ) else {
            return HandlerOutcome::PermanentFailure("job.argument.invalid".to_owned());
        };
        let mp3_extension = std::path::Path::new(output_path)
            .extension()
            .is_some_and(|extension| extension.eq_ignore_ascii_case("mp3"));
        if output_path == source_path || !mp3_extension {
            return HandlerOutcome::PermanentFailure("job.argument.invalid".to_owned());
        }
        let Ok(volume_public) = melodee_domain::public_id::PublicId::<
            melodee_domain::public_id::kind::StorageVolume,
        >::parse(volume_text) else {
            return HandlerOutcome::PermanentFailure("job.argument.invalid".to_owned());
        };
        let volumes = match crate::store::storage::volumes(context.pool()).await {
            Ok(value) => value,
            Err(error) => return HandlerOutcome::TransientFailure(error.reason_code().to_owned()),
        };
        let Some(record) = volumes
            .iter()
            .find(|volume| volume.public_id == volume_public)
        else {
            return HandlerOutcome::PermanentFailure("job.volume.missing".to_owned());
        };
        let Ok(status) = crate::storage::VolumeStatus::parse(&record.status)
            .ok_or_else(|| "job.volume.status".to_owned())
        else {
            return HandlerOutcome::PermanentFailure("job.volume.status".to_owned());
        };
        let mount_path = record.mount_path.clone();
        let volume_public_id = record.public_id;
        let volume_epoch = u64::try_from(record.owner_epoch).unwrap_or(0);
        let Ok(Ok(volume)) = context
            .run_blocking(move || {
                crate::storage::Volume::open(&mount_path, volume_public_id, volume_epoch, status)
            })
            .await
        else {
            return HandlerOutcome::TransientFailure("job.volume.unavailable".to_owned());
        };
        let volume_root = volume.root().to_path_buf();
        let requested_source = source_path.to_owned();
        let requested_output = output_path.to_owned();
        let resolved = context
            .run_blocking(
                move || -> Result<(std::path::PathBuf, std::path::PathBuf), &'static str> {
                    let root = std::fs::canonicalize(&volume_root)
                        .map_err(|_| "job.volume.unavailable")?;
                    let inbound = root.join("inbound");
                    let source = std::fs::canonicalize(inbound.join(&requested_source))
                        .map_err(|_| "job.source.missing")?;
                    if !source.starts_with(&inbound) || !source.is_file() {
                        return Err("job.source.unsafe");
                    }
                    let output = inbound.join(&requested_output);
                    let Some(output_parent) = output.parent() else {
                        return Err("job.source.unsafe");
                    };
                    let Ok(canonical_parent) = std::fs::canonicalize(output_parent) else {
                        return Err("job.source.unsafe");
                    };
                    if !canonical_parent.starts_with(&inbound) || output.exists() {
                        return Err("job.source.unsafe");
                    }
                    Ok((source, output))
                },
            )
            .await;
        let (source, output) = match resolved {
            Ok(Ok(paths)) => paths,
            Ok(Err(reason)) => {
                return if reason == "job.volume.unavailable" {
                    HandlerOutcome::TransientFailure(reason.to_owned())
                } else {
                    HandlerOutcome::PermanentFailure(reason.to_owned())
                };
            }
            Err(_) => return HandlerOutcome::TransientFailure("job.volume.unavailable".to_owned()),
        };
        if context.is_cancelled() {
            return HandlerOutcome::Cancelled;
        }
        let facts = match crate::media::inspect_task(source.clone(), context.cancel_token()).await {
            Ok(facts) => facts,
            Err(_) if context.is_cancelled() => return HandlerOutcome::Cancelled,
            Err(error) => return HandlerOutcome::PermanentFailure(error.reason_code().to_owned()),
        };
        let preparation = crate::media::plan(&facts);
        let Ok(Ok(workspace)) = context
            .run_blocking(|| crate::media::WorkDir::create("normalize-job"))
            .await
        else {
            return HandlerOutcome::TransientFailure("job.workspace".to_owned());
        };
        let temporary = workspace.join("normalized.mp3");
        let result: Result<crate::media::MediaFacts, crate::media::MediaError> = match preparation {
            crate::media::Preparation::Reject => {
                return HandlerOutcome::PermanentFailure("media.unsupported".to_owned());
            }
            crate::media::Preparation::Preserve => tokio::fs::copy(&source, &temporary)
                .await
                .map(|_| facts)
                .map_err(crate::media::MediaError::Io),
            crate::media::Preparation::Normalize => {
                crate::media::normalize_task(
                    source.clone(),
                    temporary.clone(),
                    context.cancel_token(),
                )
                .await
            }
        };
        let facts = match result {
            Ok(facts) => facts,
            Err(_) if context.is_cancelled() => return HandlerOutcome::Cancelled,
            Err(error) => return HandlerOutcome::PermanentFailure(error.reason_code().to_owned()),
        };
        if !facts.matches_target_profile() {
            return HandlerOutcome::PermanentFailure("media.profile_mismatch".to_owned());
        }
        if tokio::fs::rename(&temporary, &output).await.is_err() {
            return HandlerOutcome::PermanentFailure("job.output".to_owned());
        }
        let _ = crate::store::operations::record_audit(
            context.pool(),
            "worker",
            "media.normalize_job",
            source_path,
            &format!(
                "output={output_path} preparation={:?} bitrate={:?} sample_rate={:?}",
                preparation, facts.bitrate_kbps, facts.sample_rate_hz
            ),
        )
        .await;
        let _ = context
            .progress("normalize", Some(100), Some(facts.byte_size))
            .await;
        HandlerOutcome::Succeeded
    }
}
