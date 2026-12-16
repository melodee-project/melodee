//! Built-in job handlers (S2-04/S2-05).
//!
//! Handlers are library implementations the binary can register in its worker
//! loop. They use the durable per-type batch/timeout policy supplied by the runner
//! and report transient failures so retries remain bounded by job attempts.

use melodee_domain::jobs::JobKind;
use melodee_domain::public_id::{PublicId, kind};
use melodee_domain::quality::QualityPolicy;
use melodee_domain::reporting::{EffectId, OperationId, Timestamp};

use sha2::Digest as _;
use std::fmt::Write as _;

use crate::jobs_runtime::{EffectFence, HandlerOutcome, JobContext, JobHandler};
use crate::store::quality;
use crate::store::reporting::{self, NewOperation};
use crate::store::review::{self, NewReview};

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
        match quality::reassess_stale(
            context.pool(),
            &QualityPolicy::reference(),
            limit,
            now,
            Some(crate::store::jobs::AttemptFence::new(
                context.internal_id,
                context.owner_epoch,
            )),
        )
        .await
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
    #[allow(clippy::too_many_lines)]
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
        let now_ms = i64::try_from(now.as_millis()).unwrap_or(i64::MAX);
        let mut evaluations = 0u64;
        let mut definition_plans = 0u64;
        for _ in 0..10 {
            match crate::store::playlist_evaluations::cleanup(
                context.pool(),
                now_ms,
                crate::store::playlist_evaluations::CLEANUP_BATCH,
            )
            .await
            {
                Ok(count) => evaluations = evaluations.saturating_add(count),
                Err(error) => {
                    return HandlerOutcome::TransientFailure(match error {
                        crate::store::playlist_evaluations::EvaluationError::Database(error) => {
                            error.to_string()
                        }
                        _ => "playlist evaluation cleanup failed".to_owned(),
                    });
                }
            }
            match crate::store::playlist_imports::cleanup_plans(context.pool(), now_ms, 20).await {
                Ok(count) => definition_plans = definition_plans.saturating_add(count),
                Err(error) => return HandlerOutcome::TransientFailure(error.to_string()),
            }
            if evaluations == 0 && definition_plans == 0 {
                break;
            }
        }
        let import_plans = match crate::store::portability::cleanup_plans(context.pool(), 365).await
        {
            Ok(count) => count,
            Err(error) => return HandlerOutcome::TransientFailure(error.reason_code().to_owned()),
        };
        // DATA-13: passkey ceremony state had expiry indexes but no prune path.
        let ceremonies = match crate::store::operations::prune_expired_auth_ceremonies(
            context.pool(),
            now,
        )
        .await
        {
            Ok(report) => report.total(),
            Err(error) => {
                return HandlerOutcome::TransientFailure(error.reason_code().to_owned());
            }
        };
        // DATA-14: bounded retention for transient operational bookkeeping. Durable
        // listener history and ingestion attempt/effect reporting facts are not
        // touched by this policy.
        let retention =
            match crate::store::operations::prune_operational_history(context.pool(), now).await {
                Ok(report) => report.total(),
                Err(error) => {
                    return HandlerOutcome::TransientFailure(error.reason_code().to_owned());
                }
            };
        // ADR-0083: an open review whose source path no longer exists can never be
        // resolved by an operator, so it is closed with an audit trail instead of
        // accumulating in the queue forever.
        let reaped = match reap_unresolvable_reviews(context.pool()).await {
            Ok(count) => count,
            Err(reason) => return HandlerOutcome::TransientFailure(reason),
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
            .saturating_add(import_plans)
            .saturating_add(evaluations)
            .saturating_add(definition_plans)
            .saturating_add(ceremonies)
            .saturating_add(retention);
        let _ = context
            .progress("retention_cleanup", Some(100), Some(removed))
            .await;
        let _ = context
            .progress("review_reaping", Some(100), Some(reaped))
            .await;
        HandlerOutcome::Succeeded
    }
}

/// Close open reviews whose source path is gone (ADR-0083).
///
/// Candidate paths are selected by age in SQL; existence is decided here because
/// the worker owns the mounts. A permission or transient error leaves the review
/// open: only an unambiguous "not found" closes it.
///
/// Directory-level reviews store inbound-relative paths (the drop-addressing
/// form used by job payloads) and track-level reviews store absolute container
/// paths. Relative paths resolve against every active volume's inbound root; a
/// review closes only when every resolution agrees on `NotFound`, so a review
/// whose source still exists is never closed (ADR-0083-C05).
async fn reap_unresolvable_reviews(pool: &sqlx::PgPool) -> Result<u64, String> {
    let candidates = crate::store::review::reaper_candidates(
        pool,
        crate::store::review::REAP_MIN_AGE_DAYS,
        crate::store::review::REAP_BATCH,
    )
    .await
    .map_err(|error| error.reason_code().to_owned())?;
    let inbound_roots = active_inbound_roots(pool).await;
    let missing = find_missing_sources(&candidates, &inbound_roots).await;
    if missing.is_empty() {
        return Ok(0);
    }
    let refs: Vec<&str> = missing.iter().map(String::as_str).collect();
    let reaped = crate::store::review::reap_unresolvable(
        pool,
        &refs,
        "source no longer exists; closed automatically",
    )
    .await
    .map_err(|error| error.reason_code().to_owned())?;
    if reaped > 0 {
        crate::store::operations::record_audit(
            pool,
            "system",
            "review.reaped_unresolvable",
            "ingestion_review",
            &format!("closed={reaped} examined={}", missing.len()),
        )
        .await
        .map_err(|error| error.reason_code().to_owned())?;
    }
    Ok(reaped)
}

/// Resolve the inbound root of every active storage volume.
///
/// A volume whose mount cannot be resolved contributes no root. Inbound-relative
/// review paths then fail closed (the review stays open) rather than being
/// judged against an incomplete set of inbound trees.
async fn active_inbound_roots(pool: &sqlx::PgPool) -> Vec<std::path::PathBuf> {
    let volumes = match crate::store::storage::volumes(pool).await {
        Ok(volumes) => volumes,
        Err(error) => {
            tracing::warn!(
                error = %error,
                "stale-review reaper could not load storage volumes; inbound-relative review paths will not be reaped"
            );
            return Vec::new();
        }
    };
    let mut roots = Vec::new();
    for volume in volumes
        .iter()
        .filter(|volume| volume.status == crate::storage::VolumeStatus::Active.as_str())
    {
        match resolve_inbound_root(std::path::Path::new(&volume.mount_path)) {
            Ok(root) => roots.push(root),
            Err(code) => {
                tracing::warn!(
                    volume = %volume.public_id,
                    code,
                    "stale-review reaper could not resolve a volume inbound root"
                );
            }
        }
    }
    roots
}

/// Decide which candidate review source paths are genuinely gone (ADR-0083).
///
/// Absolute paths (track-level reviews) are stat-ed verbatim. Inbound-relative
/// paths (directory-level reviews) resolve against every volume inbound root:
/// the path is missing only when every root reports `NotFound`. Any other
/// filesystem error, an unsafe path shape or no resolvable root at all keeps
/// the review open (ADR-0083-C02/C05).
async fn find_missing_sources(
    candidates: &[String],
    inbound_roots: &[std::path::PathBuf],
) -> Vec<String> {
    let mut missing = Vec::new();
    for path in candidates {
        let absolute = std::path::Path::new(path);
        if absolute.is_absolute() {
            // Track-level review: stat the absolute path verbatim.
            match tokio::fs::metadata(absolute).await {
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                    missing.push(path.clone());
                }
                _ => {}
            }
            continue;
        }
        // Directory-level review: an inbound-relative path. An unsafe shape
        // fails closed.
        let Ok(relative) = safe_inbound_relative(path) else {
            continue;
        };
        if inbound_roots.is_empty() {
            // No inbound tree to decide against: fail closed.
            continue;
        }
        let mut gone = true;
        for root in inbound_roots {
            match tokio::fs::metadata(root.join(relative)).await {
                Ok(_) => {
                    gone = false;
                    break;
                }
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                Err(_) => {
                    // Permission, transient or path-shape error: fail closed.
                    gone = false;
                    break;
                }
            }
        }
        if gone {
            missing.push(path.clone());
        }
    }
    missing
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
        match crate::store::reports::recompute_ingestion(
            context.pool(),
            from,
            to,
            "UTC",
            Some(crate::store::jobs::AttemptFence::new(
                context.internal_id,
                context.owner_epoch,
            )),
        )
        .await
        {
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
            let audit_action = if quarantine {
                "storage.asset.quarantine_job"
            } else {
                "storage.asset.quarantine.release_job"
            };
            match crate::store::storage::set_asset_quarantine_fenced(
                context.pool(),
                asset.raw(),
                quarantine,
                now,
                Some(crate::store::jobs::AttemptFence::new(
                    context.internal_id,
                    context.owner_epoch,
                )),
                Some(crate::store::storage::QuarantineAudit {
                    action: audit_action,
                    target: asset_text,
                    detail: "scheduled/admin job",
                }),
            )
            .await
            {
                Ok(()) => {}
                Err(crate::store::StoreError::StaleAttempt) => {
                    return HandlerOutcome::Cancelled;
                }
                Err(error) => {
                    return HandlerOutcome::PermanentFailure(error.reason_code().to_owned());
                }
            }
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
            Some(crate::store::jobs::AttemptFence::new(
                context.internal_id,
                context.owner_epoch,
            )),
        )
        .await
        {
            Ok(outcome) => {
                let _ = context
                    .progress("storage_move", Some(100), Some(outcome.target.byte_size))
                    .await;
                let _ = context
                    .audit(
                        "storage.asset.move_job",
                        asset_text,
                        &format!(
                            "generation={} bytes={}",
                            outcome.generation, outcome.target.byte_size
                        ),
                    )
                    .await;
                // A previous move may have committed its new reference but been
                // interrupted before removing the old object. Finish that
                // reference-aware reclaim so retired generations do not leak.
                let mut handles: Vec<(i64, crate::storage::Volume)> =
                    vec![(source_facts.volume_id, source.clone())];
                if target_record.id != source_facts.volume_id {
                    handles.push((target_record.id, target.clone()));
                }
                if let Ok(retired) =
                    crate::store::storage::retired_locations(context.pool(), asset).await
                {
                    for (_, volume_id, _) in &retired {
                        if handles.iter().any(|(id, _)| id == volume_id) {
                            continue;
                        }
                        let Some(record) = volumes.iter().find(|record| record.id == *volume_id)
                        else {
                            continue;
                        };
                        let Some(status) = crate::storage::VolumeStatus::parse(&record.status)
                        else {
                            continue;
                        };
                        let mount = record.mount_path.clone();
                        let public = record.public_id;
                        let epoch = u64::try_from(record.owner_epoch).unwrap_or(0);
                        if let Ok(Ok(volume)) = context
                            .run_blocking(move || {
                                crate::storage::Volume::open(&mount, public, epoch, status)
                            })
                            .await
                        {
                            handles.push((*volume_id, volume));
                        }
                    }
                }
                match crate::storage_lifecycle::reclaim_retired(
                    context.pool(),
                    &handles,
                    asset,
                    now,
                )
                .await
                {
                    Ok(removed) if removed > 0 => {
                        let _ = context
                            .audit(
                                "storage.asset.retired_reclaim",
                                asset_text,
                                &format!("removed={removed}"),
                            )
                            .await;
                    }
                    Ok(_) => {}
                    Err(error) => {
                        tracing::warn!(
                            reason = error.reason_code(),
                            "retired location cleanup failed"
                        );
                    }
                }
                HandlerOutcome::Succeeded
            }
            Err(crate::storage_lifecycle::LifecycleError::Store(
                crate::store::StoreError::StaleAttempt,
            )) => HandlerOutcome::Cancelled,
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
        let Ok(file) = volume.open_object(&facts.relative_path) else {
            return HandlerOutcome::PermanentFailure("job.asset.path".to_owned());
        };
        let cancel = context.cancel_token();
        let (actual, size) = match tokio::task::spawn_blocking(move || {
            use sha2::Digest;
            use std::io::Read;
            let mut file = file;
            let mut hasher = sha2::Sha256::new();
            let mut buffer = vec![0_u8; 64 * 1024];
            let mut size = 0_u64;
            loop {
                if cancel.is_cancelled() {
                    return Err(std::io::Error::new(
                        std::io::ErrorKind::Interrupted,
                        "verification cancelled",
                    ));
                }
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
            Ok(Err(_)) | Err(_) if context.is_cancelled() => {
                return HandlerOutcome::Cancelled;
            }
            Ok(Err(_)) | Err(_) => {
                return HandlerOutcome::TransientFailure("job.asset.read".to_owned());
            }
        };
        if actual != facts.content_digest || size != u64::try_from(facts.byte_size).unwrap_or(0) {
            let now = Timestamp::from_millis(
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_or(0, |duration| {
                        u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)
                    }),
            );
            match crate::store::storage::set_asset_quarantine_fenced(
                context.pool(),
                asset.raw(),
                true,
                now,
                Some(crate::store::jobs::AttemptFence::new(
                    context.internal_id,
                    context.owner_epoch,
                )),
                Some(crate::store::storage::QuarantineAudit {
                    action: "storage.integrity.failed",
                    target: asset_text,
                    detail: "digest/size mismatch; quarantined",
                }),
            )
            .await
            {
                Ok(()) => {}
                Err(crate::store::StoreError::StaleAttempt) => {
                    return HandlerOutcome::Cancelled;
                }
                Err(error) => {
                    return HandlerOutcome::TransientFailure(error.reason_code().to_owned());
                }
            }
            return HandlerOutcome::PermanentFailure("storage.integrity.mismatch".to_owned());
        }
        let _ = context
            .audit("storage.integrity.ok", asset_text, "digest/size verified")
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
        let _ = context
            .audit(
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
pub struct IngestHandler {
    delete_excluded_content: bool,
}

impl IngestHandler {
    /// Build the handler.
    #[must_use]
    pub fn new() -> Self {
        Self {
            delete_excluded_content: false,
        }
    }

    /// Configure whether excluded (spoken-word) sources are deleted (ADR-0084).
    #[must_use]
    pub fn with_delete_excluded_content(mut self, delete: bool) -> Self {
        self.delete_excluded_content = delete;
        self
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
        // Release-root cover directories of a watcher-created nested candidate
        // (ADR-0065). A manual ingest carries no field and keeps today's
        // source-tree-only cover detection. The entries are validated here;
        // resolving them inside the inbound tree is best-effort further down.
        let cover_root_arguments: Vec<String> = match payload.get("coverRoots") {
            None => Vec::new(),
            Some(serde_json::Value::Array(entries)) => {
                let mut roots = Vec::with_capacity(entries.len());
                for entry in entries {
                    let Some(text) = entry.as_str() else {
                        return HandlerOutcome::PermanentFailure("job.argument.invalid".to_owned());
                    };
                    if safe_inbound_relative(text).is_err() {
                        return HandlerOutcome::PermanentFailure("job.argument.invalid".to_owned());
                    }
                    roots.push(text.to_owned());
                }
                roots
            }
            Some(_) => return HandlerOutcome::PermanentFailure("job.argument.invalid".to_owned()),
        };
        // Automatic-ingest children write a hidden processing receipt on full
        // completion (ADR-0067 C01); a manual ingest never does.
        let automatic = payload
            .get("automatic")
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(false);
        let receipt_drop_directory = payload["dropDirectory"]
            .as_str()
            .unwrap_or(crate::store::auto_ingest::DEFAULT_DROP_DIRECTORY);
        let receipt_source_signature = payload["sourceSignature"].as_str().map(str::to_owned);
        // One durable job owns one logical operation, so a retry reports the same
        // operation and the same deterministic effect instead of inventing new
        // identities. The attempt identity is the claim's own reporting attempt.
        let Ok(operation) = OperationId::parse(&context.job.public_id().to_hyphenated()) else {
            return HandlerOutcome::PermanentFailure("job.identity".to_owned());
        };
        let effect = EffectId::from_public(PublicId::<kind::Effect>::from_uuid(
            context.job.public_id().as_uuid(),
        ));
        let policy = QualityPolicy::reference();
        let capture = crate::ingest::CaptureContext {
            operation,
            generation,
            policy_revision: policy.revision.0,
            registry_version: policy.registry_version,
        };
        let now = Timestamp::from_millis(
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |duration| {
                    u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)
                }),
        );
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
                move || -> Result<(std::path::PathBuf, std::path::PathBuf, Vec<std::path::PathBuf>), &'static str>
                {
                    let inbound = resolve_inbound_root(&volume_root)?;
                    let source_root = resolve_inbound_entry(&inbound, &requested_source, true)?;
                    // Cover roots are best-effort (ADR-0065): a root that
                    // cannot be resolved inside the inbound tree — for example
                    // one removed between the scan and the job — is skipped
                    // and never fails the ingest itself.
                    let mut cover_roots = Vec::new();
                    for root in &cover_root_arguments {
                        if let Ok(resolved) = resolve_inbound_entry(&inbound, root, true) {
                            cover_roots.push(resolved);
                        }
                    }
                    Ok((inbound, source_root, cover_roots))
                },
            )
            .await;
        let (source_root, cover_roots) = match resolved {
            Ok(Ok((_, source_root, cover_roots))) => (source_root, cover_roots),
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
                let _ = context
                    .audit("ingest.source_rejected", source_path, error.reason_code())
                    .await;
                tracing::warn!(
                    job = %context.job.public_id().to_hyphenated(),
                    source = source_path,
                    reason = error.reason_code(),
                    "ingest source rejected"
                );
                return HandlerOutcome::PermanentFailure(error.reason_code().to_owned());
            }
            Err(_) => {
                tracing::warn!(
                    job = %context.job.public_id().to_hyphenated(),
                    source = source_path,
                    reason = "job.source.read",
                    "ingest source read failed"
                );
                return HandlerOutcome::TransientFailure("job.source.read".to_owned());
            }
        };
        let input = match source.to_release_input(
            operation,
            generation,
            "inbound-job",
            current_year,
            main_artist_kind,
            credit_kind,
        ) {
            Ok(input) => input,
            Err(error) => {
                // An incomplete source is not a silent permanent failure: the
                // accepted design requires an open review case carrying the
                // missing required fields so an operator can resolve it. The
                // operation row is created here for that review; the job itself
                // still fails permanently because the source cannot publish.
                if let crate::ingest::source::SourceError::Incomplete { missing } = &error {
                    // Recording the review case is best-effort — the job fails
                    // permanently either way — but a swallowed recording error
                    // strands the directory without a queue case and leaves no
                    // trace, so every failure is logged.
                    let created = reporting::create_operation(
                        context.pool(),
                        &NewOperation {
                            operation,
                            kind: "ingest",
                            source_namespace: "inbound-job",
                            generation,
                            discovered_at: now,
                        },
                    )
                    .await;
                    match created {
                        Ok(_) => {
                            if let Err(record_error) = review::record_review(
                                context.pool(),
                                &NewReview {
                                    operation,
                                    generation,
                                    subject: source_path,
                                    source_path: Some(source_path),
                                    reason_code: error.reason_code(),
                                    missing_fields: missing,
                                },
                            )
                            .await
                            {
                                tracing::warn!(
                                    job = %context.job.public_id().to_hyphenated(),
                                    source = source_path,
                                    reason = error.reason_code(),
                                    missing = %missing.join(","),
                                    error = %record_error,
                                    "ingest source incomplete: review case recording failed"
                                );
                            }
                        }
                        Err(create_error) => {
                            tracing::warn!(
                                job = %context.job.public_id().to_hyphenated(),
                                source = source_path,
                                reason = error.reason_code(),
                                error = %create_error,
                                "ingest source incomplete: operation row creation failed"
                            );
                        }
                    }
                    if let Err(audit_error) = context
                        .audit(
                            "ingest.source_incomplete",
                            source_path,
                            &format!("{} missing={}", error.reason_code(), missing.join(",")),
                        )
                        .await
                    {
                        tracing::warn!(
                            job = %context.job.public_id().to_hyphenated(),
                            source = source_path,
                            error = %audit_error,
                            "ingest source incomplete: audit recording failed"
                        );
                    }
                    tracing::warn!(
                        job = %context.job.public_id().to_hyphenated(),
                        source = source_path,
                        reason = error.reason_code(),
                        missing = %missing.join(","),
                        "ingest source incomplete"
                    );
                } else {
                    let _ = context
                        .audit("ingest.source_incomplete", source_path, error.reason_code())
                        .await;
                    tracing::warn!(
                        job = %context.job.public_id().to_hyphenated(),
                        source = source_path,
                        reason = error.reason_code(),
                        "ingest source incomplete"
                    );
                }
                return HandlerOutcome::PermanentFailure(error.reason_code().to_owned());
            }
        };
        let Ok(Ok(workspace)) = context
            .run_blocking(|| crate::media::WorkDir::create("ingest-job"))
            .await
        else {
            tracing::warn!(
                job = %context.job.public_id().to_hyphenated(),
                source = source_path,
                reason = "job.workspace",
                "ingest workspace unavailable"
            );
            return HandlerOutcome::TransientFailure("job.workspace".to_owned());
        };
        if context.is_cancelled() {
            tracing::info!(
                job = %context.job.public_id().to_hyphenated(),
                source = source_path,
                "ingest cancelled before reporting setup"
            );
            return HandlerOutcome::Cancelled;
        }
        // Create the reporting operation/attempt only once the source and volume
        // are usable, so a rejected path does not leave an orphan open attempt.
        if let Err(error) = reporting::create_operation(
            context.pool(),
            &NewOperation {
                operation,
                kind: "ingest",
                source_namespace: "inbound-job",
                generation,
                discovered_at: now,
            },
        )
        .await
        {
            tracing::warn!(
                job = %context.job.public_id().to_hyphenated(),
                source = source_path,
                reason = error.reason_code(),
                "ingest operation setup failed"
            );
            return HandlerOutcome::TransientFailure(error.reason_code().to_owned());
        }
        if let Err(error) =
            reporting::start_attempt(context.pool(), operation, context.attempt, now).await
        {
            tracing::warn!(
                job = %context.job.public_id().to_hyphenated(),
                source = source_path,
                reason = error.reason_code(),
                "ingest attempt setup failed"
            );
            return HandlerOutcome::TransientFailure(error.reason_code().to_owned());
        }
        let fence = EffectFence::new(context.pool(), context.internal_id, context.owner_epoch);
        let report = match crate::ingest::pipeline::ingest_release_fenced(
            context.pool(),
            &volume,
            record.id,
            volume.owner_epoch(),
            &input,
            &workspace,
            now,
            context.cancel_token(),
            Some(&fence),
            crate::ingest::pipeline::IngestOptions {
                delete_excluded_content: self.delete_excluded_content,
            },
        )
        .await
        {
            Ok(report) => report,
            Err(crate::ingest::pipeline::IngestError::Cancelled) => {
                let _ = reporting::finish_attempt(
                    context.pool(),
                    context.attempt,
                    "failed",
                    Some("ingest.cancelled"),
                )
                .await;
                tracing::info!(
                    job = %context.job.public_id().to_hyphenated(),
                    source = source_path,
                    "ingest cancelled"
                );
                return HandlerOutcome::Cancelled;
            }
            Err(error) => {
                let _ = reporting::finish_attempt(
                    context.pool(),
                    context.attempt,
                    "failed",
                    Some(error.reason_code()),
                )
                .await;
                let _ = context
                    .audit("ingest.failed", source_path, error.reason_code())
                    .await;
                tracing::warn!(
                    job = %context.job.public_id().to_hyphenated(),
                    source = source_path,
                    reason = error.reason_code(),
                    "ingest failed"
                );
                return HandlerOutcome::TransientFailure(error.reason_code().to_owned());
            }
        };
        // ADR-0089 close-on-success: the source ingested successfully against the
        // current ingestion code, so any review still open for it was judged
        // against older code or older content and is stale. Close those cases
        // (rejected + note, never resolved, which stays reserved for an operator
        // decision) and retain them as history. Keyed on the source path, so a
        // review opened by an older operation is closed by this newer ingest.
        // Best-effort: the release is already committed, so a closure failure is
        // logged, never fatal to the job.
        if let Err(error) = crate::store::review::close_reviews_for_source(
            context.pool(),
            source_path,
            "release ingested successfully; review closed automatically (ADR-0089)",
        )
        .await
        {
            tracing::warn!(
                job = %context.job.public_id().to_hyphenated(),
                source = source_path,
                reason = error.reason_code(),
                "ingest succeeded but closing stale review cases failed"
            );
        }
        // Automatic cover detection: best-effort after the audio effect commits.
        // A verified cover file or embedded picture becomes an `auto_ingest`
        // artwork revision only when the resolved Release has no current
        // artwork; every failure path here is audited and ignored, never fatal
        // to the ingestion itself.
        let mut cover_origin: Option<String> = None;
        if report.outcome.has_effects()
            && let Some(cover) = crate::ingest::pipeline::attach_cover_for_report(
                context.pool(),
                &volume,
                record.id,
                &input,
                &report,
                &cover_roots,
                now,
            )
            .await
        {
            if let crate::ingest::cover::CoverOutcome::Attached { origin, .. } = &cover
                && let Some(relative) = origin.strip_prefix("file:")
            {
                cover_origin = Some(relative.to_owned());
            }
            if matches!(cover, crate::ingest::cover::CoverOutcome::Failed { .. }) {
                tracing::warn!(
                    job = %context.job.public_id().to_hyphenated(),
                    detail = cover.audit_detail(),
                    "automatic release cover attachment failed; ingestion is unaffected"
                );
            }
            let _ = context
                .audit("ingest.cover", source_path, &cover.audit_detail())
                .await;
        }
        // Automatic artist artwork and legacy gallery (ADR-0054, ADR-0066):
        // best-effort after the audio effect commits. The first verifiable
        // conventional artist image (artist.jpg or a numbered band photograph)
        // becomes the Artist's primary artwork only when the Artist has none;
        // conventional photographs are additionally imported as gallery
        // imagery. The cover roots' direct children are searched after the
        // candidate's own tree. Every failure is audited and ignored, never
        // fatal to the ingestion itself.
        let mut artist_origin: Option<String> = None;
        if report.outcome.has_effects()
            && let Some(release) = report.release.as_ref()
        {
            let release_public_id = release.public_id.as_uuid();
            let artist_outcome = crate::ingest::cover::attach_artist_artwork(
                context.pool(),
                &volume,
                record.id,
                release_public_id,
                &source_root,
                &cover_roots,
                now,
            )
            .await;
            if let crate::ingest::cover::CoverOutcome::Attached { origin, .. } = &artist_outcome
                && let Some(relative) = origin.strip_prefix("file:")
            {
                artist_origin = Some(relative.to_owned());
            }
            if matches!(
                artist_outcome,
                crate::ingest::cover::CoverOutcome::Failed { .. }
            ) {
                tracing::warn!(
                    job = %context.job.public_id().to_hyphenated(),
                    detail = artist_outcome.audit_detail(),
                    "automatic artist artwork attachment failed; ingestion is unaffected"
                );
            }
            let _ = context
                .audit(
                    "ingest.artist_artwork",
                    source_path,
                    &artist_outcome.audit_detail(),
                )
                .await;
            let gallery_attached = crate::ingest::cover::attach_legacy_artwork_gallery(
                context.pool(),
                &volume,
                record.id,
                release_public_id,
                &source_root,
                &cover_roots,
                now,
            )
            .await;
            if gallery_attached > 0 {
                let _ = context
                    .audit(
                        "ingest.artist_gallery",
                        source_path,
                        &format!("attached={gallery_attached}"),
                    )
                    .await;
            }
        }
        // A review-only/rejected run commits no domain effect; it is recorded as
        // a finished attempt, never as a zero-count effect. A run with counters
        // commits one deterministic effect and completes the job under the same
        // claim epoch.
        if report.outcome.has_effects() {
            let started = crate::ingest::StartedJob {
                job_id: context.internal_id,
                public_id: context.job,
                owner_epoch: context.owner_epoch,
                attempt: context.attempt,
                effect,
                kind: context.kind,
                capture,
            };
            match crate::ingest::complete_success(context.pool(), &started, &report.outcome, now)
                .await
            {
                Ok(_) => {
                    // The attempt committed an effect; close its reporting row with
                    // the same terminal disposition. A reporting failure does not
                    // invalidate the committed domain effect.
                    if let Err(error) = reporting::finish_attempt(
                        context.pool(),
                        context.attempt,
                        report.outcome.terminal.as_str(),
                        report
                            .outcome
                            .reason
                            .map(melodee_domain::quality::ReasonCode::as_str),
                    )
                    .await
                    {
                        tracing::warn!(
                            job = %context.job.public_id().to_hyphenated(),
                            reason = error.reason_code(),
                            "ingestion attempt report completion failed"
                        );
                    }
                }
                Err(crate::store::StoreError::EffectConflict { .. }) => {
                    // A prior attempt already owns this operation generation's
                    // effect and the domain effect is committed; complete the
                    // retry idempotently instead of poisoning it as permanent.
                    tracing::warn!(
                        job = %context.job.public_id().to_hyphenated(),
                        "ingestion effect already committed by a prior attempt; completing retry idempotently"
                    );
                    let _ = reporting::finish_attempt(
                        context.pool(),
                        context.attempt,
                        report.outcome.terminal.as_str(),
                        report
                            .outcome
                            .reason
                            .map(melodee_domain::quality::ReasonCode::as_str),
                    )
                    .await;
                    if let Err(error) = crate::store::jobs::complete(
                        context.pool(),
                        context.internal_id,
                        context.owner_epoch,
                        "succeeded",
                        None,
                        None,
                    )
                    .await
                    {
                        return HandlerOutcome::TransientFailure(error.reason_code().to_owned());
                    }
                }
                Err(error) => {
                    return HandlerOutcome::TransientFailure(error.reason_code().to_owned());
                }
            }
        } else if let Err(error) = reporting::finish_attempt(
            context.pool(),
            context.attempt,
            report.outcome.terminal.as_str(),
            report
                .outcome
                .reason
                .map(melodee_domain::quality::ReasonCode::as_str),
        )
        .await
        {
            return HandlerOutcome::TransientFailure(error.reason_code().to_owned());
        }
        // ADR-0067 C01: an automatic-ingest child that committed one Track per
        // discovered audio file writes the hidden, signature-bound processing
        // receipt before the watcher attempts consumption. This is best-effort
        // and never changes the ingest outcome; on failure the janitor falls
        // back to ledger analysis for the surviving directory.
        if automatic && report.outcome.has_effects() {
            match write_processing_receipt(
                context,
                &source_root,
                source_path,
                receipt_drop_directory,
                &source,
                &report,
                cover_origin.as_deref(),
                artist_origin.as_deref(),
                receipt_source_signature.as_deref(),
                now,
            )
            .await
            {
                Ok(Some(detail)) => {
                    let _ = context.audit("ingest.receipt", source_path, &detail).await;
                }
                Ok(None) => {}
                Err(reason) => {
                    tracing::warn!(
                        job = %context.job.public_id().to_hyphenated(),
                        source = source_path,
                        reason,
                        "processing receipt not written; ingestion is unaffected"
                    );
                    let _ = context
                        .audit(
                            "ingest.receipt",
                            source_path,
                            &format!("skipped reason={reason}"),
                        )
                        .await;
                }
            }
        }
        tracing::info!(
            job = %context.job.public_id().to_hyphenated(),
            source = source_path,
            tracks = report.tracks.len(),
            reviews = report.reviews.len(),
            terminal = report.outcome.terminal.as_str(),
            elapsed_ms = report.elapsed_ms,
            "release ingested"
        );
        let _ = context
            .audit(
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
    #[allow(clippy::too_many_lines)] // explicit argument, batching and fence sequence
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
            let attempt = Some(crate::store::jobs::AttemptFence::new(
                context.internal_id,
                context.owner_epoch,
            ));
            match crate::store::portability::apply(
                context.pool(),
                plan_public,
                summary.plan_revision,
                batch,
                now,
                attempt,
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
                Err(crate::store::StoreError::StaleAttempt) => {
                    return HandlerOutcome::Cancelled;
                }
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
                    let inbound = resolve_inbound_root(&volume_root)?;
                    let source = resolve_inbound_entry(&inbound, &requested_source, false)?;
                    let output = resolve_inbound_output(&inbound, &requested_output)?;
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
                crate::media::normalize_task_verified(
                    source.clone(),
                    facts.clone(),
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
        // The output rename is a nontransactional filesystem effect. Verify the
        // claim immediately before it and again after it; if ownership changed
        // during the rename, remove only the file this attempt created so a
        // replacement's output is not shadowed by stale bytes.
        let fence = EffectFence::new(context.pool(), context.internal_id, context.owner_epoch);
        if !fence.is_current().await.unwrap_or(false) {
            return HandlerOutcome::Cancelled;
        }
        let output_existed = tokio::fs::try_exists(&output).await.unwrap_or(false);
        if tokio::fs::rename(&temporary, &output).await.is_err() {
            return HandlerOutcome::PermanentFailure("job.output".to_owned());
        }
        if !fence.is_current().await.unwrap_or(false) {
            if !output_existed {
                let _ = tokio::fs::remove_file(&output).await;
            }
            return HandlerOutcome::Cancelled;
        }
        let _ = context
            .audit(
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

/// The one authoritative inbound root: the sibling of the volume root,
/// `<volume root>/../inbound` (the container topology binds it at
/// `/media/inbound`, next to the `/media/library` volume mount).
///
/// The browse endpoint, enqueue contract and both handlers use paths relative to
/// this directory. The library object tree, staging area and auxiliary objects
/// are therefore outside every accepted path by construction, and the inbound
/// drop never lives inside the library volume's own filesystem.
pub(crate) fn resolve_inbound_root(
    volume_root: &std::path::Path,
) -> Result<std::path::PathBuf, &'static str> {
    let root = std::fs::canonicalize(volume_root).map_err(|_| "job.volume.unavailable")?;
    let parent = root
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .ok_or("job.volume.unavailable")?;
    let staging = parent.join("inbound");
    if std::fs::symlink_metadata(&staging).is_ok_and(|metadata| metadata.file_type().is_symlink()) {
        // A symlinked inbound directory must not relocate the staging root.
        return Err("job.source.unsafe");
    }
    let inbound = std::fs::canonicalize(&staging).map_err(|_| "job.source.missing")?;
    if !inbound.is_dir() {
        return Err("job.source.missing");
    }
    if !inbound.starts_with(parent) {
        return Err("job.source.unsafe");
    }
    Ok(inbound)
}

fn safe_inbound_relative(value: &str) -> Result<&std::path::Path, &'static str> {
    let path = std::path::Path::new(value);
    if value.trim().is_empty()
        || path.is_absolute()
        || path
            .components()
            .any(|component| !matches!(component, std::path::Component::Normal(_)))
    {
        return Err("job.source.unsafe");
    }
    Ok(path)
}

fn resolve_inbound_entry(
    inbound: &std::path::Path,
    relative: &str,
    directory: bool,
) -> Result<std::path::PathBuf, &'static str> {
    let relative = safe_inbound_relative(relative)?;
    let resolved =
        std::fs::canonicalize(inbound.join(relative)).map_err(|_| "job.source.missing")?;
    let expected = if directory {
        resolved.is_dir()
    } else {
        resolved.is_file()
    };
    if !resolved.starts_with(inbound) || !expected {
        return Err("job.source.unsafe");
    }
    Ok(resolved)
}

fn resolve_inbound_output(
    inbound: &std::path::Path,
    relative: &str,
) -> Result<std::path::PathBuf, &'static str> {
    let relative = safe_inbound_relative(relative)?;
    let output = inbound.join(relative);
    let Some(parent) = output.parent() else {
        return Err("job.source.unsafe");
    };
    let parent = std::fs::canonicalize(parent).map_err(|_| "job.source.unsafe")?;
    if !parent.starts_with(inbound) || output.exists() {
        return Err("job.source.unsafe");
    }
    Ok(output)
}

/// The reserved inbound drop directory scanned for new or changed releases
/// (`JobKind::AutoIngest`).
///
/// Every watcher is a durable `auto_ingest` job schedule seeded once per active
/// storage volume by [`crate::store::auto_ingest::ensure_volume_watchers`]; the
/// scheduler tick starts scans, so this handler only performs one bounded scan
/// per invocation. It enqueues the ordinary ingest jobs for new or changed
/// release directories, and consumes a directory once its ingest job durably
/// reports every discovered Track: the directory is moved out of the drop tree
/// (so the drop holds only pending work) and purged. Consuming a directory
/// also cleans up its fully ingested release ancestors: directories above the
/// consumed one that hold no audio or video leave the drop with it (ADR-0064).
/// A directory whose ingest reported review, rejection or a partial publication
/// is left in place for the operator, and the durable per-directory scan state
/// keeps repeated scans of pending content idempotent.
#[derive(Debug, Clone, Copy)]
pub struct AutoIngestHandler {
    /// Whether video files inside a music-bearing directory are deleted.
    delete_videos: bool,
}

impl AutoIngestHandler {
    /// Build the handler with the documented default (delete videos).
    #[must_use]
    pub fn new() -> Self {
        Self {
            delete_videos: true,
        }
    }

    /// Override the video-deletion policy (configuration wiring and tests).
    #[must_use]
    pub fn with_delete_videos(mut self, delete_videos: bool) -> Self {
        self.delete_videos = delete_videos;
        self
    }
}

impl Default for AutoIngestHandler {
    fn default() -> Self {
        Self::new()
    }
}

// Per-scan candidate budget, not a failure condition: a scan that reaches it
// emits what it found and truncates fairly so the next scan continues (ADR-
// 0055). Failing the whole scan on overflow stalled ingestion entirely once
// the migration dropped more releases than one scan could consume.
const AUTO_INGEST_MAX_ALBUMS: usize = 1000;
/// Maximum directory entries visited per scan.
// One scan walks the whole drop tree, including already-consumed releases.
// The bound must cover the largest drop the migration produces (~22,700
// releases, order one million entries) with headroom; exceeding it fails the
// scan (job.scan.limit) and stalls ingestion entirely.
const AUTO_INGEST_MAX_ENTRIES: usize = 4_000_000;
/// Maximum drop-directory nesting depth searched for release directories.
const AUTO_INGEST_MAX_DEPTH: usize = 4;
/// Maximum truly empty directories removed during one auto-ingest scan (ADR-0091).
const MAX_EMPTY_DIRS_PER_SCAN: usize = 1_000;
/// Ingest child priority, matching the manually submitted ingest endpoint.
const AUTO_INGEST_CHILD_PRIORITY: i16 = 0;

/// A release directory candidate discovered by a watcher scan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AutoIngestCandidate {
    /// Directory path relative to the volume's `inbound/` root, using `/`.
    pub source_path: String,
    /// Content signature of the directory's release files.
    pub signature: String,
    /// Number of audio files the ingest pipeline would discover beneath the
    /// directory, or `None` when the tree is unreadable or exceeds the discovery
    /// bounds. The watcher only consumes a completed release when this count can
    /// be matched exactly against the job's committed Track count.
    pub audio_files: Option<usize>,
}

/// File extensions the watcher treats as release audio.
#[must_use]
pub fn auto_ingest_audio_extensions() -> &'static [&'static str] {
    crate::ingest::source::audio_extensions()
}

/// File extensions the watcher treats as video for the inbound-folder policy.
///
/// This list is deliberately conservative and extension-based, matching the
/// watcher's audio classification. `.m4a` is audio and is never listed here.
pub const AUTO_INGEST_VIDEO_EXTENSIONS: [&str; 18] = [
    "3g2", "3gp", "avi", "divx", "flv", "m2ts", "m4v", "mkv", "mov", "mp4", "mpeg", "mpg", "ogv",
    "ts", "vob", "webm", "wmv", "xvid",
];

/// Video extensions recognized by the inbound-folder policy.
#[must_use]
pub fn auto_ingest_video_extensions() -> &'static [&'static str] {
    &AUTO_INGEST_VIDEO_EXTENSIONS
}

fn is_auto_ingest_audio(path: &std::path::Path) -> bool {
    path.extension()
        .and_then(|value| value.to_str())
        .map(str::to_ascii_lowercase)
        .is_some_and(|extension| auto_ingest_audio_extensions().contains(&extension.as_str()))
}

fn is_auto_ingest_video(path: &std::path::Path) -> bool {
    path.extension()
        .and_then(|value| value.to_str())
        .map(str::to_ascii_lowercase)
        .is_some_and(|extension| auto_ingest_video_extensions().contains(&extension.as_str()))
}

/// Outcome of one watcher scan, including the video policy's effects.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct AutoIngestScan {
    /// Release directories to enqueue.
    pub candidates: Vec<AutoIngestCandidate>,
    /// Video-only directories skipped without descending.
    pub video_only_skipped: usize,
    /// Video files deleted from music-bearing directories.
    pub video_files_deleted: usize,
    /// Music-bearing directories skipped because video deletion failed.
    pub video_delete_failures: usize,
    /// First stable failure reason, for the scan audit.
    pub first_video_delete_failure: Option<&'static str>,
    /// True when a scan budget cut the walk short (ADR-0055): the candidates
    /// found so far are still emitted and the next scan continues the walk.
    pub truncated: bool,
    /// Music-bearing directories skipped at emission because their last
    /// watcher job reached a terminal state without committed effects and
    /// their content is unchanged since observation (ADR-0055 continuation).
    /// Skipping them keeps the per-scan candidate budget for directories that
    /// still need work instead of letting handled directories pin the walk.
    pub stable_handled_skipped: usize,
    /// Truly empty directories removed from the drop during this scan (ADR-0091).
    pub empty_dirs_removed: usize,
    /// Visible non-empty audio files directly in the drop root that were ignored
    /// because the drop root is a container of release directories, not a release.
    pub root_audio_files_ignored: usize,
}

/// Compute the watcher content signature of one release directory: a SHA-256
/// over the sorted `name/size/mtime` facts of its regular, non-hidden files.
///
/// The signature is deliberately cheap (no file reads) and deliberately
/// sensitive to in-place edits and continued copies: a directory whose files
/// are still arriving changes signature between scans and is re-enqueued once
/// it stops changing, and byte-identical re-drops are accepted by the idempotent
/// ingest pipeline rather than duplicating catalog state.
///
/// # Errors
/// Returns a stable reason code if the directory cannot be listed.
pub fn auto_ingest_signature(
    directory: &std::path::Path,
) -> Result<String, Box<dyn std::error::Error + Send + Sync>> {
    let mut facts: Vec<String> = Vec::new();
    let mut entries: Vec<std::fs::DirEntry> = Vec::new();
    for entry in std::fs::read_dir(directory)? {
        entries.push(entry?);
    }
    entries.sort_by_key(std::fs::DirEntry::file_name);
    for entry in entries {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if name.starts_with('.') {
            continue;
        }
        let metadata = std::fs::symlink_metadata(entry.path())?;
        if !metadata.is_file() {
            continue;
        }
        let modified = metadata
            .modified()?
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |duration| duration.as_nanos());
        facts.push(format!("{name}\0{}\0{modified}\n", metadata.len()));
    }
    let mut digest = <sha2::Sha256 as sha2::Digest>::new();
    for fact in &facts {
        digest.update(fact.as_bytes());
    }
    let hash = digest.finalize();
    let mut out = String::with_capacity(hash.len() * 2);
    for byte in &hash {
        write!(out, "{byte:02x}").expect("hex digest");
    }
    Ok(out)
}

/// Expected number of committed Tracks for one release root.
///
/// Normally this equals the audio-file count the ingest pipeline would discover
/// beneath the root. A valid single-file CUE over one lossless image expects one
/// Track per CUE track, so the watcher's completeness gate can consume the
/// directory only after every segment was committed (ADR-0090).
fn auto_ingest_audio_count(root: &std::path::Path) -> Option<usize> {
    crate::ingest::source::expected_committed_tracks(root)
}

/// Whether a completed ingest job accounts for every audio file still present
/// in a watched directory.
///
/// Exact equality is deliberate: a review case, a rejected file or a partial
/// publication commits fewer Tracks than the directory contains, so its source
/// is retained for the operator. `files > 0` is also deliberate: if every audio
/// file in a drop was quarantined as an ADR-0056 loser, the directory is empty
/// and is *not* consumed — there is no committed Track to attribute to it, so
/// it is left in place for the operator rather than silently deleted.
fn auto_ingest_release_is_complete(
    committed_tracks: Option<u64>,
    audio_files: Option<usize>,
) -> bool {
    match (committed_tracks, audio_files) {
        (Some(tracks), Some(files)) => {
            files > 0 && tracks == u64::try_from(files).unwrap_or(u64::MAX)
        }
        _ => false,
    }
}

/// How a directory left the drop tree during consumption.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DropConsumption {
    /// Moved out of the drop tree and deleted.
    Removed,
    /// Moved out of the drop tree, but the moved tree could not be deleted yet
    /// (for example a nested directory or one of its files is not writable by
    /// the service user). It waits in the hidden consumed area for the bounded
    /// purge pass.
    Deferred,
}

/// The effect of consuming one completed release directory (ADR-0064).
#[derive(Debug, Clone, PartialEq, Eq)]
struct ConsumedDrop {
    /// How the consumed directory itself left the drop tree.
    consumption: DropConsumption,
    /// Ancestor release directories consumed by the cleanup walk, each with
    /// its inbound-relative path and the outcome of its move.
    ancestors: Vec<(String, DropConsumption)>,
    /// Stable reason that stopped the ancestor cleanup walk, if any.
    ancestor_failure: Option<&'static str>,
}

/// Map a filesystem failure to a stable reason an operator can act on.
fn consume_reason(error: &std::io::Error) -> &'static str {
    if error.kind() == std::io::ErrorKind::PermissionDenied {
        "job.source.permission"
    } else {
        "job.source.consume"
    }
}

/// Whether any audio or video file exists in the bounded subtree rooted at
/// `directory`.
///
/// Used only by the ADR-0064 ancestor cleanup: cleanup proceeds only when the
/// subtree is provably media-free. Unreadable or over-bound subtrees report
/// `true` so the cleanup stops instead of deleting a tree the watcher could
/// not fully inspect.
fn subtree_contains_media(directory: &std::path::Path, depth: usize, visited: &mut usize) -> bool {
    if depth > AUTO_INGEST_MAX_DEPTH {
        return true;
    }
    let Ok(entries) = std::fs::read_dir(directory) else {
        return true;
    };
    for entry in entries {
        let Ok(entry) = entry else {
            return true;
        };
        *visited = visited.saturating_add(1);
        if *visited > AUTO_INGEST_MAX_ENTRIES {
            return true;
        }
        let name = entry.file_name();
        if name.to_string_lossy().starts_with('.') {
            continue;
        }
        let Ok(metadata) = std::fs::symlink_metadata(entry.path()) else {
            return true;
        };
        if metadata.file_type().is_symlink() {
            continue;
        }
        if metadata.is_file() {
            if is_auto_ingest_audio(&entry.path()) || is_auto_ingest_video(&entry.path()) {
                return true;
            }
        } else if metadata.is_dir() && subtree_contains_media(&entry.path(), depth + 1, visited) {
            return true;
        }
    }
    false
}

/// Consume the ancestor directories a fully ingested release leaves behind
/// (ADR-0064).
///
/// Walks from the consumed directory's parent up to, but not including, the
/// drop root. Each ancestor whose remaining bounded subtree holds no audio and
/// no video — every Track it accounted for was already committed by the child
/// ingest jobs — is consumed through the same guarded rename-then-delete
/// mechanism, so artwork-only residue leaves the drop with its release. The
/// walk stops at the first ancestor that still holds media, cannot be resolved
/// inside the inbound root, or cannot be moved; ancestors above the stop are
/// left for the operator. The drop root itself is never consumed.
fn prune_consumed_parents(
    volume_root: &std::path::Path,
    drop_directory: &str,
    source_path: &str,
    tag: &str,
) -> (Vec<(String, DropConsumption)>, Option<&'static str>) {
    let inbound = match resolve_inbound_root(volume_root) {
        Ok(value) => value,
        Err(reason) => return (Vec::new(), Some(reason)),
    };
    let drop = match resolve_inbound_entry(&inbound, drop_directory, true) {
        Ok(value) => value,
        Err(reason) => return (Vec::new(), Some(reason)),
    };
    let Ok(drop_relative) = safe_inbound_relative(drop_directory) else {
        return (Vec::new(), Some("job.source.unsafe"));
    };
    let mut ancestors: Vec<(String, DropConsumption)> = Vec::new();
    let mut current = std::path::Path::new(source_path).parent();
    while let Some(relative) = current {
        // The drop root is never consumed: other pending releases may live
        // directly inside it.
        if relative == drop_relative || !relative.starts_with(drop_relative) {
            break;
        }
        let relative_text = relative.to_string_lossy().into_owned();
        // An unresolvable ancestor means the tree changed underneath the scan;
        // stop rather than guess.
        let Ok(directory) = resolve_inbound_entry(&inbound, &relative_text, true) else {
            break;
        };
        if directory == drop || !directory.starts_with(&drop) {
            break;
        }
        let Ok(metadata) = std::fs::symlink_metadata(&directory) else {
            break;
        };
        if metadata.file_type().is_symlink() || !metadata.is_dir() {
            return (ancestors, Some("job.source.unsafe"));
        }
        // Fail closed: media, or a subtree the watcher cannot fully inspect.
        let mut visited = 0_usize;
        if subtree_contains_media(&directory, 0, &mut visited) {
            break;
        }
        match move_directory_to_consumed(&drop, &directory, tag) {
            Ok(consumption) => ancestors.push((relative_text, consumption)),
            Err(reason) => return (ancestors, Some(reason)),
        }
        current = relative.parent();
    }
    (ancestors, None)
}

/// Move one completed release directory out of the watcher's drop tree and try
/// to delete it, then clean up its fully ingested release ancestors
/// (ADR-0064).
///
/// Moving the directory first keeps a partial deletion out of the drop tree.
/// A cross-directory rename updates the moved directory's `..` entry, so the
/// service user needs write access to the directory itself as well as to the
/// drop root; a release copied as `0755` owned by another user therefore fails
/// with `job.source.permission` and is left untouched for the operator instead
/// of being deleted partially. The drop root itself is never consumed, because
/// other pending releases may live directly inside it. Ancestors left media-free
/// by the consumption are cleaned up by [`prune_consumed_parents`].
fn consume_drop_directory(
    volume_root: &std::path::Path,
    drop_directory: &str,
    source_path: &str,
    tag: &str,
) -> Result<ConsumedDrop, &'static str> {
    let drop_relative = safe_inbound_relative(drop_directory)?;
    let source_relative = safe_inbound_relative(source_path)?;
    if source_relative == drop_relative || !source_relative.starts_with(drop_relative) {
        return Err("job.source.unsafe");
    }
    let inbound = resolve_inbound_root(volume_root)?;
    let drop = resolve_inbound_entry(&inbound, drop_directory, true)?;
    let source = resolve_inbound_entry(&inbound, source_path, true)?;
    if source == drop || !source.starts_with(&drop) {
        return Err("job.source.unsafe");
    }
    let metadata = std::fs::symlink_metadata(&source).map_err(|_| "job.source.missing")?;
    if metadata.file_type().is_symlink() || !metadata.is_dir() {
        return Err("job.source.unsafe");
    }
    let consumption = move_directory_to_consumed(&drop, &source, tag)?;
    let (ancestors, ancestor_failure) =
        prune_consumed_parents(volume_root, drop_directory, source_path, tag);
    Ok(ConsumedDrop {
        consumption,
        ancestors,
        ancestor_failure,
    })
}

/// Move one resolved directory out of the drop tree into the hidden consumed
/// area and try to delete it.
///
/// The consumed area is hidden inside the drop root. The scan skips hidden
/// entries, and the drop root is the one directory the watcher is guaranteed
/// to be able to create inside (it created it itself when it was missing).
fn move_directory_to_consumed(
    drop: &std::path::Path,
    source: &std::path::Path,
    tag: &str,
) -> Result<DropConsumption, &'static str> {
    // Idempotent handoff: a second actor that lost the race sees "already
    // gone" instead of a generic rename failure (ADR-0067 C06).
    match std::fs::symlink_metadata(source) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Err("job.source.missing");
        }
        Err(_) => return Err("job.source.consume"),
        Ok(metadata) if metadata.file_type().is_symlink() || !metadata.is_dir() => {
            return Err("job.source.unsafe");
        }
        Ok(_) => {}
    }
    let consumed = drop.join(".consumed");
    match std::fs::symlink_metadata(&consumed) {
        Ok(existing) if existing.file_type().is_symlink() || !existing.is_dir() => {
            return Err("job.source.unsafe");
        }
        Ok(_) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            std::fs::create_dir(&consumed).map_err(|error| consume_reason(&error))?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt as _;
                let _ =
                    std::fs::set_permissions(&consumed, std::fs::Permissions::from_mode(0o2770));
            }
        }
        Err(_) => return Err("job.source.consume"),
    }
    let name = source
        .file_name()
        .and_then(|value| value.to_str())
        .ok_or("job.source.unsafe")?;
    let destination = consumed.join(format!("{tag}-{name}"));
    if destination.exists() {
        return Err("job.source.consume");
    }
    std::fs::rename(source, &destination).map_err(|error| consume_reason(&error))?;
    match std::fs::remove_dir_all(&destination) {
        Ok(()) => Ok(DropConsumption::Removed),
        Err(_) => Ok(DropConsumption::Deferred),
    }
}

/// Retry deferred deletions in the hidden consumed area, bounded per scan.
fn purge_consumed_drop(volume_root: &std::path::Path, drop_directory: &str) -> usize {
    const PURGE_LIMIT: usize = 8;
    let Ok(inbound) = resolve_inbound_root(volume_root) else {
        return 0;
    };
    let Ok(drop) = resolve_inbound_entry(&inbound, drop_directory, true) else {
        return 0;
    };
    let consumed = drop.join(".consumed");
    // The drop is operator-writable, so a symlinked consumed area must never be
    // followed: doing so could delete unrelated directories as the service user.
    let Ok(metadata) = std::fs::symlink_metadata(&consumed) else {
        return 0;
    };
    if metadata.file_type().is_symlink() || !metadata.is_dir() {
        return 0;
    }
    let Ok(entries) = std::fs::read_dir(&consumed) else {
        return 0;
    };
    let mut removed = 0_usize;
    for entry in entries.take(PURGE_LIMIT) {
        let Ok(entry) = entry else {
            continue;
        };
        let path = entry.path();
        let Ok(metadata) = std::fs::symlink_metadata(&path) else {
            continue;
        };
        let deleted = if metadata.file_type().is_symlink() || !metadata.is_dir() {
            std::fs::remove_file(&path).is_ok()
        } else {
            std::fs::remove_dir_all(&path).is_ok()
        };
        if deleted {
            removed = removed.saturating_add(1);
        }
    }
    removed
}

/// Discover release directories under a volume's drop directory.
///
/// A directory is a release candidate when it contains at least one regular,
/// non-hidden audio file (see [`auto_ingest_audio_extensions`]); candidates are
/// not descended further, hidden and symlinked entries are skipped, and both
/// the directory count and the visited-entry count are bounded. The drop
/// directory is created when absent, component by component, refusing symlinks
/// anywhere under the inbound root.
///
/// # Errors
/// Returns a stable reason code when a path is unsafe or the scan exceeds its
/// bounds; a missing drop directory is created group-writable (mode 2770 with
/// setgid), not an error. The container user owns a created drop directory, so
/// it must stay group-writable or the operator could never drop a release into
/// the very folder the watcher watches.
pub fn scan_auto_ingest_drop(
    volume_root: &std::path::Path,
    drop_directory: &str,
) -> Result<Vec<AutoIngestCandidate>, &'static str> {
    scan_auto_ingest_drop_with_policy(
        volume_root,
        drop_directory,
        true,
        &std::collections::HashMap::new(),
    )
    .map(|scan| scan.candidates)
}

/// Build the emission-time skip map from watcher scan state.
///
/// A directory qualifies when its last watcher job reached a terminal state
/// (`failed`/`cancelled`), the job committed no ingestion effect (a committed
/// effect still needs the consumption pass), a seen signature is recorded and
/// the seen signature still equals the accepted signature — the directory has
/// not changed since the terminal job. The scan compares the directory's live
/// signature against the recorded seen signature at walk time, so a directory
/// that changed afterwards is never skipped. This is the ADR-0055
/// continuation: handled, unchanged candidates are skipped at emission instead
/// of consuming the per-scan budget.
///
/// A directory whose content changed after the terminal job carries
/// `seen != signature` and must stay emittable: ADR-0051's quiescence gate
/// then observes it unchanged once and re-enqueues it. Skipping it here would
/// strand it forever, because the defer records the new signature as seen and
/// the next scan would treat the directory as stable.
pub fn stable_handled_skip_map<S: std::hash::BuildHasher>(
    states: &std::collections::BTreeMap<String, crate::store::auto_ingest::AlbumState>,
    committed_jobs: &std::collections::HashSet<sqlx::types::Uuid, S>,
) -> std::collections::HashMap<String, String> {
    let mut map = std::collections::HashMap::new();
    for (source_path, state) in states {
        let terminal = matches!(
            state.last_job_state.as_deref(),
            Some("failed" | "cancelled")
        );
        if !terminal {
            continue;
        }
        let Some(job) = state.last_job_public_id else {
            continue;
        };
        if committed_jobs.contains(&job.as_uuid()) {
            continue;
        }
        let Some(seen) = &state.seen_signature else {
            continue;
        };
        if seen != &state.signature {
            // Changed since the accepted job: keep it emittable so the
            // ADR-0051 quiescence gate can re-enqueue it once stable.
            continue;
        }
        map.insert(source_path.clone(), seen.clone());
    }
    map
}

/// Discover release directories under a volume's drop directory with the
/// inbound video policy applied.
///
/// A directory is a release candidate when it contains at least one regular,
/// non-hidden, non-empty audio file; candidates are not descended further.
/// A directory that contains video files but no audio anywhere beneath it is
/// skipped without descending (nothing to ingest). When `delete_videos` is
/// true, every non-hidden regular video file beneath an emitted candidate is
/// deleted before the candidate signature is computed; a deletion failure
/// skips that candidate for this scan so the source is never partially
/// enqueued.
///
/// # Errors
/// Returns a stable reason code when a path is unsafe or the scan exceeds its
/// bounds; a missing drop directory is created group-writable (mode 2770 with
/// setgid), not an error. The container user owns a created drop directory, so
/// it must stay group-writable or the operator could never drop a release into
/// the very folder the watcher watches.
#[allow(clippy::too_many_lines)] // explicit bounded walk and video policy
pub fn scan_auto_ingest_drop_with_policy<S: std::hash::BuildHasher>(
    volume_root: &std::path::Path,
    drop_directory: &str,
    delete_videos: bool,
    stable_handled: &std::collections::HashMap<String, String, S>,
) -> Result<AutoIngestScan, &'static str> {
    let inbound = resolve_inbound_root(volume_root)?;
    let mut drop = inbound.clone();
    for component in safe_inbound_relative(drop_directory)?.components() {
        let next = drop.join(component.as_os_str());
        if std::fs::symlink_metadata(&next).is_ok_and(|metadata| metadata.file_type().is_symlink())
        {
            return Err("job.source.unsafe");
        }
        drop = next;
    }
    let drop_existed = drop.exists();
    std::fs::create_dir_all(&drop).map_err(|_| "job.source.missing")?;
    if !drop_existed {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            std::fs::set_permissions(&drop, std::fs::Permissions::from_mode(0o2770))
                .map_err(|_| "job.source.missing")?;
        }
    }
    // Candidates are named from the inbound root, so a release discovered at
    // any drop nesting depth is addressable by the ingest job argument.
    let drop_relative = drop
        .strip_prefix(&inbound)
        .map_err(|_| "job.source.unsafe")?
        .to_string_lossy()
        .into_owned();
    let mut scan = AutoIngestScan::default();
    let mut stack: Vec<(std::path::PathBuf, String, usize)> = vec![(drop, String::new(), 0)];
    let mut visited_dirs: Vec<std::path::PathBuf> = Vec::new();
    let mut visited = 0_usize;
    'walk: while let Some((directory, prefix, depth)) = stack.pop() {
        let at_drop_root = depth == 0;
        if depth > 0 {
            visited_dirs.push(directory.clone());
        }
        let mut entries: Vec<std::fs::DirEntry> = Vec::new();
        for entry in std::fs::read_dir(&directory).map_err(|_| "job.source.unsafe")? {
            entries.push(entry.map_err(|_| "job.source.unsafe")?);
        }
        entries.sort_by_key(std::fs::DirEntry::file_name);
        let mut has_audio = false;
        let mut has_video = false;
        let mut subdirectories: Vec<std::path::PathBuf> = Vec::new();
        for entry in entries {
            visited += 1;
            if visited > AUTO_INGEST_MAX_ENTRIES {
                scan.truncated = true;
                break 'walk;
            }
            let name = entry.file_name();
            let name = name.to_string_lossy().into_owned();
            if name.starts_with('.') {
                continue;
            }
            let metadata =
                std::fs::symlink_metadata(entry.path()).map_err(|_| "job.source.unsafe")?;
            if metadata.file_type().is_symlink() {
                continue;
            }
            if metadata.is_file() {
                let path = entry.path();
                if is_auto_ingest_video(&path) {
                    has_video = true;
                }
                if is_auto_ingest_audio(&path) && metadata.len() > 0 {
                    if at_drop_root {
                        scan.root_audio_files_ignored =
                            scan.root_audio_files_ignored.saturating_add(1);
                    }
                    has_audio = true;
                }
            } else if metadata.is_dir() {
                subdirectories.push(std::path::Path::new(&name).to_path_buf());
            }
        }
        // The drop root is a container of release directories, never a release
        // itself. Loose audio files directly in the drop root (for example an
        // operator dropping a single file beside release folders) must not turn
        // the entire drop into one candidate and hide every subdirectory behind
        // it. Ignore root-level files and continue descending into children.
        if has_audio && !at_drop_root {
            let source_path = if prefix.is_empty() {
                drop_relative.clone()
            } else {
                format!("{drop_relative}/{prefix}")
            };
            safe_inbound_relative(&source_path)?;
            // ADR-0055 continuation: a directory already handled to a terminal
            // state with unchanged content is skipped at emission, without
            // consuming the per-scan candidate budget, so the walk continues
            // past handled directories instead of stalling behind them.
            if let Some(expected) = stable_handled.get(&source_path)
                && auto_ingest_signature(&directory).map_err(|_| "job.scan.unreadable")?
                    == *expected
            {
                scan.stable_handled_skipped += 1;
                continue;
            }
            if scan.candidates.len() >= AUTO_INGEST_MAX_ALBUMS {
                scan.truncated = true;
                break 'walk;
            }
            if delete_videos {
                let mut videos_visited = 0_usize;
                match delete_videos_under(&directory, 0, &mut videos_visited) {
                    Ok(deleted) => {
                        scan.video_files_deleted = scan.video_files_deleted.saturating_add(deleted);
                    }
                    Err(reason) => {
                        scan.video_delete_failures = scan.video_delete_failures.saturating_add(1);
                        scan.first_video_delete_failure.get_or_insert(reason);
                        // Do not enqueue a folder whose video policy did not
                        // complete; retry on the next scan.
                        continue;
                    }
                }
            }
            // The signature is computed after deletion so the next scan sees a
            // stable tree instead of treating the removal as new content.
            scan.candidates.push(AutoIngestCandidate {
                source_path,
                signature: auto_ingest_signature(&directory).map_err(|_| "job.scan.unreadable")?,
                audio_files: auto_ingest_audio_count(&directory),
            });
            continue;
        }
        // Video files with no music anywhere beneath: ignore the whole subtree.
        if has_video && !subtree_has_audio(&directory, depth) {
            scan.video_only_skipped = scan.video_only_skipped.saturating_add(1);
            continue;
        }
        if depth >= AUTO_INGEST_MAX_DEPTH {
            continue;
        }
        for subdirectory in subdirectories {
            let next_prefix = if prefix.is_empty() {
                subdirectory.to_string_lossy().into_owned()
            } else {
                format!("{prefix}/{}", subdirectory.to_string_lossy())
            };
            stack.push((directory.join(&subdirectory), next_prefix, depth + 1));
        }
    }
    // Empty directories discovered during the walk are removed bottom-up. Only
    // a directory that is still truly empty is unlinked; a non-empty parent,
    // hidden entry, symlink or permission failure is left untouched for the
    // next scan/janitor (ADR-0091). The drop root and hidden .consumed area are
    // never in visited_dirs.
    visited_dirs.sort_by_key(|path| std::cmp::Reverse(path.components().count()));
    for directory in visited_dirs {
        if scan.empty_dirs_removed >= MAX_EMPTY_DIRS_PER_SCAN {
            break;
        }
        let Ok(metadata) = std::fs::symlink_metadata(&directory) else {
            continue;
        };
        if metadata.file_type().is_symlink() || !metadata.is_dir() {
            continue;
        }
        let Ok(mut entries) = std::fs::read_dir(&directory) else {
            continue;
        };
        if entries.next().is_some() {
            continue;
        }
        if std::fs::remove_dir(&directory).is_ok() {
            scan.empty_dirs_removed = scan.empty_dirs_removed.saturating_add(1);
        }
    }
    scan.candidates
        .sort_by(|left, right| left.source_path.cmp(&right.source_path));
    Ok(scan)
}

/// Whether any audio file exists in the bounded subtree rooted at `directory`.
///
/// Used only to avoid pruning a video-bearing parent that still contains music
/// below it. Unreadable or over-bound subtrees report `true` so the caller
/// descends and the scan's normal error handling applies instead of silently
/// discarding music.
fn subtree_has_audio(directory: &std::path::Path, depth: usize) -> bool {
    let mut visited = 0_usize;
    subtree_has_audio_inner(directory, depth, &mut visited)
}

fn subtree_has_audio_inner(directory: &std::path::Path, depth: usize, visited: &mut usize) -> bool {
    if depth > AUTO_INGEST_MAX_DEPTH {
        return false;
    }
    let Ok(entries) = std::fs::read_dir(directory) else {
        return true;
    };
    for entry in entries {
        let Ok(entry) = entry else {
            return true;
        };
        *visited = visited.saturating_add(1);
        if *visited > AUTO_INGEST_MAX_ENTRIES {
            return true;
        }
        let name = entry.file_name();
        if name.to_string_lossy().starts_with('.') {
            continue;
        }
        let Ok(metadata) = std::fs::symlink_metadata(entry.path()) else {
            return true;
        };
        if metadata.file_type().is_symlink() {
            continue;
        }
        if metadata.is_file() {
            if is_auto_ingest_audio(&entry.path()) {
                return true;
            }
        } else if metadata.is_dir() && subtree_has_audio_inner(&entry.path(), depth + 1, visited) {
            return true;
        }
    }
    false
}

/// Delete non-hidden regular video files beneath a candidate directory.
///
/// Symlinks are skipped and the walk is depth/entry bounded. Returns the number
/// of files removed. Any removal failure aborts the walk with a stable reason so
/// the caller can keep the source un-enqueued and retry.
fn delete_videos_under(
    directory: &std::path::Path,
    depth: usize,
    visited: &mut usize,
) -> Result<usize, &'static str> {
    if depth > AUTO_INGEST_MAX_DEPTH {
        return Ok(0);
    }
    let entries = std::fs::read_dir(directory).map_err(|_| "job.source.video_delete")?;
    let mut removed = 0_usize;
    for entry in entries {
        let entry = entry.map_err(|_| "job.source.video_delete")?;
        *visited = visited.saturating_add(1);
        if *visited > AUTO_INGEST_MAX_ENTRIES {
            return Err("job.scan.limit");
        }
        let name = entry.file_name();
        if name.to_string_lossy().starts_with('.') {
            continue;
        }
        let metadata =
            std::fs::symlink_metadata(entry.path()).map_err(|_| "job.source.video_delete")?;
        if metadata.file_type().is_symlink() {
            continue;
        }
        if metadata.is_file() {
            if is_auto_ingest_video(&entry.path()) {
                std::fs::remove_file(entry.path()).map_err(|_| "job.source.video_delete")?;
                removed = removed.saturating_add(1);
            }
        } else if metadata.is_dir() {
            removed =
                removed.saturating_add(delete_videos_under(&entry.path(), depth + 1, visited)?);
        }
    }
    Ok(removed)
}

/// The release-root cover directories of one watcher candidate (ADR-0065).
///
/// Returns the candidate's ancestor directories within the drop directory,
/// nearest first and excluding the drop root itself, so a nested candidate
/// (a disc directory under a release root) can find a conventional cover file
/// beside the discs. A candidate directly under the drop root has no cover
/// roots. The result is inbound-relative and matches the candidate's own path
/// namespace, so the ingest job resolves it with the same inbound contract.
#[must_use]
pub fn auto_ingest_cover_roots(source_path: &str, drop_directory: &str) -> Vec<String> {
    let Ok(drop_relative) = safe_inbound_relative(drop_directory) else {
        return Vec::new();
    };
    let mut roots = Vec::new();
    let mut current = std::path::Path::new(source_path).parent();
    while let Some(relative) = current {
        if relative == drop_relative || !relative.starts_with(drop_relative) {
            break;
        }
        roots.push(relative.to_string_lossy().into_owned());
        current = relative.parent();
    }
    roots
}

/// The calendar year stamped onto ingest jobs enqueued by a watcher.
#[must_use]
pub fn auto_ingest_current_year(now: Timestamp) -> u16 {
    let days = now.as_millis() / 86_400_000;
    let z = i64::try_from(days).unwrap_or(i64::MAX) + 719_468;
    let era = z.div_euclid(146_097);
    let day_of_era = z - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let year = year_of_era + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted_month = (5 * day_of_year + 2) / 153;
    let year = if shifted_month >= 10 { year + 1 } else { year };
    u16::try_from(year).unwrap_or(2026)
}

impl JobHandler for AutoIngestHandler {
    #[allow(clippy::too_many_lines)] // explicit watcher resolution, scan, fan-out and audit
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
        if payload["action"].as_str() != Some("autoIngest") {
            return HandlerOutcome::PermanentFailure("job.argument.unsupported".to_owned());
        }
        let Some(volume_text) = payload["volume"].as_str() else {
            return HandlerOutcome::PermanentFailure("job.argument.invalid".to_owned());
        };
        let Ok(volume_public) = melodee_domain::public_id::PublicId::<
            melodee_domain::public_id::kind::StorageVolume,
        >::parse(volume_text) else {
            return HandlerOutcome::PermanentFailure("job.argument.invalid".to_owned());
        };
        let drop_directory = payload["dropDirectory"].as_str().unwrap_or("incoming");
        if safe_inbound_relative(drop_directory).is_err() {
            return HandlerOutcome::PermanentFailure("job.argument.invalid".to_owned());
        }
        // Watchers may pin an explicit source generation; the seeded watcher
        // omits it and defaults to the same generation 1 a manual ingest uses.
        let Some(generation) = payload.get("generation").map_or(Some(1), |value| {
            value.as_u64().and_then(|value| u32::try_from(value).ok())
        }) else {
            return HandlerOutcome::PermanentFailure("job.argument.invalid".to_owned());
        };
        let main_artist_kind = payload["mainArtistKind"].as_str().unwrap_or("group");
        let credit_kind = payload["creditKind"].as_str().unwrap_or("group");
        if melodee_domain::artist::ArtistKind::parse(main_artist_kind).is_err()
            || melodee_domain::artist::ArtistKind::parse(credit_kind).is_err()
        {
            return HandlerOutcome::PermanentFailure("job.argument.invalid".to_owned());
        }
        if context.is_cancelled() {
            return HandlerOutcome::Cancelled;
        }
        let Some(watcher) =
            (match crate::store::auto_ingest::watcher_for_job(context.pool(), context.internal_id)
                .await
            {
                Ok(watcher) => watcher,
                Err(error) => {
                    return HandlerOutcome::TransientFailure(error.reason_code().to_owned());
                }
            })
        else {
            // Without an occurrence row there is no durable scan-state namespace,
            // so the scan would re-enqueue work forever.
            return HandlerOutcome::PermanentFailure("job.schedule.missing".to_owned());
        };
        if watcher.retired {
            return HandlerOutcome::Succeeded;
        }
        let volumes = match crate::store::storage::volumes(context.pool()).await {
            Ok(value) => value,
            Err(error) => return HandlerOutcome::TransientFailure(error.reason_code().to_owned()),
        };
        let volume = volumes
            .iter()
            .find(|volume| volume.public_id == volume_public);
        let mount_path = match volume {
            None => {
                // The volume was deregistered: retire the watcher permanently.
                retire_watcher(context, watcher.public_id).await;
                return HandlerOutcome::Succeeded;
            }
            Some(record) if record.status != crate::storage::VolumeStatus::Active.as_str() => {
                // A locked or missing volume must not produce ingest fan-out;
                // the watcher stays armed and the next tick retries.
                let _ = context
                    .audit(
                        "ingest.auto.scan",
                        &watcher.public_id.to_hyphenated(),
                        &format!(
                            "volume={} skipped=watcher-volume-{}",
                            volume_public.to_hyphenated(),
                            record.status
                        ),
                    )
                    .await;
                return HandlerOutcome::Succeeded;
            }
            Some(record) => record.mount_path.clone(),
        };
        let consume_mount = mount_path.clone();
        let purge_mount = mount_path.clone();
        let drop_owned = drop_directory.to_owned();
        let delete_videos = self.delete_videos;
        // Scan state is loaded before the walk so emission can skip
        // directories already handled to a terminal state (ADR-0055
        // continuation): without the skip, handled directories that never
        // leave the drop pin the walk behind the per-scan candidate budget.
        let states =
            match crate::store::auto_ingest::load_album_states(context.pool(), watcher.schedule_id)
                .await
            {
                Ok(states) => states,
                Err(error) => {
                    return HandlerOutcome::TransientFailure(error.reason_code().to_owned());
                }
            };
        let states: std::collections::BTreeMap<String, crate::store::auto_ingest::AlbumState> =
            states
                .into_iter()
                .map(|state| (state.source_path.clone(), state))
                .collect();
        let terminal_jobs: Vec<sqlx::types::Uuid> = states
            .values()
            .filter(|state| {
                matches!(
                    state.last_job_state.as_deref(),
                    Some("failed" | "cancelled")
                )
            })
            .filter_map(|state| {
                state
                    .last_job_public_id
                    .map(melodee_domain::PublicId::as_uuid)
            })
            .collect();
        let committed_jobs = match crate::store::auto_ingest::jobs_with_committed_effects(
            context.pool(),
            &terminal_jobs,
        )
        .await
        {
            Ok(committed) => committed,
            Err(error) => {
                return HandlerOutcome::TransientFailure(error.reason_code().to_owned());
            }
        };
        let stable_handled = stable_handled_skip_map(&states, &committed_jobs);
        let scan = context
            .run_blocking(move || {
                scan_auto_ingest_drop_with_policy(
                    std::path::Path::new(&mount_path),
                    &drop_owned,
                    delete_videos,
                    &stable_handled,
                )
            })
            .await;
        let scan = match scan {
            Ok(Ok(scan)) => scan,
            Ok(Err(reason)) => {
                if context.is_cancelled() {
                    return HandlerOutcome::Cancelled;
                }
                return HandlerOutcome::TransientFailure(reason.to_owned());
            }
            Err(_) => return HandlerOutcome::TransientFailure("job.scan.panic".to_owned()),
        };
        let candidates = &scan.candidates;
        if scan.truncated {
            tracing::info!(
                volume = %volume_public.to_hyphenated(),
                emitted = candidates.len(),
                stable_handled_skipped = scan.stable_handled_skipped,
                "auto-ingest scan reached its per-scan budget; truncated fairly, next scan continues (ADR-0055)"
            );
        } else if scan.stable_handled_skipped > 0 {
            tracing::info!(
                volume = %volume_public.to_hyphenated(),
                stable_handled_skipped = scan.stable_handled_skipped,
                "auto-ingest scan skipped stable handled directories at emission (ADR-0055)"
            );
        }
        if scan.video_delete_failures > 0 {
            let _ = context
                .audit(
                    "ingest.auto.video_delete",
                    &watcher.public_id.to_hyphenated(),
                    &format!(
                        "volume={} failed={} reason={} deleted={}",
                        volume_public.to_hyphenated(),
                        scan.video_delete_failures,
                        scan.first_video_delete_failure
                            .unwrap_or("job.source.video_delete"),
                        scan.video_files_deleted,
                    ),
                )
                .await;
        }
        let purge_drop = drop_directory.to_owned();
        let purged = context
            .run_blocking(move || {
                purge_consumed_drop(std::path::Path::new(&purge_mount), &purge_drop)
            })
            .await
            .unwrap_or(0);
        let now = Timestamp::from_millis(
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |duration| {
                    u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)
                }),
        );
        let current_year = auto_ingest_current_year(now);
        let mut enqueued = 0_usize;
        let mut skipped = 0_usize;
        let mut removed = 0_usize;
        let mut deferred = 0_usize;
        let mut consume_failed = 0_usize;
        let mut first_consume_failure: Option<&'static str> = None;
        let mut ancestors_removed = 0_usize;
        let mut ancestors_deferred = 0_usize;
        let mut prune_failed = 0_usize;
        let mut first_prune_failure: Option<&'static str> = None;
        for candidate in candidates {
            if context.is_cancelled() {
                return HandlerOutcome::Cancelled;
            }
            if let Some(state) = states.get(&candidate.source_path) {
                if matches!(state.last_job_state.as_deref(), Some("queued" | "running")) {
                    skipped += 1;
                    continue;
                }
                // ADR-0051: never ingest a directory that is still changing.
                // A signature observed unchanged since the previous scan is
                // quiescent; a first sighting or a changed directory only
                // refreshes the seen signature and defers.
                if state.seen_signature.as_deref() != Some(candidate.signature.as_str()) {
                    if let Err(error) = crate::store::auto_ingest::record_seen_signature(
                        context.pool(),
                        watcher.schedule_id,
                        &candidate.source_path,
                        &candidate.signature,
                    )
                    .await
                    {
                        return HandlerOutcome::TransientFailure(error.reason_code().to_owned());
                    }
                    deferred += 1;
                    continue;
                }
                // A directory whose content has not changed since its ingest
                // job finished is either still waiting for a complete run or is
                // ready to leave the drop. It is never re-enqueued unchanged.
                // ADR-0051: consumption additionally requires an accepted job
                // so seen-only state rows are never mistaken for completions.
                if state.signature == candidate.signature && state.last_job_public_id.is_some() {
                    let committed = match state.last_job_public_id {
                        Some(job) => {
                            match crate::store::auto_ingest::committed_track_count(
                                context.pool(),
                                job,
                            )
                            .await
                            {
                                Ok(count) => count,
                                Err(error) => {
                                    return HandlerOutcome::TransientFailure(
                                        error.reason_code().to_owned(),
                                    );
                                }
                            }
                        }
                        None => None,
                    };
                    let mut left_drop = false;
                    if auto_ingest_release_is_complete(committed, candidate.audio_files) {
                        let mount = consume_mount.clone();
                        let drop = drop_directory.to_owned();
                        let source = candidate.source_path.clone();
                        let tag = state.last_job_public_id.map_or_else(
                            String::new,
                            melodee_domain::public_id::PublicId::to_hyphenated,
                        );
                        let consumed = match context
                            .run_blocking(move || {
                                consume_drop_directory(
                                    std::path::Path::new(&mount),
                                    &drop,
                                    &source,
                                    &tag,
                                )
                            })
                            .await
                        {
                            Ok(Ok(consumed)) => Some(consumed),
                            Ok(Err(reason)) => {
                                consume_failed += 1;
                                first_consume_failure.get_or_insert(reason);
                                None
                            }
                            Err(_) => {
                                consume_failed += 1;
                                first_consume_failure.get_or_insert("job.scan.panic");
                                None
                            }
                        };
                        let mut ancestor_paths: Vec<String> = Vec::new();
                        if let Some(consumed) = consumed {
                            match consumed.consumption {
                                DropConsumption::Removed => {
                                    removed += 1;
                                    left_drop = true;
                                }
                                DropConsumption::Deferred => {
                                    deferred += 1;
                                    left_drop = true;
                                }
                            }
                            // ADR-0064: media-free release ancestors left the
                            // drop with the release; count them and forget any
                            // scan state they carry.
                            for (path, consumption) in &consumed.ancestors {
                                match consumption {
                                    DropConsumption::Removed => ancestors_removed += 1,
                                    DropConsumption::Deferred => ancestors_deferred += 1,
                                }
                                ancestor_paths.push(path.clone());
                            }
                            if let Some(reason) = consumed.ancestor_failure {
                                prune_failed += 1;
                                first_prune_failure.get_or_insert(reason);
                            }
                        }
                        if left_drop {
                            // The path left the drop and its pending state is
                            // resolved; a later re-drop is discovered again.
                            if let Err(error) = crate::store::auto_ingest::delete_album_state(
                                context.pool(),
                                watcher.schedule_id,
                                &candidate.source_path,
                            )
                            .await
                            {
                                return HandlerOutcome::TransientFailure(
                                    error.reason_code().to_owned(),
                                );
                            }
                            for path in &ancestor_paths {
                                if let Err(error) = crate::store::auto_ingest::delete_album_state(
                                    context.pool(),
                                    watcher.schedule_id,
                                    path,
                                )
                                .await
                                {
                                    return HandlerOutcome::TransientFailure(
                                        error.reason_code().to_owned(),
                                    );
                                }
                            }
                        }
                    }
                    if !left_drop {
                        skipped += 1;
                    }
                    continue;
                }
            } else {
                // First sighting (ADR-0051): a directory observed only once is
                // not quiescent. Record the seen signature and defer.
                if let Err(error) = crate::store::auto_ingest::record_seen_signature(
                    context.pool(),
                    watcher.schedule_id,
                    &candidate.source_path,
                    &candidate.signature,
                )
                .await
                {
                    return HandlerOutcome::TransientFailure(error.reason_code().to_owned());
                }
                deferred += 1;
                continue;
            }
            let child_payload = serde_json::json!({
                "action": "ingest",
                "volume": volume_text,
                "sourcePath": candidate.source_path,
                "generation": generation,
                "currentYear": current_year,
                "mainArtistKind": main_artist_kind,
                "creditKind": credit_kind,
                // Release-root cover directories for nested candidates
                // (ADR-0065); empty for a candidate directly under the drop.
                "coverRoots": auto_ingest_cover_roots(&candidate.source_path, drop_directory),
                // Marks an automatic-ingest child so its completion path writes
                // the hidden processing receipt (ADR-0067 C01), and binds that
                // receipt to the signature the watcher accepted. A directory
                // that changed between the scan and ingest completion therefore
                // never gets a receipt for content the job did not process.
                "automatic": true,
                "dropDirectory": drop_directory,
                "sourceSignature": candidate.signature,
            });
            let child = melodee_domain::jobs::JobId::generate();
            let outcome = match crate::store::jobs::enqueue_with_argument(
                context.pool(),
                child,
                melodee_domain::jobs::JobKind::Ingest,
                AUTO_INGEST_CHILD_PRIORITY,
                &[],
                now,
                &child_payload.to_string(),
            )
            .await
            {
                Ok(outcome) => outcome,
                Err(error) => {
                    return HandlerOutcome::TransientFailure(error.reason_code().to_owned());
                }
            };
            let internal = match outcome {
                crate::store::reporting::RecordOutcome::Recorded(id)
                | crate::store::reporting::RecordOutcome::AlreadyRecorded(id) => id,
            };
            if let Err(error) = crate::store::auto_ingest::record_album_state(
                context.pool(),
                watcher.schedule_id,
                &candidate.source_path,
                &candidate.signature,
                internal,
            )
            .await
            {
                return HandlerOutcome::TransientFailure(error.reason_code().to_owned());
            }
            enqueued += 1;
        }
        let _ = context
            .progress(
                "auto_ingest",
                Some(100),
                Some(u64::try_from(candidates.len()).unwrap_or(u64::MAX)),
            )
            .await;
        if let Some(reason) = first_consume_failure {
            tracing::warn!(
                job = %context.job.public_id().to_hyphenated(),
                volume = %volume_public.to_hyphenated(),
                drop_directory,
                consumeReason = reason,
                consumeFailed = consume_failed,
                "auto-ingest could not consume completed drop directories; the source was kept"
            );
        }
        if let Some(reason) = first_prune_failure {
            tracing::warn!(
                job = %context.job.public_id().to_hyphenated(),
                volume = %volume_public.to_hyphenated(),
                drop_directory,
                pruneReason = reason,
                pruneFailed = prune_failed,
                "auto-ingest ancestor cleanup stopped; the remaining directories were kept"
            );
        }
        let _ = context
            .audit(
                "ingest.auto.scan",
                &watcher.public_id.to_hyphenated(),
                &format!(
                    "volume={} dropDirectory={} candidates={} enqueued={} skipped={} \
                     removed={} deferred={} consumeFailed={} consumeReason={} purged={} \
                     ancestorsRemoved={} ancestorsDeferred={} pruneFailed={} pruneReason={} \
                     deleteVideos={} videoFilesDeleted={} videoOnlySkipped={} videoDeleteFailed={} \
                     videoDeleteReason={} emptyDirsRemoved={} rootAudioFilesIgnored={}",
                    volume_public.to_hyphenated(),
                    drop_directory,
                    candidates.len(),
                    enqueued,
                    skipped,
                    removed,
                    deferred,
                    consume_failed,
                    first_consume_failure.unwrap_or("none"),
                    purged,
                    ancestors_removed,
                    ancestors_deferred,
                    prune_failed,
                    first_prune_failure.unwrap_or("none"),
                    delete_videos,
                    scan.video_files_deleted,
                    scan.video_only_skipped,
                    scan.video_delete_failures,
                    scan.first_video_delete_failure.unwrap_or("none"),
                    scan.empty_dirs_removed,
                    scan.root_audio_files_ignored,
                ),
            )
            .await;
        if enqueued > 0
            || removed > 0
            || deferred > 0
            || consume_failed > 0
            || purged > 0
            || ancestors_removed > 0
            || ancestors_deferred > 0
            || prune_failed > 0
            || scan.video_files_deleted > 0
            || scan.video_only_skipped > 0
            || scan.video_delete_failures > 0
            || scan.empty_dirs_removed > 0
            || scan.root_audio_files_ignored > 0
        {
            tracing::info!(
                job = %context.job.public_id().to_hyphenated(),
                volume = %volume_public.to_hyphenated(),
                drop_directory,
                candidates = candidates.len(),
                enqueued,
                skipped,
                removed,
                deferred,
                consumeFailed = consume_failed,
                consumeReason = first_consume_failure.unwrap_or("none"),
                purged,
                ancestorsRemoved = ancestors_removed,
                ancestorsDeferred = ancestors_deferred,
                pruneFailed = prune_failed,
                pruneReason = first_prune_failure.unwrap_or("none"),
                deleteVideos = delete_videos,
                videoFilesDeleted = scan.video_files_deleted,
                videoOnlySkipped = scan.video_only_skipped,
                videoDeleteFailed = scan.video_delete_failures,
                videoDeleteReason = scan.first_video_delete_failure.unwrap_or("none"),
                emptyDirsRemoved = scan.empty_dirs_removed,
                rootAudioFilesIgnored = scan.root_audio_files_ignored,
                "auto-ingest scan"
            );
        }
        HandlerOutcome::Succeeded
    }
}

async fn retire_watcher(
    context: &JobContext,
    schedule: melodee_domain::public_id::PublicId<melodee_domain::public_id::kind::Job>,
) {
    let _ = crate::store::operations::delete_schedule(context.pool(), schedule, "system").await;
}

/// One file collected by the receipt writer before its image disposition is
/// resolved against the catalog.
enum ReceiptPendingKind {
    /// Audio with its already-final disposition.
    Audio(String),
    /// An image whose disposition depends on what ingestion attached.
    Image,
    /// A recognized sidecar.
    Sidecar,
    /// Everything else: never ingested, recorded as skipped non-media.
    NonMedia,
}

struct ReceiptPendingFile {
    relative: String,
    size: u64,
    digest: String,
    kind: ReceiptPendingKind,
}

/// Walk the auto-ingest source tree and collect every visible regular file.
fn collect_receipt_files(
    root: &std::path::Path,
) -> Result<Vec<(String, u64, std::path::PathBuf)>, ()> {
    fn walk(
        directory: &std::path::Path,
        prefix: &str,
        depth: usize,
        visited: &mut usize,
        files: &mut Vec<(String, u64, std::path::PathBuf)>,
    ) -> Result<(), ()> {
        if depth > crate::ingest::source::MAX_SOURCE_DEPTH {
            return Ok(());
        }
        let entries = std::fs::read_dir(directory).map_err(|_| ())?;
        for entry in entries {
            let entry = entry.map_err(|_| ())?;
            *visited = visited.saturating_add(1);
            if *visited > crate::ingest::source::MAX_SOURCE_FILES {
                return Err(());
            }
            let name = entry.file_name();
            let name = name.to_string_lossy().into_owned();
            if name.starts_with('.') {
                continue;
            }
            let metadata = std::fs::symlink_metadata(entry.path()).map_err(|_| ())?;
            if metadata.file_type().is_symlink() {
                continue;
            }
            let relative = if prefix.is_empty() {
                name
            } else {
                format!("{prefix}/{name}")
            };
            if metadata.is_dir() {
                walk(&entry.path(), &relative, depth + 1, visited, files)?;
            } else if metadata.is_file() {
                files.push((relative, metadata.len(), entry.path()));
            }
        }
        Ok(())
    }
    let mut visited = 0_usize;
    let mut files = Vec::new();
    walk(root, "", 0, &mut visited, &mut files)?;
    files.sort_by(|left, right| left.0.cmp(&right.0));
    Ok(files)
}

fn is_receipt_image(name: &str) -> bool {
    std::path::Path::new(name)
        .extension()
        .and_then(|value| value.to_str())
        .map(str::to_ascii_lowercase)
        .is_some_and(|extension| {
            crate::ingest::janitor::DEFAULT_RESIDUE_EXTENSIONS.contains(&extension.as_str())
        })
}

fn is_receipt_sidecar(name: &str) -> bool {
    std::path::Path::new(name)
        .extension()
        .and_then(|value| value.to_str())
        .map(str::to_ascii_lowercase)
        .is_some_and(|extension| {
            crate::ingest::janitor::DEFAULT_SIDECAR_EXTENSIONS.contains(&extension.as_str())
        })
}

/// Write the hidden, signature-bound `.melodee-processed.json` receipt for a
/// fully processed automatic-ingest directory (ADR-0067 C01/C02).
///
/// Returns `Ok(None)` when the job did not fully process the directory (review,
/// rejection or partial publication), `Ok(Some(detail))` when written, and an
/// error reason when the best-effort write could not complete. Any error leaves
/// ingestion successful; the janitor falls back to ledger analysis.
#[allow(clippy::too_many_arguments, clippy::too_many_lines)] // explicit receipt provenance inputs
async fn write_processing_receipt(
    context: &JobContext,
    source_root: &std::path::Path,
    source_path: &str,
    drop_directory: &str,
    source: &crate::ingest::source::SourceRelease,
    report: &crate::ingest::pipeline::ReleaseReport,
    cover_origin: Option<&str>,
    artist_origin: Option<&str>,
    expected_signature: Option<&str>,
    now: Timestamp,
) -> Result<Option<String>, &'static str> {
    use crate::ingest::pipeline::TrackAction;
    use crate::ingest::receipt::{self, ProcessingReceipt, ReceiptFile};

    let audio_files = u64::try_from(source.tracks.len()).unwrap_or(u64::MAX);
    let committed = u64::from(report.effects.tracks_created)
        .saturating_add(u64::from(report.effects.tracks_reused));
    if audio_files == 0 || report.tracks.len() != source.tracks.len() || committed != audio_files {
        return Ok(None);
    }
    // Audio dispositions and digests are already known to the pipeline.
    let mut audio: std::collections::HashMap<String, (String, Option<String>)> =
        std::collections::HashMap::new();
    for (source_track, track) in source.tracks.iter().zip(report.tracks.iter()) {
        let disposition = match track.action {
            TrackAction::Published | TrackAction::Reused => track
                .track
                .as_ref()
                .map_or_else(receipt::disposition_reused, |track| {
                    receipt::disposition_track(&track.public_id.to_hyphenated())
                }),
            TrackAction::Review | TrackAction::Rejected => receipt::disposition_skipped(
                track
                    .reason
                    .map_or("skipped", melodee_domain::quality::ReasonCode::as_str),
            ),
        };
        audio.insert(
            source_track.relative_path.clone(),
            (disposition, track.digest.clone()),
        );
    }
    let cover_origin = cover_origin.map(str::to_owned);
    let artist_origin = artist_origin.map(str::to_owned);
    let root = source_root.to_path_buf();
    let walked = context
        .run_blocking(move || {
            const MAX_NON_AUDIO_BYTES: u64 = 256 * 1024 * 1024;
            let files = collect_receipt_files(&root)?;
            let signature = auto_ingest_signature(&root).map_err(|_| ())?;
            // Only write a receipt for exactly the audio set the ingest
            // discovered. A file added while the job ran is not residue and
            // must not be covered by a receipt.
            let discovered: std::collections::HashSet<&str> =
                audio.keys().map(String::as_str).collect();
            let mut seen = 0_usize;
            let mut unexpected_audio = false;
            for (relative, _, _) in &files {
                if audio.contains_key(relative) {
                    seen += 1;
                } else if is_auto_ingest_audio(std::path::Path::new(relative)) {
                    unexpected_audio = true;
                }
            }
            let complete_audio_set = !unexpected_audio && seen == discovered.len();
            let mut visited = 0_usize;
            let subtree_signature = crate::ingest::janitor::subtree_signature(
                &root,
                0,
                crate::ingest::source::MAX_SOURCE_DEPTH + 2,
                &mut visited,
                crate::ingest::source::MAX_SOURCE_FILES * 4,
            )
            .ok_or(())?;
            let mut pending = Vec::with_capacity(files.len());
            let mut non_audio_bytes = 0_u64;
            for (relative, size, absolute) in files {
                if let Some((disposition, digest)) = audio.get(&relative) {
                    let digest = match digest {
                        Some(digest) => digest.clone(),
                        None => receipt::digest_file(&absolute).map_err(|_| ())?,
                    };
                    pending.push(ReceiptPendingFile {
                        relative,
                        size,
                        digest,
                        kind: ReceiptPendingKind::Audio(disposition.clone()),
                    });
                    continue;
                }
                non_audio_bytes = non_audio_bytes.saturating_add(size);
                if non_audio_bytes > MAX_NON_AUDIO_BYTES {
                    return Err(());
                }
                let digest = receipt::digest_file(&absolute).map_err(|_| ())?;
                let kind = if is_receipt_image(&relative) {
                    ReceiptPendingKind::Image
                } else if is_receipt_sidecar(&relative) {
                    ReceiptPendingKind::Sidecar
                } else {
                    ReceiptPendingKind::NonMedia
                };
                pending.push(ReceiptPendingFile {
                    relative,
                    size,
                    digest,
                    kind,
                });
            }
            Ok::<_, ()>((signature, subtree_signature, pending, complete_audio_set))
        })
        .await
        .map_err(|_| "janitor.receipt.walk")?
        .map_err(|()| "janitor.receipt.walk")?;
    let (signature, subtree_signature, pending, complete_audio_set) = walked;
    // The receipt is bound to the signature the watcher accepted. A changed
    // directory, or an audio set that changed during the job, defers the
    // receipt to the janitor's ledger fallback instead of mislabeling content.
    if !complete_audio_set || expected_signature.is_some_and(|expected| expected != signature) {
        return Ok(None);
    }
    let image_digests: Vec<String> = pending
        .iter()
        .filter(|file| matches!(file.kind, ReceiptPendingKind::Image))
        .map(|file| file.digest.clone())
        .collect();
    let resolved = if image_digests.is_empty() {
        std::collections::HashSet::new()
    } else {
        crate::store::janitor::resolve_digests(context.pool(), &image_digests)
            .await
            .map_err(|_| "janitor.receipt.resolve")?
    };
    let mut files = Vec::with_capacity(pending.len());
    for file in pending {
        let disposition = match file.kind {
            ReceiptPendingKind::Audio(disposition) => disposition,
            ReceiptPendingKind::Sidecar => receipt::disposition_sidecar(),
            ReceiptPendingKind::NonMedia => receipt::disposition_skipped("non-media"),
            ReceiptPendingKind::Image => {
                let name = std::path::Path::new(&file.relative)
                    .file_name()
                    .map_or(String::new(), |name| name.to_string_lossy().into_owned());
                if resolved.contains(&file.digest) {
                    if cover_origin.as_deref() == Some(file.relative.as_str()) {
                        receipt::disposition_release_artwork("primary")
                    } else if artist_origin.as_deref() == Some(file.relative.as_str()) {
                        receipt::disposition_artist_artwork("primary")
                    } else {
                        match crate::ingest::cover::legacy_gallery_owner(&name) {
                            Some(crate::artwork::OwnerKind::Artist) => {
                                receipt::disposition_artist_artwork("additional")
                            }
                            Some(crate::artwork::OwnerKind::Release) => {
                                receipt::disposition_release_artwork("additional")
                            }
                            _ => receipt::disposition_skipped("unmatched-artwork"),
                        }
                    }
                } else {
                    receipt::disposition_skipped("unmatched-artwork")
                }
            }
        };
        files.push(ReceiptFile {
            path: file.relative,
            digest: file.digest,
            size: file.size,
            disposition,
        });
    }
    let receipt = ProcessingReceipt {
        schema_version: receipt::RECEIPT_SCHEMA_VERSION,
        signature,
        subtree_signature,
        job_id: context.job.public_id().to_hyphenated(),
        source_path: source_path.to_owned(),
        drop_directory: drop_directory.to_owned(),
        processed_at_ms: now.as_millis(),
        melodee_version: env!("CARGO_PKG_VERSION").to_owned(),
        files,
    };
    let root = source_root.to_path_buf();
    let file_count = receipt.files.len();
    context
        .run_blocking(move || receipt::write(&root, &receipt))
        .await
        .map_err(|_| "janitor.receipt.write")?
        .map_err(|_| "janitor.receipt.write")?;
    Ok(Some(format!(
        "written path={} files={file_count}",
        receipt::RECEIPT_FILE_NAME
    )))
}

/// Bounded drop janitor for the reserved inbound drop (ADR-0067).
///
/// The janitor is an ordinary internal job kind on the existing scheduler, one
/// seeded schedule per active volume. It classifies every directory beneath the
/// configured drop directory and, only when enforce mode was explicitly enabled
/// by the owner, reclaims what a hidden signature-bound receipt or the catalog
/// ledger verifies as fully processed. Every other ambiguity fails closed to a
/// report-only classification (ADR-0067 C03-C10).
///
/// Deletion reuses the existing rename-into-`.consumed`-then-bounded-purge
/// mechanism; there is no second deletion path. Report-only is the default and
/// deletes nothing (C12).
#[derive(Debug, Clone)]
pub struct DropJanitorHandler {
    policy: crate::ingest::janitor::JanitorPolicy,
}

impl DropJanitorHandler {
    /// Build the handler with the documented report-only policy.
    #[must_use]
    pub fn new() -> Self {
        Self {
            policy: crate::ingest::janitor::JanitorPolicy::report_only(),
        }
    }

    /// Override the operator policy (configuration wiring and tests).
    #[must_use]
    pub fn with_policy(policy: crate::ingest::janitor::JanitorPolicy) -> Self {
        Self { policy }
    }

    /// The effective policy this handler runs under.
    #[must_use]
    pub fn policy(&self) -> &crate::ingest::janitor::JanitorPolicy {
        &self.policy
    }
}

impl Default for DropJanitorHandler {
    fn default() -> Self {
        Self::new()
    }
}

/// Whether a live ingest source path references a directory (exactly, as a
/// descendant, or as an ancestor). Any overlap means the janitor must not touch
/// the directory (ADR-0067 C05).
fn janitor_job_references(source: &str, directory: &str) -> bool {
    let source = source.trim_matches('/');
    let directory = directory.trim_matches('/');
    if source.is_empty() || directory.is_empty() {
        return true;
    }
    source == directory
        || source.starts_with(&format!("{directory}/"))
        || directory.starts_with(&format!("{source}/"))
}

/// Resolve the configured drop directory inside the single inbound root.
///
/// Returns `Ok(None)` when the inbound root or drop directory does not exist yet
/// (the watcher creates it); any symlink or non-directory component refuses.
fn resolve_janitor_drop(
    volume_root: &std::path::Path,
    drop_directory: &str,
) -> Result<Option<std::path::PathBuf>, &'static str> {
    let inbound = match resolve_inbound_root(volume_root) {
        Ok(inbound) => inbound,
        Err("job.source.missing") => return Ok(None),
        Err(reason) => return Err(reason),
    };
    let mut drop = inbound.clone();
    for component in safe_inbound_relative(drop_directory)?.components() {
        let next = drop.join(component.as_os_str());
        match std::fs::symlink_metadata(&next) {
            Ok(metadata) if metadata.file_type().is_symlink() || !metadata.is_dir() => {
                return Err("janitor.drop.unsafe");
            }
            Ok(_) => drop = next,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(_) => return Err("janitor.drop.unsafe"),
        }
    }
    let canonical = std::fs::canonicalize(&drop).map_err(|_| "janitor.drop.unsafe")?;
    if !canonical.starts_with(&inbound) || canonical == inbound {
        return Err("janitor.drop.unsafe");
    }
    Ok(Some(canonical))
}

/// Track public ids recorded in a receipt, used to resolve the harvest Release.
fn receipt_track_ids(
    receipt: &crate::ingest::receipt::ProcessingReceipt,
) -> Vec<sqlx::types::Uuid> {
    receipt
        .files
        .iter()
        .filter_map(|file| file.disposition.strip_prefix("track:"))
        .filter_map(|value| sqlx::types::Uuid::parse_str(value).ok())
        .collect()
}

/// Run the ADR-0066 artist-artwork harvest over a residue directory before it is
/// reclaimed. Best-effort and bounded; owner-set artwork is never replaced.
async fn janitor_harvest(
    pool: &sqlx::PgPool,
    volume: &crate::storage::Volume,
    volume_id: i64,
    release: sqlx::types::Uuid,
    directory: &std::path::Path,
    now: Timestamp,
) -> Result<u64, &'static str> {
    let artist = crate::ingest::cover::attach_artist_artwork(
        pool,
        volume,
        volume_id,
        release,
        directory,
        &[],
        now,
    )
    .await;
    let mut harvested: u64 = match artist {
        crate::ingest::cover::CoverOutcome::Attached { .. } => 1,
        crate::ingest::cover::CoverOutcome::AlreadyPresent
        | crate::ingest::cover::CoverOutcome::None => 0,
        crate::ingest::cover::CoverOutcome::Failed { reason } => {
            tracing::warn!(
                reason,
                "drop-janitor artist-artwork harvest failed; the directory is kept"
            );
            return Err("janitor.harvest.failed");
        }
    };
    harvested = harvested.saturating_add(
        crate::ingest::cover::attach_legacy_artwork_gallery(
            pool,
            volume,
            volume_id,
            release,
            directory,
            &[],
            now,
        )
        .await as u64,
    );
    Ok(harvested)
}

impl JobHandler for DropJanitorHandler {
    #[allow(clippy::too_many_lines)] // one explicit classify/harvest/act/report pass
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
        if payload["action"].as_str() != Some("dropJanitor") {
            return HandlerOutcome::PermanentFailure("job.argument.unsupported".to_owned());
        }
        // The seeded schedule pins the volume id; an operator-triggered one-off
        // schedule (the CLI) names the volume so its payload never matches the
        // per-volume seeding query and cannot suppress the periodic janitor.
        let requested_public = match payload.get("volume").and_then(serde_json::Value::as_str) {
            Some(text) => match PublicId::<kind::StorageVolume>::parse(text) {
                Ok(public) => Some(public),
                Err(_) => {
                    return HandlerOutcome::PermanentFailure("job.argument.invalid".to_owned());
                }
            },
            None => None,
        };
        let requested_name = payload
            .get("volumeName")
            .and_then(serde_json::Value::as_str)
            .map(str::to_owned);
        if requested_public.is_none() && requested_name.is_none() {
            return HandlerOutcome::PermanentFailure("job.argument.invalid".to_owned());
        }
        let requested_drop = payload
            .get("dropDirectory")
            .and_then(serde_json::Value::as_str)
            .map(str::to_owned);
        if requested_drop
            .as_deref()
            .is_some_and(|drop| safe_inbound_relative(drop).is_err())
        {
            return HandlerOutcome::PermanentFailure("job.argument.invalid".to_owned());
        }
        // A retired per-volume schedule is a durable opt-out and is never
        // re-created. An operator-triggered one-off run (volumeName payload)
        // was requested explicitly and still runs, so retiring its transient
        // schedule can never turn the requested run into a silent no-op.
        let seeded_schedule = payload.get("volume").is_some();
        let seeded_watcher =
            match crate::store::auto_ingest::watcher_for_job(context.pool(), context.internal_id)
                .await
            {
                Ok(watcher) => watcher,
                Err(error) => {
                    return HandlerOutcome::TransientFailure(error.reason_code().to_owned());
                }
            };
        if seeded_watcher
            .as_ref()
            .is_some_and(|watcher| watcher.retired)
            && seeded_schedule
        {
            return HandlerOutcome::Succeeded;
        }
        if context.is_cancelled() {
            return HandlerOutcome::Cancelled;
        }
        // Enforce mode needs the owner's server-side switch and may only be
        // narrowed by the job argument; it can never be widened by it.
        let enforce = self.policy.enforce
            && payload
                .get("enforce")
                .and_then(serde_json::Value::as_bool)
                .unwrap_or(true);
        let volumes = match crate::store::storage::volumes(context.pool()).await {
            Ok(value) => value,
            Err(error) => return HandlerOutcome::TransientFailure(error.reason_code().to_owned()),
        };
        let record = if let Some(public) = requested_public {
            volumes.iter().find(|volume| volume.public_id == public)
        } else {
            let name = requested_name.as_deref().unwrap_or_default();
            let matches: Vec<_> = volumes
                .iter()
                .filter(|volume| volume.name == name)
                .collect();
            if matches.len() > 1 {
                return HandlerOutcome::PermanentFailure("job.volume.ambiguous".to_owned());
            }
            matches.into_iter().next()
        };
        let Some(record) = record else {
            // The volume was deregistered: nothing to scan.
            return HandlerOutcome::Succeeded;
        };
        let volume_public = record.public_id;
        if record.status != crate::storage::VolumeStatus::Active.as_str() {
            let _ = context
                .audit(
                    "ingest.janitor",
                    &volume_public.to_hyphenated(),
                    &format!(
                        "volume={} skipped=volume-{}",
                        volume_public.to_hyphenated(),
                        record.status
                    ),
                )
                .await;
            return HandlerOutcome::Succeeded;
        }
        let mount_path = record.mount_path.clone();
        let volume_epoch = u64::try_from(record.owner_epoch).unwrap_or(0);
        let volume_id = record.id;
        let Ok(status) = crate::storage::VolumeStatus::parse(&record.status)
            .ok_or_else(|| "job.volume.status".to_owned())
        else {
            return HandlerOutcome::PermanentFailure("job.volume.status".to_owned());
        };
        let Ok(Ok(volume)) = context
            .run_blocking(move || {
                crate::storage::Volume::open(&mount_path, volume_public, volume_epoch, status)
            })
            .await
        else {
            return HandlerOutcome::TransientFailure("job.volume.unavailable".to_owned());
        };
        let volume_root = volume.root().to_path_buf();
        // Resolve the drop directory the same way the watcher for this volume
        // does: an explicit payload value wins, otherwise the watcher's drop,
        // otherwise the documented default. A janitor must never scan a
        // different directory than the watcher that feeds it.
        let watcher_drop =
            match crate::store::auto_ingest::watcher_drop_directory(context.pool(), volume_public)
                .await
            {
                Ok(drop) => drop,
                Err(error) => {
                    return HandlerOutcome::TransientFailure(error.reason_code().to_owned());
                }
            };
        let mut drop_directory = requested_drop
            .clone()
            .or_else(|| watcher_drop.clone())
            .unwrap_or_else(|| crate::store::auto_ingest::DEFAULT_DROP_DIRECTORY.to_owned());
        if safe_inbound_relative(&drop_directory).is_err() {
            return HandlerOutcome::PermanentFailure("job.argument.invalid".to_owned());
        }
        let mut resolved_drop = {
            let root = volume_root.clone();
            let directory = drop_directory.clone();
            match context
                .run_blocking(move || resolve_janitor_drop(&root, &directory))
                .await
            {
                Ok(Ok(Some(drop))) => Ok(drop),
                Ok(Ok(None)) => Err("janitor.drop.missing"),
                Ok(Err(reason)) => Err(reason),
                Err(_) => return HandlerOutcome::TransientFailure("job.scan.panic".to_owned()),
            }
        };
        // An existing schedule can pin a drop that no longer exists while the
        // volume's watcher scans a different one (for example the historical
        // seed of `incoming` beside a watcher on `complete`). Repoint it once,
        // ever audited, and only when the watcher's drop actually exists; a
        // configured drop that exists is never overwritten.
        if resolved_drop == Err("janitor.drop.missing")
            && seeded_schedule
            && let (Some(schedule_id), Some(watcher_drop)) = (
                seeded_watcher.as_ref().map(|watcher| watcher.schedule_id),
                watcher_drop.as_deref(),
            )
            && watcher_drop != drop_directory
            && let Ok(Ok(Some(candidate))) = {
                let root = volume_root.clone();
                let directory = watcher_drop.to_owned();
                context
                    .run_blocking(move || resolve_janitor_drop(&root, &directory))
                    .await
            }
        {
            match crate::store::auto_ingest::repoint_janitor_drop(
                context.pool(),
                schedule_id,
                watcher_drop,
                "system:drop_janitor",
            )
            .await
            {
                Ok(true) => {
                    let _ = context
                        .audit(
                            "ingest.janitor.repoint",
                            &volume_public.to_hyphenated(),
                            &format!(
                                "schedule={schedule_id} from={drop_directory} to={watcher_drop} \
                                 reason=drop-missing"
                            ),
                        )
                        .await;
                    drop_directory = watcher_drop.to_owned();
                    resolved_drop = Ok(candidate);
                }
                Ok(false) => {}
                Err(error) => {
                    return HandlerOutcome::TransientFailure(error.reason_code().to_owned());
                }
            }
        }
        let drop = match resolved_drop {
            Ok(drop) => drop,
            Err("janitor.drop.missing") => {
                let _ = context
                    .audit(
                        "ingest.janitor",
                        &volume_public.to_hyphenated(),
                        &format!(
                            "volume={} dropDirectory={drop_directory} skipped=drop-missing enforce={enforce}",
                            volume_public.to_hyphenated()
                        ),
                    )
                    .await;
                return HandlerOutcome::Succeeded;
            }
            Err(reason) => return HandlerOutcome::TransientFailure(reason.to_owned()),
        };
        let now = Timestamp::from_millis(
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |duration| {
                    u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)
                }),
        );
        let now_ms = now.as_millis();
        let volume_text = volume_public.to_hyphenated();
        let previous = crate::store::janitor::latest_report(context.pool(), &volume_text)
            .await
            .ok()
            .flatten();
        let previous_cursor = previous
            .as_ref()
            .and_then(|report| report.next_cursor.clone());
        let previous_signatures: std::collections::HashMap<String, String> =
            previous.as_ref().map_or_default(|report| {
                report
                    .entries
                    .iter()
                    .map(|entry| (entry.path.clone(), entry.signature.clone()))
                    .collect()
            });
        let policy = self.policy.clone();
        let drop_for_walk = drop.clone();
        let drop_relative = drop_directory.clone();
        let walk = context
            .run_blocking(move || {
                crate::ingest::janitor::walk_drop(&drop_for_walk, &drop_relative, &policy)
            })
            .await;
        let walk = match walk {
            Ok(Ok(walk)) => walk,
            Ok(Err(error)) => return HandlerOutcome::TransientFailure(error.reason.to_owned()),
            Err(_) => return HandlerOutcome::TransientFailure("job.scan.panic".to_owned()),
        };
        if let Some(reason) = walk.failure {
            return HandlerOutcome::TransientFailure(reason.to_owned());
        }
        let mut work: Vec<crate::ingest::janitor::DirectoryFacts> = walk
            .directories
            .into_iter()
            .filter(|facts| !facts.relative.is_empty() && facts.relative != drop_directory)
            .collect();
        if let Some(cursor) = &previous_cursor {
            work.retain(|facts| facts.relative.as_str() > cursor.as_str());
        }
        let mut truncated = walk.truncated;
        if work.len() > self.policy.max_directories {
            work.truncate(self.policy.max_directories);
            truncated = true;
        }
        let next_cursor = truncated
            .then(|| work.last().map(|facts| facts.relative.clone()))
            .flatten();
        // Parents first so a verified release root removes its subtree in one
        // guarded move instead of being invalidated by its own child reclaims.
        work.sort_by(|left, right| {
            left.depth()
                .cmp(&right.depth())
                .then(left.relative.cmp(&right.relative))
        });
        let open_sources = match crate::store::janitor::open_ingest_sources(context.pool()).await {
            Ok(sources) => sources,
            Err(error) => return HandlerOutcome::TransientFailure(error.reason_code().to_owned()),
        };
        let mut entries: Vec<crate::ingest::janitor::ReportEntry> = Vec::new();
        let mut reclaimed_prefixes: Vec<String> = Vec::new();
        let mut protected_prefixes: Vec<String> = Vec::new();
        let mut hash_remaining = self.policy.max_hash_bytes;
        let mut first_failure_reason: Option<String> = None;
        let melodee_version = env!("CARGO_PKG_VERSION");
        for facts in work {
            if context.is_cancelled() {
                return HandlerOutcome::Cancelled;
            }
            if reclaimed_prefixes
                .iter()
                .chain(protected_prefixes.iter())
                .any(|prefix| {
                    facts.relative == *prefix || facts.relative.starts_with(&format!("{prefix}/"))
                })
            {
                continue;
            }
            let open_job = open_sources
                .iter()
                .any(|source| janitor_job_references(source, &facts.relative));
            let age_ok = crate::ingest::janitor::age_settled(
                facts.newest_mtime_ms,
                now_ms,
                self.policy.settle_ms,
            );
            let previous_match = previous_signatures
                .get(&facts.relative)
                .is_some_and(|signature| signature == &facts.direct_signature);
            let quiescent = age_ok && previous_match;
            let receipt_view: Result<
                Option<&crate::ingest::receipt::ProcessingReceipt>,
                crate::ingest::receipt::ReceiptError,
            > = facts
                .receipt
                .as_ref()
                .map(Option::as_ref)
                .map_err(|error| *error);
            let receipt_valid = matches!(
                &receipt_view,
                Ok(Some(receipt))
                    if receipt.matches_signature(&facts.direct_signature)
                        && receipt.subtree_signature == facts.subtree_signature
            );
            // The ledger fallback reads content only for directories that have no
            // matching receipt and still look reclaimable; the per-cycle budget
            // defers larger trees to the next cycle.
            let needs_ledger =
                !receipt_valid && facts.reclaimable_shape() && (facts.has_audio || facts.has_image);
            let mut ledger_pairs: Vec<(String, String)> = Vec::new();
            if needs_ledger {
                let remaining = hash_remaining;
                let facts_for_hash = facts.clone();
                if let Ok(Some((pairs, bytes))) = context
                    .run_blocking(move || {
                        crate::ingest::janitor::hash_ledger_content(&facts_for_hash, remaining)
                    })
                    .await
                {
                    hash_remaining = hash_remaining.saturating_sub(bytes);
                    ledger_pairs = pairs;
                }
            }
            let ledger_digests: Vec<String> = ledger_pairs
                .iter()
                .filter(|(path, _)| {
                    facts.files.iter().any(|file| {
                        file.relative == *path
                            && matches!(
                                file.kind,
                                crate::ingest::janitor::FileKind::Audio
                                    | crate::ingest::janitor::FileKind::Image
                            )
                    })
                })
                .map(|(_, digest)| digest.clone())
                .collect();
            let mut to_resolve: Vec<String> = Vec::new();
            if let Ok(Some(receipt)) = &receipt_view {
                to_resolve.extend(receipt.catalog_digests());
            }
            to_resolve.extend(ledger_digests.iter().cloned());
            let resolved = if to_resolve.is_empty() {
                std::collections::HashSet::new()
            } else {
                match crate::store::janitor::resolve_digests(context.pool(), &to_resolve).await {
                    Ok(resolved) => resolved,
                    Err(error) => {
                        return HandlerOutcome::TransientFailure(error.reason_code().to_owned());
                    }
                }
            };
            let mut classification =
                crate::ingest::janitor::classify(&crate::ingest::janitor::ClassifyInput {
                    facts: &facts,
                    receipt: receipt_view,
                    resolved_digests: &resolved,
                    open_job,
                    quiescent,
                    ledger_digests: (!ledger_digests.is_empty())
                        .then_some(ledger_digests.as_slice()),
                    harvested: false,
                });
            let mut harvest_count: u64 = 0;
            if enforce
                && facts.has_image
                && matches!(
                    classification.verdict,
                    crate::ingest::janitor::Verdict::Reclaim
                        | crate::ingest::janitor::Verdict::Backfill
                )
            {
                let releases = match &receipt_view {
                    Ok(Some(receipt)) => {
                        let tracks = receipt_track_ids(receipt);
                        if tracks.is_empty() {
                            Ok(Vec::new())
                        } else {
                            crate::store::janitor::releases_for_tracks(context.pool(), &tracks)
                                .await
                        }
                    }
                    _ => {
                        crate::store::janitor::releases_for_digests(context.pool(), &ledger_digests)
                            .await
                    }
                };
                match releases {
                    Err(error) => {
                        return HandlerOutcome::TransientFailure(error.reason_code().to_owned());
                    }
                    Ok(releases) if releases.len() == 1 => {
                        match janitor_harvest(
                            context.pool(),
                            &volume,
                            volume_id,
                            releases[0],
                            &facts.absolute,
                            now,
                        )
                        .await
                        {
                            Ok(count) => harvest_count = count,
                            Err(reason) => {
                                classification = crate::ingest::janitor::Classification {
                                    verdict: crate::ingest::janitor::Verdict::FailClosed,
                                    reason,
                                    receipt_state: classification.receipt_state,
                                    quiescent: false,
                                };
                            }
                        }
                        // Newly imported imagery is now catalog content; re-verify
                        // a ledger directory before reclaiming it.
                        if harvest_count > 0 && !ledger_pairs.is_empty() {
                            let remaining = hash_remaining;
                            let facts_for_hash = facts.clone();
                            if let Ok(Some((pairs, bytes))) = context
                                .run_blocking(move || {
                                    crate::ingest::janitor::hash_ledger_content(
                                        &facts_for_hash,
                                        remaining,
                                    )
                                })
                                .await
                            {
                                hash_remaining = hash_remaining.saturating_sub(bytes);
                                ledger_pairs = pairs;
                                let refreshed: Vec<String> = ledger_pairs
                                    .iter()
                                    .filter(|(path, _)| {
                                        facts.files.iter().any(|file| {
                                            file.relative == *path
                                                && matches!(
                                                    file.kind,
                                                    crate::ingest::janitor::FileKind::Audio
                                                        | crate::ingest::janitor::FileKind::Image
                                                )
                                        })
                                    })
                                    .map(|(_, digest)| digest.clone())
                                    .collect();
                                if !refreshed.is_empty()
                                    && let Ok(resolved) = crate::store::janitor::resolve_digests(
                                        context.pool(),
                                        &refreshed,
                                    )
                                    .await
                                {
                                    classification = crate::ingest::janitor::classify(
                                        &crate::ingest::janitor::ClassifyInput {
                                            facts: &facts,
                                            receipt: receipt_view,
                                            resolved_digests: &resolved,
                                            open_job,
                                            quiescent,
                                            ledger_digests: Some(refreshed.as_slice()),
                                            harvested: true,
                                        },
                                    );
                                }
                            }
                        }
                    }
                    Ok(_) => {
                        // No unambiguous Release to harvest into: an eligible
                        // artist photograph could be lost, so fail closed.
                        classification = crate::ingest::janitor::Classification {
                            verdict: crate::ingest::janitor::Verdict::FailClosed,
                            reason: "janitor.harvest.owner",
                            receipt_state: classification.receipt_state,
                            quiescent: false,
                        };
                    }
                }
            }
            if facts.has_storage_marker {
                protected_prefixes.push(facts.relative.clone());
            }
            let mut action = "none";
            let mut reason = classification.reason;
            let destructive = matches!(
                classification.verdict,
                crate::ingest::janitor::Verdict::Reclaim
                    | crate::ingest::janitor::Verdict::Backfill
                    | crate::ingest::janitor::Verdict::Empty
            );
            if destructive && !classification.quiescent {
                reason = "janitor.quiescence";
            } else if destructive && enforce {
                if classification.verdict == crate::ingest::janitor::Verdict::Backfill {
                    // Case 4 writes the retroactive receipt before consumption.
                    let receipt = crate::ingest::janitor::build_backfilled_receipt(
                        &facts,
                        &ledger_pairs,
                        &context.job.public_id().to_hyphenated(),
                        &drop_directory,
                        now_ms,
                        melodee_version,
                    );
                    let directory = facts.absolute.clone();
                    if let Ok(Ok(())) = context
                        .run_blocking(move || crate::ingest::receipt::write(&directory, &receipt))
                        .await
                    {
                        let _ = context
                            .audit(
                                "ingest.janitor.backfill",
                                &facts.relative,
                                "receipt=written",
                            )
                            .await;
                    } else {
                        let _ = context
                            .audit(
                                "ingest.janitor.backfill",
                                &facts.relative,
                                "receipt=write_failed",
                            )
                            .await;
                        first_failure_reason
                            .get_or_insert_with(|| "janitor.receipt.backfill".to_owned());
                    }
                }
                let drop_for_move = drop.clone();
                let directory = facts.absolute.clone();
                let tag = format!("janitor-{}", context.job.public_id().to_hyphenated());
                match context
                    .run_blocking(move || {
                        move_directory_to_consumed(&drop_for_move, &directory, &tag)
                    })
                    .await
                {
                    Ok(Ok(DropConsumption::Removed)) => {
                        action = if classification.verdict == crate::ingest::janitor::Verdict::Empty
                        {
                            "deleted"
                        } else if harvest_count > 0 {
                            "reclaimed_harvested"
                        } else {
                            "reclaimed"
                        };
                        reclaimed_prefixes.push(facts.relative.clone());
                    }
                    Ok(Ok(DropConsumption::Deferred)) => {
                        action = "deferred_purge";
                        reclaimed_prefixes.push(facts.relative.clone());
                    }
                    Ok(Err("job.source.missing")) => action = "already_gone",
                    Ok(Err(reason_code)) => {
                        action = "failed";
                        reason = reason_code;
                        first_failure_reason.get_or_insert_with(|| reason_code.to_owned());
                    }
                    Err(_) => {
                        action = "failed";
                        reason = "job.scan.panic";
                        first_failure_reason.get_or_insert_with(|| "job.scan.panic".to_owned());
                    }
                }
            } else if destructive {
                action = if classification.verdict == crate::ingest::janitor::Verdict::Empty {
                    "would_delete"
                } else {
                    "would_reclaim"
                };
            } else if classification.verdict == crate::ingest::janitor::Verdict::Invalidate {
                if enforce {
                    let directory = facts.absolute.clone();
                    match context
                        .run_blocking(move || crate::ingest::receipt::invalidate(&directory))
                        .await
                    {
                        Ok(Ok(())) => action = "invalidated",
                        Ok(Err(_)) => {
                            action = "failed";
                            reason = "janitor.receipt.invalidate";
                            first_failure_reason
                                .get_or_insert_with(|| "janitor.receipt.invalidate".to_owned());
                        }
                        Err(_) => {
                            action = "failed";
                            reason = "job.scan.panic";
                            first_failure_reason.get_or_insert_with(|| "job.scan.panic".to_owned());
                        }
                    }
                } else {
                    action = "would_invalidate";
                }
            }
            if matches!(
                classification.verdict,
                crate::ingest::janitor::Verdict::FailClosed
                    | crate::ingest::janitor::Verdict::HeldIncomplete
            ) {
                first_failure_reason.get_or_insert_with(|| reason.to_owned());
            }
            // C10: every reclaim, invalidation, backfill and report-only
            // classification is audited as `ingest.janitor`.
            let audit_this = action != "none"
                || !matches!(
                    classification.verdict,
                    crate::ingest::janitor::Verdict::Pending
                        | crate::ingest::janitor::Verdict::Deferred
                );
            if audit_this {
                let _ = context
                    .audit(
                        "ingest.janitor",
                        &facts.relative,
                        &format!(
                            "classification={} action={} reason={} enforce={enforce}",
                            classification.verdict.as_str(),
                            action,
                            reason
                        ),
                    )
                    .await;
            }
            entries.push(crate::ingest::janitor::ReportEntry {
                path: facts.relative.clone(),
                classification: classification.verdict.as_str().to_owned(),
                action: action.to_owned(),
                reason: reason.to_owned(),
                receipt: classification.receipt_state.to_owned(),
                signature: facts.direct_signature.clone(),
                files: facts.file_count(),
                bytes: facts.total_bytes,
                age_ms: facts
                    .newest_mtime_ms
                    .map(|modified| now_ms.saturating_sub(modified)),
                quiescent: classification.quiescent,
                has_audio: facts.has_audio,
                has_video: facts.has_video,
            });
        }
        let counts = crate::ingest::janitor::summarize(&entries);
        let report = crate::ingest::janitor::JanitorReport {
            schema_version: 1,
            volume: volume_public.to_hyphenated(),
            drop_directory: drop_directory.clone(),
            enforce,
            generated_at_ms: now_ms,
            job_id: context.job.public_id().to_hyphenated(),
            truncated,
            next_cursor,
            counts: counts.clone(),
            first_failure_reason: first_failure_reason.clone(),
            policy: crate::ingest::janitor::ReportPolicy::from_policy(&self.policy),
            entries,
        };
        if let Err(error) =
            crate::store::janitor::capture_report(context.pool(), &report, now).await
        {
            return HandlerOutcome::TransientFailure(error.reason_code().to_owned());
        }
        let counts_detail: String = counts
            .iter()
            .map(|(key, value)| format!("{key}={value}"))
            .collect::<Vec<_>>()
            .join(" ");
        let _ = context
            .audit(
                "ingest.janitor",
                &volume_public.to_hyphenated(),
                &format!(
                    "volume={} dropDirectory={drop_directory} enforce={enforce} truncated={truncated} \
                     firstFailureReason={} {}",
                    volume_public.to_hyphenated(),
                    first_failure_reason.as_deref().unwrap_or("none"),
                    counts_detail
                ),
            )
            .await;
        let _ = context
            .progress(
                "drop_janitor",
                Some(100),
                u64::try_from(report.entries.len()).ok(),
            )
            .await;
        if enforce {
            tracing::info!(
                job = %context.job.public_id().to_hyphenated(),
                volume = %volume_public.to_hyphenated(),
                drop_directory,
                truncated,
                firstFailureReason = first_failure_reason.as_deref().unwrap_or("none"),
                counts = %counts_detail,
                "drop janitor enforce run"
            );
        } else {
            tracing::info!(
                job = %context.job.public_id().to_hyphenated(),
                volume = %volume_public.to_hyphenated(),
                drop_directory,
                truncated,
                firstFailureReason = first_failure_reason.as_deref().unwrap_or("none"),
                counts = %counts_detail,
                "drop janitor dry run (report-only)"
            );
        }
        HandlerOutcome::Succeeded
    }
}

/// Composite handler registered by the API worker supervisor.
///
/// One supervisor claims any admissible kind, so the bounded concurrency ceiling
/// applies across the whole registered workload while the durable per-type and
/// per-resource limits still decide what may be admitted. A kind without a
/// registered handler fails permanently and visibly instead of being silently
/// requeued.
#[derive(Debug, Clone)]
pub struct LibraryHandlers {
    delete_videos: bool,
    delete_excluded_content: bool,
    janitor: crate::ingest::janitor::JanitorPolicy,
}

impl LibraryHandlers {
    /// Build the composite handler with the documented video-deletion default
    /// and a report-only drop-janitor policy.
    #[must_use]
    pub fn new() -> Self {
        Self {
            delete_videos: true,
            delete_excluded_content: false,
            janitor: crate::ingest::janitor::JanitorPolicy::report_only(),
        }
    }

    /// Configure the automatic-ingest video-deletion policy.
    #[must_use]
    pub fn with_delete_videos(mut self, delete_videos: bool) -> Self {
        self.delete_videos = delete_videos;
        self
    }

    /// Configure whether excluded (spoken-word) sources are deleted (ADR-0084).
    #[must_use]
    pub fn with_delete_excluded_content(mut self, delete: bool) -> Self {
        self.delete_excluded_content = delete;
        self
    }

    /// Configure the drop-janitor policy. Enforce mode stays behind the owner's
    /// server-side switch; this builder can only pass through what configuration
    /// validated.
    #[must_use]
    pub fn with_janitor(mut self, janitor: crate::ingest::janitor::JanitorPolicy) -> Self {
        self.janitor = janitor;
        self
    }
}

impl Default for LibraryHandlers {
    fn default() -> Self {
        Self::new()
    }
}

/// Re-evaluate sources that still carry an open review against the current
/// ingestion code (ADR-0089).
///
/// A bounded reconciliation job: each cycle examines a capped batch of open
/// review sources and re-enqueues an ordinary ingest job for those that are due
/// — never evaluated, past their exponential backoff, or changed since the last
/// evaluation. A successful re-ingest closes the source's open reviews through
/// the close-on-success primitive, so stale cases, extractor improvements and
/// operator media edits all heal on a later cycle without waiting for a release.
///
/// The handler never ingests, moves or deletes media itself. It only re-enqueues
/// ingest jobs inside the reserved inbound staging tree and records durable
/// per-source reconciliation state; all ingestion effects stay on the ordinary,
/// fenced and audited ingest path.
#[derive(Debug, Clone, Copy)]
pub struct ReviewReconcileHandler;

impl ReviewReconcileHandler {
    /// Build the handler.
    #[must_use]
    pub fn new() -> Self {
        Self
    }
}

impl Default for ReviewReconcileHandler {
    fn default() -> Self {
        Self::new()
    }
}

impl JobHandler for ReviewReconcileHandler {
    #[allow(clippy::too_many_lines)] // one bounded candidate loop with explicit audits
    async fn handle(&self, context: &JobContext) -> HandlerOutcome {
        let batch = i64::from(context.batch_size.max(1));
        let candidates =
            match crate::store::review::reconciliation_candidates(context.pool(), batch).await {
                Ok(candidates) => candidates,
                Err(error) => {
                    return HandlerOutcome::TransientFailure(error.reason_code().to_owned());
                }
            };
        if candidates.is_empty() {
            let _ = context
                .audit(
                    "ingest.review_reconcile",
                    &context.job.public_id().to_hyphenated(),
                    "examined=0 re_enqueued=0 superseded=0 skipped=0 unresolved=0",
                )
                .await;
            return HandlerOutcome::Succeeded;
        }

        let volumes = match crate::store::storage::volumes(context.pool()).await {
            Ok(volumes) => volumes,
            Err(error) => return HandlerOutcome::TransientFailure(error.reason_code().to_owned()),
        };
        let active: Vec<&crate::store::storage::VolumeRecord> = volumes
            .iter()
            .filter(|volume| volume.status == crate::storage::VolumeStatus::Active.as_str())
            .collect();

        let now = Timestamp::from_millis(
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |duration| {
                    u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)
                }),
        );
        let current_year = auto_ingest_current_year(now);

        let mut re_enqueued = 0_usize;
        let mut superseded = 0_usize;
        let mut skipped = 0_usize;
        let mut unresolved = 0_usize;

        for candidate in &candidates {
            // Resolve the source inside an active volume's inbound tree with the
            // same safety gate the ingest handler uses (ADR-0004): inbound-only,
            // no traversal, no symlink escape.
            let mut resolved: Option<(String, std::path::PathBuf)> = None;
            for volume in &active {
                let Ok(inbound) = resolve_inbound_root(std::path::Path::new(&volume.mount_path))
                else {
                    continue;
                };
                if let Ok(source_dir) =
                    resolve_inbound_entry(&inbound, &candidate.source_path, true)
                {
                    resolved = Some((volume.public_id.to_string(), source_dir));
                    break;
                }
            }
            let Some((volume_text, source_dir)) = resolved else {
                // Not present under any active volume's inbound tree. The reaper
                // (ADR-0083) owns vanished sources; skip it without consuming a
                // full batch forever. Recording the skipped attempt puts this
                // source on the reconciliation backoff so the bounded batch can
                // reach present sources on subsequent cycles.
                unresolved += 1;
                if let Err(error) = crate::store::review::record_reconciliation_unresolved(
                    context.pool(),
                    &candidate.source_path,
                )
                .await
                {
                    return HandlerOutcome::TransientFailure(error.reason_code().to_owned());
                }
                continue;
            };

            let Ok(signature) = auto_ingest_signature(&source_dir) else {
                skipped += 1;
                continue;
            };
            let changed = candidate
                .last_signature
                .as_deref()
                .is_none_or(|last| last != signature);
            if !changed && !candidate.due {
                // Unchanged and still inside its backoff window: leave it alone.
                skipped += 1;
                continue;
            }

            // Keep one current open case per source: a failed re-evaluation
            // opens a fresh case, so close older duplicates as superseded.
            match crate::store::review::supersede_older_reviews_for_source(
                context.pool(),
                &candidate.source_path,
                "superseded by ADR-0089 re-evaluation",
            )
            .await
            {
                Ok(count) => superseded += usize::try_from(count).unwrap_or(0),
                Err(error) => {
                    return HandlerOutcome::TransientFailure(error.reason_code().to_owned());
                }
            }

            // Re-enqueue an ordinary ingest job so the current ingestion code
            // (including ADR-0085 year discovery) judges the source afresh. The
            // receipt mechanism is intentionally not triggered (`automatic`
            // absent): reconciliation closes reviews, it does not manage the
            // drop tree.
            let payload = serde_json::json!({
                "action": "ingest",
                "volume": volume_text,
                "sourcePath": candidate.source_path,
                "generation": candidate.source_generation,
                "currentYear": current_year,
                "coverRoots": [],
            });
            let child = melodee_domain::jobs::JobId::generate();
            match crate::store::jobs::enqueue_with_argument(
                context.pool(),
                child,
                melodee_domain::jobs::JobKind::Ingest,
                AUTO_INGEST_CHILD_PRIORITY,
                &[],
                now,
                &payload.to_string(),
            )
            .await
            {
                Ok(_) => {
                    if let Err(error) = crate::store::review::record_reconciliation_attempt(
                        context.pool(),
                        &candidate.source_path,
                        &signature,
                        changed,
                    )
                    .await
                    {
                        return HandlerOutcome::TransientFailure(error.reason_code().to_owned());
                    }
                    re_enqueued += 1;
                }
                Err(error) => {
                    return HandlerOutcome::TransientFailure(error.reason_code().to_owned());
                }
            }
        }

        let _ = context
            .audit(
                "ingest.review_reconcile",
                &context.job.public_id().to_hyphenated(),
                &format!(
                    "examined={} re_enqueued={} superseded={} skipped={} unresolved={}",
                    candidates.len(),
                    re_enqueued,
                    superseded,
                    skipped,
                    unresolved
                ),
            )
            .await;

        HandlerOutcome::Succeeded
    }
}

impl JobHandler for LibraryHandlers {
    async fn handle(&self, context: &JobContext) -> HandlerOutcome {
        match context.kind {
            JobKind::Reassess => ReassessHandler::new().handle(context).await,
            JobKind::Cleanup => CleanupHandler::new().handle(context).await,
            JobKind::Report => ReportHandler::new().handle(context).await,
            JobKind::Publish => MoveHandler::new().handle(context).await,
            JobKind::Probe => ProbeHandler::new().handle(context).await,
            JobKind::Reconcile => ReconcileHandler::new().handle(context).await,
            JobKind::Ingest => {
                IngestHandler::new()
                    .with_delete_excluded_content(self.delete_excluded_content)
                    .handle(context)
                    .await
            }
            JobKind::AutoIngest => {
                AutoIngestHandler::new()
                    .with_delete_videos(self.delete_videos)
                    .handle(context)
                    .await
            }
            JobKind::Normalize => NormalizeHandler::new().handle(context).await,
            JobKind::ImportState => ImportStateHandler::new().handle(context).await,
            JobKind::DropJanitor => {
                DropJanitorHandler::with_policy(self.janitor.clone())
                    .handle(context)
                    .await
            }
            JobKind::ReviewReconcile => ReviewReconcileHandler::new().handle(context).await,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fixture {
        root: std::path::PathBuf,
    }

    impl Fixture {
        fn create() -> Self {
            let root = std::env::temp_dir().join(format!(
                "melodee-inbound-contract-{}-{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_or(0, |duration| duration.as_nanos())
            ));
            std::fs::create_dir_all(root.join("inbound/Album/Disc 1")).expect("inbound tree");
            std::fs::create_dir_all(root.join("library/objects")).expect("object tree");
            std::fs::write(root.join("inbound/Album/Disc 1/01 - Track.mp3"), b"fixture")
                .expect("track");
            std::fs::write(root.join("library/objects/published.mp3"), b"published")
                .expect("object");
            Self { root }
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.root);
        }
    }

    #[test]
    fn inbound_paths_are_relative_to_the_inbound_root_and_nested_names_work() {
        let fixture = Fixture::create();
        let inbound = resolve_inbound_root(&fixture.root.join("library")).expect("inbound root");
        let directory =
            resolve_inbound_entry(&inbound, "Album/Disc 1", true).expect("nested directory");
        assert!(directory.ends_with("Album/Disc 1"));
        let file = resolve_inbound_entry(&inbound, "Album/Disc 1/01 - Track.mp3", false)
            .expect("nested file");
        assert!(file.starts_with(&inbound));
        let output =
            resolve_inbound_output(&inbound, "Album/Disc 1/normalized.mp3").expect("output");
        assert!(output.starts_with(&inbound));
    }

    #[test]
    fn absolute_and_traversal_paths_are_refused() {
        let fixture = Fixture::create();
        let inbound = resolve_inbound_root(&fixture.root.join("library")).expect("inbound root");
        for unsafe_path in [
            "/etc/passwd",
            "../objects/published.mp3",
            "Album/../../objects",
        ] {
            assert_eq!(
                resolve_inbound_entry(&inbound, unsafe_path, false).unwrap_err(),
                "job.source.unsafe",
                "{unsafe_path}"
            );
            assert_eq!(
                resolve_inbound_output(&inbound, unsafe_path).unwrap_err(),
                "job.source.unsafe",
                "{unsafe_path}"
            );
        }
    }

    #[test]
    fn volume_root_relative_inbound_prefix_is_not_a_second_contract() {
        let fixture = Fixture::create();
        let inbound = resolve_inbound_root(&fixture.root.join("library")).expect("inbound root");
        assert_eq!(
            resolve_inbound_entry(&inbound, "inbound/Album/Disc 1", true).unwrap_err(),
            "job.source.missing",
            "the only accepted contract is relative to inbound/, so a browser path must not \
             repeat the inbound prefix"
        );
    }

    #[cfg(unix)]
    #[test]
    fn symlinks_cannot_escape_the_inbound_root() {
        let fixture = Fixture::create();
        std::os::unix::fs::symlink(
            fixture.root.join("library/objects"),
            fixture.root.join("inbound/escape"),
        )
        .expect("symlink");
        let inbound = resolve_inbound_root(&fixture.root.join("library")).expect("inbound root");
        assert_eq!(
            resolve_inbound_entry(&inbound, "escape/published.mp3", false).unwrap_err(),
            "job.source.unsafe"
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_symlinked_inbound_root_cannot_relocate_outside_the_volume() {
        let fixture = Fixture::create();
        std::fs::remove_dir_all(fixture.root.join("inbound")).expect("remove inbound");
        std::os::unix::fs::symlink(
            fixture.root.join("library/objects"),
            fixture.root.join("inbound"),
        )
        .expect("symlink");
        assert_eq!(
            resolve_inbound_root(&fixture.root.join("library")).unwrap_err(),
            "job.source.unsafe"
        );
    }

    #[test]
    fn objects_outside_inbound_are_not_selectable() {
        let fixture = Fixture::create();
        let inbound = resolve_inbound_root(&fixture.root.join("library")).expect("inbound root");
        assert_eq!(
            resolve_inbound_entry(&inbound, "published.mp3", false).unwrap_err(),
            "job.source.missing"
        );
        assert_eq!(
            resolve_inbound_entry(&inbound, "../objects", true).unwrap_err(),
            "job.source.unsafe"
        );
    }

    struct WatcherFixture {
        root: std::path::PathBuf,
    }

    impl WatcherFixture {
        fn create() -> Self {
            let root = std::env::temp_dir().join(format!(
                "melodee-auto-ingest-{}-{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_or(0, |duration| duration.as_nanos())
            ));
            std::fs::create_dir_all(root.join("library")).expect("volume root");
            std::fs::create_dir_all(root.join("inbound")).expect("inbound tree");
            Self { root }
        }

        fn write(&self, relative: &str, bytes: &[u8]) {
            let path = self.root.join(relative);
            std::fs::create_dir_all(path.parent().expect("parent")).expect("directory");
            std::fs::write(path, bytes).expect("file");
        }
    }

    impl Drop for WatcherFixture {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.root);
        }
    }

    #[test]
    fn auto_ingest_year_tracks_the_utc_calendar() {
        let day: u64 = 86_400_000;
        // 2024-01-01, 2024-12-31, 2025-01-01, 2026-01-01 and 2038-01-19 UTC.
        for (days, year) in [
            (19_723, 2024_u16),
            (20_087, 2024),
            (20_089, 2025),
            (20_454, 2026),
            (24_855, 2038),
        ] {
            assert_eq!(
                auto_ingest_current_year(Timestamp::from_millis(days * day)),
                year,
                "days={days}"
            );
        }
    }

    #[test]
    fn auto_ingest_signature_tracks_visible_regular_files() {
        let fixture = WatcherFixture::create();
        fixture.write("drop/01.mp3", b"one");
        fixture.write("drop/02.flac", b"two");
        fixture.write("drop/.hidden.mp3", b"hidden");
        fixture.write("drop/Sub/inner.mp3", b"inner");
        let first = auto_ingest_signature(&fixture.root.join("drop")).expect("signature");
        assert!(first.len() == 64 && first.chars().all(|c| c.is_ascii_hexdigit()));
        // Rewriting a visible file in place changes its modification time and
        // therefore the signature; hidden files never contribute.
        std::thread::sleep(std::time::Duration::from_millis(2));
        fixture.write("drop/01.mp3", b"ONE");
        let second = auto_ingest_signature(&fixture.root.join("drop")).expect("signature");
        assert_ne!(first, second);
        // The signature covers only the directory's own visible files, so the
        // nested subdirectory is invisible to it.
        fixture.write("drop/other.txt", b"notes");
        let third = auto_ingest_signature(&fixture.root.join("drop")).expect("signature");
        assert_ne!(second, third, "non-audio files are part of the release");
    }

    #[test]
    fn processing_receipt_is_invisible_to_content_signatures() {
        let fixture = WatcherFixture::create();
        let album = fixture.root.join("drop/Album");
        fixture.write("drop/Album/01.mp3", b"one");
        fixture.write("drop/Album/cover.jpg", b"cover");
        let direct_before = auto_ingest_signature(&album).expect("signature");
        let mut visited = 0;
        let subtree_before = crate::ingest::janitor::subtree_signature(
            &album,
            0,
            crate::ingest::janitor::DEFAULT_MAX_DEPTH,
            &mut visited,
            10_000,
        )
        .expect("subtree");
        let receipt = crate::ingest::receipt::ProcessingReceipt {
            schema_version: crate::ingest::receipt::RECEIPT_SCHEMA_VERSION,
            signature: direct_before.clone(),
            subtree_signature: subtree_before.clone(),
            job_id: "job".to_owned(),
            source_path: "incoming/Album".to_owned(),
            drop_directory: "incoming".to_owned(),
            processed_at_ms: 1,
            melodee_version: "1.7.0".to_owned(),
            files: Vec::new(),
        };
        crate::ingest::receipt::write(&album, &receipt).expect("write receipt");
        assert_eq!(
            auto_ingest_signature(&album).expect("signature"),
            direct_before,
            "the hidden receipt must not change the ADR-0051 signature"
        );
        let mut visited = 0;
        assert_eq!(
            crate::ingest::janitor::subtree_signature(
                &album,
                0,
                crate::ingest::janitor::DEFAULT_MAX_DEPTH,
                &mut visited,
                10_000,
            )
            .expect("subtree"),
            subtree_before,
            "the hidden receipt must not change the janitor subtree signature"
        );
        crate::ingest::receipt::invalidate(&album).expect("invalidate");
        assert_eq!(
            auto_ingest_signature(&album).expect("signature"),
            direct_before,
            "invalidating the receipt must not change quiescence state either"
        );
    }

    #[test]
    fn consumed_move_is_guarded_and_reports_already_gone() {
        let fixture = WatcherFixture::create();
        fixture.write("inbound/incoming/Album/01.mp3", b"one");
        let drop = fixture.root.join("inbound/incoming");
        let album = drop.join("Album");
        assert_eq!(
            move_directory_to_consumed(&drop, &album, "janitor").expect("first move"),
            DropConsumption::Removed
        );
        assert!(!album.exists());
        assert_eq!(
            move_directory_to_consumed(&drop, &album, "janitor").unwrap_err(),
            "job.source.missing",
            "a second actor sees already-gone and treats it as a no-op"
        );
    }

    #[cfg(unix)]
    #[test]
    fn scan_creates_a_missing_drop_directory_group_writable() {
        use std::os::unix::fs::PermissionsExt as _;
        let fixture = WatcherFixture::create();
        // `inbound` exists but `incoming` does not: the scan creates it as the
        // container user, and a default 0755 would lock the host operator out
        // of the drop box (exactly the overmounted-inbound bug).
        scan_auto_ingest_drop(&fixture.root.join("library"), "incoming").expect("scan");
        let mode = std::fs::metadata(fixture.root.join("inbound/incoming"))
            .expect("drop directory")
            .permissions()
            .mode();
        assert_eq!(
            mode & 0o7777,
            0o2770,
            "a container-created drop directory must be group-writable with setgid"
        );
    }

    #[test]
    fn scan_finds_nested_release_directories_and_skips_noise() {
        let fixture = WatcherFixture::create();
        fixture.write("inbound/incoming/Artist - Album/01.mp3", b"one");
        fixture.write(
            "inbound/incoming/Artist - Album/Extras/extra.flac",
            b"bonus",
        );
        fixture.write(
            "inbound/incoming/Various/2024/Single - Song/track.flac",
            b"single",
        );
        fixture.write("inbound/incoming/Nope/notes.txt", b"not an album");
        fixture.write("inbound/incoming/Empty/zero-byte.mp3", b"");
        fixture.write("inbound/incoming/.Hidden/01.mp3", b"hidden");
        fixture.write("inbound/elsewhere/01.mp3", b"outside the drop directory");
        #[cfg(unix)]
        std::os::unix::fs::symlink(
            fixture.root.join("inbound/elsewhere"),
            fixture.root.join("inbound/incoming/Linked"),
        )
        .expect("symlink");
        let candidates =
            scan_auto_ingest_drop(&fixture.root.join("library"), "incoming").expect("scan");
        let paths: Vec<&str> = candidates
            .iter()
            .map(|candidate| candidate.source_path.as_str())
            .collect();
        assert_eq!(
            paths,
            vec![
                "incoming/Artist - Album",
                "incoming/Various/2024/Single - Song"
            ]
        );
        assert_eq!(
            candidates[0].audio_files,
            Some(2),
            "the release count includes the nested bonus audio"
        );
        assert_eq!(candidates[1].audio_files, Some(1));
        // A zero-byte audio file, hidden trees, symlinked trees, non-audio
        // directories and anything outside the drop directory are not releases;
        // an album's subdirectory is not a second release.
    }

    #[test]
    fn scan_ignores_loose_drop_root_audio_and_still_descends() {
        let fixture = WatcherFixture::create();
        fixture.write(
            "inbound/incoming/loose.mp3",
            b"loose audio at the drop root",
        );
        fixture.write("inbound/incoming/audiobook.m4b", b"excluded audiobook");
        fixture.write("inbound/incoming/Album/01.flac", b"one");
        fixture.write("inbound/incoming/Artist/Release/CD 1/02.mp3", b"two");
        let root = fixture.root.join("inbound/incoming");
        let root_signature = auto_ingest_signature(&root).expect("root signature");
        let mut stable_handled = std::collections::HashMap::new();
        stable_handled.insert("incoming".to_owned(), root_signature);
        let scan = scan_auto_ingest_drop_with_policy(
            &fixture.root.join("library"),
            "incoming",
            true,
            &stable_handled,
        )
        .expect("scan");
        let paths: Vec<&str> = scan
            .candidates
            .iter()
            .map(|candidate| candidate.source_path.as_str())
            .collect();
        assert_eq!(
            paths,
            vec!["incoming/Album", "incoming/Artist/Release/CD 1"],
            "loose drop-root audio must not hide release subdirectories"
        );
        assert_eq!(scan.root_audio_files_ignored, 1);
        assert_eq!(
            scan.stable_handled_skipped, 0,
            "the drop root is never itself a stable-handled release candidate"
        );
        assert!(
            root.join("loose.mp3").exists(),
            "root-level files are ignored, never deleted"
        );
    }

    #[test]
    fn scan_skips_video_only_directories_and_deletes_videos_from_mixed_releases() {
        let fixture = WatcherFixture::create();
        // Video-only subtree: no candidate, and no file is deleted.
        fixture.write("inbound/incoming/Movie/trailer.mkv", b"video");
        fixture.write("inbound/incoming/Movie/Extras/scene.mp4", b"video");
        // Mixed release: music and video at more than one depth.
        fixture.write("inbound/incoming/Artist - Album/01.mp3", b"one");
        fixture.write("inbound/incoming/Artist - Album/concert.mkv", b"video");
        fixture.write("inbound/incoming/Artist - Album/Disc 1/bonus.MP4", b"video");
        fixture.write("inbound/incoming/Artist - Album/cover.jpg", b"image");
        let scan = scan_auto_ingest_drop_with_policy(
            &fixture.root.join("library"),
            "incoming",
            true,
            &std::collections::HashMap::new(),
        )
        .expect("scan");
        let paths: Vec<&str> = scan
            .candidates
            .iter()
            .map(|candidate| candidate.source_path.as_str())
            .collect();
        assert_eq!(paths, vec!["incoming/Artist - Album"]);
        assert_eq!(scan.video_only_skipped, 1);
        assert_eq!(scan.video_files_deleted, 2);
        assert_eq!(scan.video_delete_failures, 0);
        assert!(
            !fixture
                .root
                .join("inbound/incoming/Artist - Album/concert.mkv")
                .exists()
        );
        assert!(
            !fixture
                .root
                .join("inbound/incoming/Artist - Album/Disc 1/bonus.MP4")
                .exists()
        );
        assert!(
            fixture
                .root
                .join("inbound/incoming/Artist - Album/01.mp3")
                .exists(),
            "audio is never deleted"
        );
        assert!(
            fixture
                .root
                .join("inbound/incoming/Artist - Album/cover.jpg")
                .exists(),
            "non-video sidecars are retained"
        );
        assert!(
            fixture
                .root
                .join("inbound/incoming/Movie/trailer.mkv")
                .exists(),
            "a video-only directory is ignored, not deleted"
        );
    }

    #[test]
    fn scan_removes_truly_empty_directories_but_keeps_root_hidden_and_parents() {
        let fixture = WatcherFixture::create();
        fixture.write("inbound/incoming/Album/01.mp3", b"one");
        let drop = fixture.root.join("inbound/incoming");
        std::fs::create_dir_all(drop.join("Empty/Nested")).expect("nested empty");
        std::fs::create_dir_all(drop.join("ParentWithChild/EmptyChild")).expect("empty child");
        fixture.write("inbound/incoming/ParentWithChild/keep.txt", b"keep");
        std::fs::create_dir_all(drop.join(".HiddenEmpty")).expect("hidden empty");
        let scan = scan_auto_ingest_drop_with_policy(
            &fixture.root.join("library"),
            "incoming",
            true,
            &std::collections::HashMap::new(),
        )
        .expect("scan");
        assert_eq!(scan.candidates.len(), 1);
        assert_eq!(
            scan.empty_dirs_removed, 3,
            "Nested, Empty and ParentWithChild/EmptyChild are removed"
        );
        assert!(!drop.join("Empty").exists());
        assert!(!drop.join("ParentWithChild/EmptyChild").exists());
        assert!(drop.join("ParentWithChild/keep.txt").exists());
        assert!(drop.join(".HiddenEmpty").exists());
        assert!(drop.exists(), "the drop root is never removed");
    }

    #[test]
    fn scan_keeps_videos_when_the_delete_policy_is_disabled() {
        let fixture = WatcherFixture::create();
        fixture.write("inbound/incoming/Album/01.mp3", b"one");
        fixture.write("inbound/incoming/Album/concert.mkv", b"video");
        let scan = scan_auto_ingest_drop_with_policy(
            &fixture.root.join("library"),
            "incoming",
            false,
            &std::collections::HashMap::new(),
        )
        .expect("scan");
        assert_eq!(scan.candidates.len(), 1);
        assert_eq!(scan.video_files_deleted, 0);
        assert!(
            fixture
                .root
                .join("inbound/incoming/Album/concert.mkv")
                .exists(),
            "the disabled policy leaves video bytes in place"
        );
    }

    #[cfg(unix)]
    #[test]
    fn scan_video_policy_ignores_hidden_and_symlinked_videos() {
        let fixture = WatcherFixture::create();
        fixture.write("inbound/incoming/Album/01.mp3", b"one");
        fixture.write("inbound/incoming/Album/.hidden.mkv", b"hidden video");
        std::os::unix::fs::symlink(
            fixture.root.join("inbound/incoming/Album/.hidden.mkv"),
            fixture.root.join("inbound/incoming/Album/link.mkv"),
        )
        .expect("symlink");
        let scan = scan_auto_ingest_drop_with_policy(
            &fixture.root.join("library"),
            "incoming",
            true,
            &std::collections::HashMap::new(),
        )
        .expect("scan");
        assert_eq!(scan.candidates.len(), 1);
        assert_eq!(scan.video_files_deleted, 0);
        assert!(
            fixture
                .root
                .join("inbound/incoming/Album/.hidden.mkv")
                .exists()
        );
        assert!(
            fixture
                .root
                .join("inbound/incoming/Album/link.mkv")
                .exists()
        );
    }

    #[test]
    fn video_only_parent_with_nested_music_is_not_pruned() {
        let fixture = WatcherFixture::create();
        // A stray video at the parent must not hide music in a subdirectory.
        fixture.write("inbound/incoming/Box/concert.mkv", b"video");
        fixture.write("inbound/incoming/Box/CD 1/01.mp3", b"one");
        let scan = scan_auto_ingest_drop_with_policy(
            &fixture.root.join("library"),
            "incoming",
            true,
            &std::collections::HashMap::new(),
        )
        .expect("scan");
        let paths: Vec<&str> = scan
            .candidates
            .iter()
            .map(|candidate| candidate.source_path.as_str())
            .collect();
        assert_eq!(paths, vec!["incoming/Box/CD 1"]);
        assert_eq!(scan.video_only_skipped, 0);
    }

    #[test]
    fn cover_roots_list_the_candidate_ancestors_within_the_drop() {
        // A nested disc candidate gets its release root, nearest first; the
        // drop root itself is never a cover root (ADR-0065).
        assert_eq!(
            auto_ingest_cover_roots("complete/Album/Disc 1", "complete"),
            vec!["complete/Album".to_owned()],
        );
        assert_eq!(
            auto_ingest_cover_roots("complete/Various/2024/Single - Song", "complete"),
            vec![
                "complete/Various/2024".to_owned(),
                "complete/Various".to_owned(),
            ],
        );
        // A candidate directly under the drop root has no cover roots, and a
        // path outside the drop namespace yields nothing.
        assert_eq!(
            auto_ingest_cover_roots("complete/Album", "complete"),
            Vec::<String>::new()
        );
        assert_eq!(
            auto_ingest_cover_roots("elsewhere/Album/Disc 1", "complete"),
            Vec::<String>::new()
        );
        assert_eq!(
            auto_ingest_cover_roots("complete/Album/Disc 1", "../escape"),
            Vec::<String>::new()
        );
    }

    #[test]
    fn consumption_cleans_up_media_free_release_ancestors() {
        let fixture = WatcherFixture::create();
        // A multi-disc release: the disc directories are the watched
        // candidates; the release root holds artwork residue (ADR-0064).
        fixture.write("inbound/incoming/Album/Disc 1/01.mp3", b"one");
        fixture.write("inbound/incoming/Album/Disc 2/02.mp3", b"two");
        fixture.write("inbound/incoming/Album/cover.jpg", b"art");
        let volume = fixture.root.join("library");
        // Consuming the first disc keeps the release root: the second disc
        // still holds audio beneath it.
        let consumed =
            consume_drop_directory(&volume, "incoming", "incoming/Album/Disc 1", "job-1")
                .expect("consume disc 1");
        assert_eq!(consumed.consumption, DropConsumption::Removed);
        assert!(
            consumed.ancestors.is_empty(),
            "the release root still holds media"
        );
        assert!(fixture.root.join("inbound/incoming/Album/Disc 2").is_dir());
        assert!(
            fixture
                .root
                .join("inbound/incoming/Album/cover.jpg")
                .exists()
        );
        // Consuming the last disc leaves a media-free release root: the
        // artwork-only residue leaves the drop with its release.
        let consumed =
            consume_drop_directory(&volume, "incoming", "incoming/Album/Disc 2", "job-2")
                .expect("consume disc 2");
        assert_eq!(consumed.consumption, DropConsumption::Removed);
        assert_eq!(consumed.ancestor_failure, None);
        assert_eq!(
            consumed
                .ancestors
                .iter()
                .map(|(path, consumption)| (path.as_str(), *consumption))
                .collect::<Vec<_>>(),
            vec![("incoming/Album", DropConsumption::Removed)],
        );
        assert!(!fixture.root.join("inbound/incoming/Album").exists());
        // The drop root survives and only the consumed trees wait in
        // `.consumed`; both were deleted, so it is empty.
        assert!(fixture.root.join("inbound/incoming").is_dir());
        let consumed_dir = fixture.root.join("inbound/incoming/.consumed");
        assert!(consumed_dir.is_dir());
        assert!(
            std::fs::read_dir(consumed_dir)
                .expect("consumed area")
                .next()
                .is_none(),
            "removed trees leave nothing behind"
        );
    }

    #[test]
    fn consumption_does_not_delete_video_residue_with_a_fully_ingested_release() {
        let fixture = WatcherFixture::create();
        fixture.write("inbound/incoming/Album/Disc 1/01.mp3", b"one");
        fixture.write("inbound/incoming/Album/Bonus/scene.mp4", b"video");
        fixture.write("inbound/incoming/Album/cover.jpg", b"art");
        let volume = fixture.root.join("library");
        let consumed =
            consume_drop_directory(&volume, "incoming", "incoming/Album/Disc 1", "job-1")
                .expect("consume");
        assert!(
            consumed.ancestors.is_empty(),
            "video residue blocks ancestor cleanup (ADR-0050-C01)"
        );
        let album = fixture.root.join("inbound/incoming/Album");
        assert!(album.is_dir());
        assert!(
            album.join("Bonus/scene.mp4").exists(),
            "video material is never deleted"
        );
        assert!(album.join("cover.jpg").exists());
        assert!(
            !album.join("Disc 1").exists(),
            "the fully ingested disc still leaves the drop"
        );
    }

    #[test]
    fn consumption_prunes_media_free_ancestor_chains_up_to_the_drop_root() {
        let fixture = WatcherFixture::create();
        fixture.write("inbound/incoming/Group/2024/Album/Disc 1/01.mp3", b"one");
        fixture.write("inbound/incoming/Group/2024/Album/cover.jpg", b"art");
        let volume = fixture.root.join("library");
        let consumed = consume_drop_directory(
            &volume,
            "incoming",
            "incoming/Group/2024/Album/Disc 1",
            "job-1",
        )
        .expect("consume");
        assert_eq!(consumed.ancestor_failure, None);
        assert_eq!(
            consumed
                .ancestors
                .iter()
                .map(|(path, _)| path.as_str())
                .collect::<Vec<_>>(),
            vec![
                "incoming/Group/2024/Album",
                "incoming/Group/2024",
                "incoming/Group"
            ],
        );
        assert!(!fixture.root.join("inbound/incoming/Group").exists());
        assert!(
            fixture.root.join("inbound/incoming").is_dir(),
            "the drop root is never consumed"
        );
    }

    #[test]
    fn scan_skips_stable_handled_directories_without_consuming_the_budget() {
        let fixture = WatcherFixture::create();
        // The walk visits directories in reverse-alphabetical order. One scan
        // budget of already-handled directories sorts ahead of a fresh
        // release, so without emission-time skipping the fresh release is cut
        // off by the per-scan budget (the production starvation mode).
        let mut stable_handled = std::collections::HashMap::new();
        for index in 0..AUTO_INGEST_MAX_ALBUMS {
            let name = format!("Z Handled {index:04}");
            fixture.write(&format!("inbound/incoming/{name}/01.mp3"), b"one");
            let signature =
                auto_ingest_signature(&fixture.root.join("inbound/incoming").join(&name))
                    .expect("signature");
            stable_handled.insert(format!("incoming/{name}"), signature);
        }
        fixture.write("inbound/incoming/A Fresh/01.mp3", b"one");
        let scan = scan_auto_ingest_drop_with_policy(
            &fixture.root.join("library"),
            "incoming",
            true,
            &stable_handled,
        )
        .expect("scan");
        let paths: Vec<&str> = scan
            .candidates
            .iter()
            .map(|candidate| candidate.source_path.as_str())
            .collect();
        assert_eq!(paths, vec!["incoming/A Fresh"]);
        assert!(
            !scan.truncated,
            "handled directories must not consume the per-scan candidate budget"
        );
        assert_eq!(scan.stable_handled_skipped, AUTO_INGEST_MAX_ALBUMS);
    }

    #[test]
    fn scan_emits_a_handled_directory_whose_content_changed() {
        let fixture = WatcherFixture::create();
        fixture.write("inbound/incoming/Album/01.mp3", b"one");
        let mut stable_handled = std::collections::HashMap::new();
        stable_handled.insert("incoming/Album".to_owned(), "stale-signature".to_owned());
        let scan = scan_auto_ingest_drop_with_policy(
            &fixture.root.join("library"),
            "incoming",
            true,
            &stable_handled,
        )
        .expect("scan");
        let paths: Vec<&str> = scan
            .candidates
            .iter()
            .map(|candidate| candidate.source_path.as_str())
            .collect();
        assert_eq!(paths, vec!["incoming/Album"]);
        assert_eq!(scan.stable_handled_skipped, 0);
    }

    #[test]
    fn stable_handled_skip_map_selects_only_terminal_uncommitted_states() {
        use melodee_domain::public_id::{PublicId, kind};
        use sqlx::types::Uuid;
        let state = |seen: Option<&str>, last_state: Option<&str>, last_job: Option<Uuid>| {
            crate::store::auto_ingest::AlbumState {
                source_path: String::new(),
                signature: "sig".to_owned(),
                seen_signature: seen.map(str::to_owned),
                last_job_state: last_state.map(str::to_owned),
                last_job_public_id: last_job.map(PublicId::<kind::Job>::from_uuid),
            }
        };
        let committed = PublicId::<kind::Job>::generate().as_uuid();
        let failed = PublicId::<kind::Job>::generate().as_uuid();
        let succeeded = PublicId::<kind::Job>::generate().as_uuid();
        let states: std::collections::BTreeMap<String, crate::store::auto_ingest::AlbumState> = [
            // Terminal, uncommitted and unchanged since the job: skipped.
            (
                "failed-uncommitted".to_owned(),
                state(Some("sig"), Some("failed"), Some(failed)),
            ),
            // Terminal but the directory changed afterwards: ADR-0051 keeps it
            // emittable so the quiescence gate can re-enqueue it once stable.
            (
                "failed-changed".to_owned(),
                state(Some("later"), Some("failed"), Some(failed)),
            ),
            (
                "failed-committed".to_owned(),
                state(Some("sig"), Some("failed"), Some(committed)),
            ),
            (
                "cancelled-uncommitted".to_owned(),
                state(Some("sig"), Some("cancelled"), Some(failed)),
            ),
            (
                "succeeded".to_owned(),
                state(Some("sig"), Some("succeeded"), Some(succeeded)),
            ),
            (
                "failed-no-seen".to_owned(),
                state(None, Some("failed"), Some(failed)),
            ),
            (
                "failed-no-job".to_owned(),
                state(Some("sig"), Some("failed"), None),
            ),
            (
                "running".to_owned(),
                state(Some("sig"), Some("running"), Some(failed)),
            ),
        ]
        .into_iter()
        .collect();
        let committed_jobs = std::collections::HashSet::from([committed]);
        let map = stable_handled_skip_map(&states, &committed_jobs);
        let mut keys: Vec<&str> = map.keys().map(String::as_str).collect();
        keys.sort_unstable();
        assert_eq!(keys, vec!["cancelled-uncommitted", "failed-uncommitted"]);
        assert_eq!(map["failed-uncommitted"], "sig");
    }

    /// Volume-root/inbound layout for reaper path-resolution tests.
    fn reaper_fixture(prefix: &str) -> std::path::PathBuf {
        let root = std::env::temp_dir().join(format!(
            "melodee-{prefix}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |duration| duration.as_nanos())
        ));
        std::fs::create_dir_all(root.join("volume")).expect("volume root");
        std::fs::create_dir_all(root.join("inbound")).expect("inbound");
        root
    }

    #[tokio::test]
    async fn reaper_resolves_review_source_paths_per_adr_0083() {
        let fixture = reaper_fixture("reaper-paths");
        let inbound = resolve_inbound_root(&fixture.join("volume")).expect("inbound root");
        // Directory-level review: an inbound-relative path that still exists.
        std::fs::create_dir_all(inbound.join("complete/Exists")).expect("dir");
        std::fs::write(inbound.join("complete/Exists/01.flac"), b"fixture").expect("file");
        // Track-level review: an absolute path that still exists.
        let absolute = fixture.join("absolute.flac");
        std::fs::write(&absolute, b"fixture").expect("file");
        // A regular file where a directory component is expected: the stat
        // fails with something other than NotFound, which must keep the review
        // open (ADR-0083-C02).
        std::fs::write(inbound.join("blocker"), b"fixture").expect("file");
        let gone_absolute = format!(
            "/nonexistent-melodee-reaper-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |duration| duration.as_nanos())
        );
        let candidates = vec![
            "complete/Exists/01.flac".to_owned(),
            "complete/Gone/01.flac".to_owned(),
            absolute.to_string_lossy().into_owned(),
            gone_absolute.clone(),
            "../escape".to_owned(),
            "blocker/nested/01.flac".to_owned(),
        ];
        let missing = find_missing_sources(&candidates, std::slice::from_ref(&inbound)).await;
        assert_eq!(
            missing,
            vec!["complete/Gone/01.flac".to_owned(), gone_absolute.clone()],
            "only unambiguous NotFound results may close a review"
        );

        // With no resolvable volume inbound root, relative candidates fail
        // closed: only the absolute NotFound candidate is missing.
        let missing = find_missing_sources(&candidates, &[]).await;
        assert_eq!(missing, vec![gone_absolute.clone()]);

        // A candidate existing under any one of several volume trees stays open.
        let second = reaper_fixture("reaper-paths-second");
        let second_inbound = resolve_inbound_root(&second.join("volume")).expect("second inbound");
        std::fs::create_dir_all(second_inbound.join("complete/Second")).expect("dir");
        std::fs::write(second_inbound.join("complete/Second/01.flac"), b"fixture").expect("file");
        let second_candidates = vec!["complete/Second/01.flac".to_owned()];
        let missing = find_missing_sources(
            &second_candidates,
            &[inbound.clone(), second_inbound.clone()],
        )
        .await;
        assert_eq!(
            missing,
            Vec::<String>::new(),
            "a source existing under any volume tree stays open"
        );

        let _ = std::fs::remove_dir_all(&fixture);
        let _ = std::fs::remove_dir_all(&second);
    }

    #[test]
    fn audio_count_mirrors_pipeline_discovery_rules() {
        let fixture = WatcherFixture::create();
        fixture.write("inbound/release/01.mp3", b"one");
        fixture.write("inbound/release/Disc 1/02.flac", b"two");
        fixture.write("inbound/release/03.dff", b"three");
        fixture.write("inbound/release/04.aiff", b"four");
        // ADR-0079: M4B is audiobook content and is not counted as release audio.
        fixture.write("inbound/release/05.m4b", b"five");
        fixture.write("inbound/release/06.wma", b"six");
        fixture.write("inbound/release/notes.txt", b"not audio");
        fixture.write("inbound/release/.hidden.mp3", b"hidden");
        fixture.write("inbound/release/Disc 1/.hidden.flac", b"hidden");
        #[cfg(unix)]
        std::os::unix::fs::symlink(
            fixture.root.join("inbound/release/01.mp3"),
            fixture.root.join("inbound/release/link.mp3"),
        )
        .expect("symlink");
        assert_eq!(
            auto_ingest_audio_count(&fixture.root.join("inbound/release")),
            Some(5),
            "hidden, symlinked and audiobook (.m4b) files never count as release audio"
        );
        assert_eq!(
            auto_ingest_audio_count(&fixture.root.join("inbound/release/Disc 1")),
            Some(1)
        );
        assert_eq!(
            auto_ingest_audio_count(&fixture.root.join("inbound/release/notes.txt")),
            None,
            "a non-directory root cannot be counted"
        );
    }

    #[test]
    fn audio_and_video_extension_sets_are_disjoint() {
        // VOB and the other video extensions must never be accepted as audio.
        // The two lists share the watcher and the janitor, so an accidental
        // overlap would turn a video-only drop into a release candidate.
        let audio = auto_ingest_audio_extensions();
        for video in auto_ingest_video_extensions() {
            assert!(
                !audio.contains(video),
                "{video} is a video extension and must not be accepted as audio"
            );
        }
        assert!(
            !audio.contains(&"vob"),
            "VOB is a video container, not source audio"
        );
    }

    #[test]
    fn completion_requires_every_discovered_audio_file() {
        assert!(auto_ingest_release_is_complete(Some(3), Some(3)));
        assert!(!auto_ingest_release_is_complete(Some(0), Some(0)));
        assert!(!auto_ingest_release_is_complete(Some(2), Some(3)));
        assert!(!auto_ingest_release_is_complete(Some(3), Some(2)));
        assert!(!auto_ingest_release_is_complete(None, Some(3)));
        assert!(!auto_ingest_release_is_complete(Some(3), None));
    }

    #[test]
    fn consuming_a_completed_release_clears_the_drop_directory() {
        let fixture = WatcherFixture::create();
        fixture.write("inbound/incoming/Artist - Album/01.mp3", b"one");
        fixture.write("inbound/incoming/Artist - Album/Extras/02.flac", b"two");
        let outcome = consume_drop_directory(
            &fixture.root.join("library"),
            "incoming",
            "incoming/Artist - Album",
            "job",
        )
        .expect("consume");
        assert!(
            !fixture
                .root
                .join("inbound/incoming/Artist - Album")
                .exists(),
            "the consumed release must leave the drop tree"
        );
        let consumed = fixture.root.join("inbound/incoming/.consumed");
        let left: Vec<std::ffi::OsString> = std::fs::read_dir(&consumed)
            .expect("consumed area")
            .map(|entry| entry.expect("entry").file_name())
            .collect();
        assert!(
            outcome.ancestors.is_empty(),
            "a flat release has no release ancestors above the drop root"
        );
        match outcome.consumption {
            DropConsumption::Removed => assert!(left.is_empty(), "{left:?}"),
            DropConsumption::Deferred => {
                assert_eq!(left.len(), 1);
                assert!(left[0].to_string_lossy().contains("Artist - Album"));
            }
        }
    }

    #[test]
    fn consuming_a_nested_release_prunes_empty_ancestors_but_not_the_drop_root() {
        let fixture = WatcherFixture::create();
        fixture.write("inbound/incoming/Group/Album/Disc 1/01.mp3", b"one");
        consume_drop_directory(
            &fixture.root.join("library"),
            "incoming",
            "incoming/Group/Album",
            "job",
        )
        .expect("consume");
        assert!(
            !fixture.root.join("inbound/incoming/Group").exists(),
            "empty release-group directories are removed after consumption"
        );
        assert!(
            fixture.root.join("inbound/incoming").is_dir(),
            "the drop root itself is never removed"
        );
    }

    #[test]
    fn consuming_a_nested_release_keeps_a_non_empty_sibling_ancestor() {
        let fixture = WatcherFixture::create();
        fixture.write("inbound/incoming/Group/Album/01.mp3", b"one");
        fixture.write("inbound/incoming/Group/Sibling/02.mp3", b"two");
        consume_drop_directory(
            &fixture.root.join("library"),
            "incoming",
            "incoming/Group/Album",
            "job",
        )
        .expect("consume");
        assert!(!fixture.root.join("inbound/incoming/Group/Album").exists());
        assert!(
            fixture
                .root
                .join("inbound/incoming/Group/Sibling/02.mp3")
                .is_file(),
            "a pending sibling keeps its parent directory"
        );
    }

    #[test]
    fn permission_failures_have_an_actionable_reason() {
        assert_eq!(
            consume_reason(&std::io::Error::from(std::io::ErrorKind::PermissionDenied)),
            "job.source.permission"
        );
        assert_eq!(
            consume_reason(&std::io::Error::from(std::io::ErrorKind::NotFound)),
            "job.source.consume"
        );
    }

    #[test]
    fn the_drop_root_is_never_consumed() {
        let fixture = WatcherFixture::create();
        fixture.write("inbound/incoming/01.mp3", b"one");
        assert_eq!(
            consume_drop_directory(&fixture.root.join("library"), "incoming", "incoming", "job")
                .unwrap_err(),
            "job.source.unsafe",
            "other pending releases may live directly in the drop root"
        );
        assert!(fixture.root.join("inbound/incoming/01.mp3").exists());
    }

    #[test]
    fn only_drop_descendants_can_be_consumed() {
        let fixture = WatcherFixture::create();
        fixture.write("inbound/fixtures/Album/01.mp3", b"one");
        for source in ["fixtures/Album", "incoming", "incoming/../fixtures/Album"] {
            assert_eq!(
                consume_drop_directory(&fixture.root.join("library"), "incoming", source, "job")
                    .unwrap_err(),
                "job.source.unsafe",
                "{source}"
            );
        }
        assert!(fixture.root.join("inbound/fixtures/Album/01.mp3").exists());
    }

    #[cfg(unix)]
    #[test]
    fn a_symlinked_consumed_area_is_never_followed() {
        let fixture = WatcherFixture::create();
        fixture.write("inbound/incoming/Artist - Album/01.mp3", b"one");
        fixture.write("outside/keep.mp3", b"do not delete");
        std::os::unix::fs::symlink(
            fixture.root.join("outside"),
            fixture.root.join("inbound/incoming/.consumed"),
        )
        .expect("symlink");
        assert_eq!(
            consume_drop_directory(
                &fixture.root.join("library"),
                "incoming",
                "incoming/Artist - Album",
                "job"
            )
            .unwrap_err(),
            "job.source.unsafe",
            "the consumed area must be a real directory owned by the watcher"
        );
        assert!(
            fixture
                .root
                .join("inbound/incoming/Artist - Album/01.mp3")
                .exists()
        );
        assert_eq!(
            purge_consumed_drop(&fixture.root.join("library"), "incoming"),
            0,
            "a symlinked consumed area is not a purge target"
        );
        assert!(
            fixture.root.join("outside/keep.mp3").exists(),
            "purge must never delete outside the drop tree"
        );
    }

    #[test]
    fn scan_creates_a_missing_drop_directory_but_refuses_symlinks() {
        let fixture = WatcherFixture::create();
        let candidates =
            scan_auto_ingest_drop(&fixture.root.join("library"), "incoming").expect("empty scan");
        assert!(
            candidates.is_empty(),
            "empty drop directory yields no candidates"
        );
        assert!(fixture.root.join("inbound/incoming").is_dir());
        #[cfg(unix)]
        {
            let _ = std::fs::remove_dir_all(fixture.root.join("inbound/incoming"));
            std::os::unix::fs::symlink(
                fixture.root.join("inbound"),
                fixture.root.join("inbound/incoming"),
            )
            .expect("symlink");
            assert_eq!(
                scan_auto_ingest_drop(&fixture.root.join("library"), "incoming").unwrap_err(),
                "job.source.unsafe"
            );
        }
    }
}
