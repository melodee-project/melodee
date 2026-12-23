//! Inbound drop manager: coordinates focused scanner, consumer, state-policy and
//! operator-action components (ADR-0094). It contains orchestration and audit
//! glue only; parsing and filesystem policy live in the components.

use crate::ingest::inbound::consume::{
    DropConsumption, consume_drop_directory, purge_consumed_drop,
};
use crate::ingest::inbound::scan::AUTO_INGEST_CHILD_PRIORITY;
use crate::ingest::inbound::scan::{
    auto_ingest_cover_roots, auto_ingest_current_year, auto_ingest_release_is_complete,
    scan_auto_ingest_drop_with_purge,
};
use crate::ingest::inbound::state::{effective_state, ignored_paths, stable_handled_skip_map};
use crate::job_handlers::safe_inbound_relative;
use crate::jobs_runtime::{HandlerOutcome, JobContext};
use crate::store::auto_ingest::AlbumState;
use melodee_domain::reporting::Timestamp;

/// Coordinates one bounded inbound watcher scan (ADR-0004, ADR-0094).
#[derive(Debug, Clone)]
pub struct InboundDropManager {
    delete_videos: bool,
    purge_extensions: std::collections::BTreeSet<String>,
}

impl Default for InboundDropManager {
    fn default() -> Self {
        Self::new()
    }
}

impl InboundDropManager {
    /// Build the manager with the documented video-deletion default.
    #[must_use]
    pub fn new() -> Self {
        Self {
            delete_videos: true,
            purge_extensions: std::collections::BTreeSet::new(),
        }
    }

    /// Configure the inbound video-deletion policy.
    #[must_use]
    pub fn with_delete_videos(mut self, delete_videos: bool) -> Self {
        self.delete_videos = delete_videos;
        self
    }

    /// Configure file extensions to immediately purge from inbound drops.
    #[must_use]
    pub fn with_purge_extensions(
        mut self,
        purge_extensions: std::collections::BTreeSet<String>,
    ) -> Self {
        self.purge_extensions = purge_extensions;
        self
    }

    /// Run one bounded inbound watcher scan and enqueue/consume as required.
    #[allow(clippy::too_many_lines)] // orchestration: watcher resolution, scan fan-out, consume, audit
    pub async fn handle(&self, context: &JobContext) -> HandlerOutcome {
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
        let purge_extensions = match crate::store::operations::get_runtime_setting(
            context.pool(),
            crate::config::ENV_AUTO_INGEST_PURGE_EXTENSIONS,
        )
        .await
        {
            Ok(Some(raw)) => crate::config::parse_purge_extensions_str(&raw)
                .unwrap_or_else(|_| self.purge_extensions.clone()),
            _ => self.purge_extensions.clone(),
        };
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
        let states: std::collections::BTreeMap<String, AlbumState> = states
            .into_iter()
            .map(|state| (state.source_path.clone(), state))
            .collect();
        let ignored = ignored_paths(&states);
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
        let ignored_owned = ignored;
        let scan = context
            .run_blocking(move || {
                scan_auto_ingest_drop_with_purge(
                    std::path::Path::new(&mount_path),
                    &drop_owned,
                    delete_videos,
                    &purge_extensions,
                    &stable_handled,
                    &ignored_owned,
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
        let mut ignored_skipped = 0_usize;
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
            if let Some(raw_state) = states.get(&candidate.source_path) {
                if raw_state.is_ignored() {
                    ignored_skipped += 1;
                    continue;
                }
                let Some(state) = effective_state(Some(raw_state)) else {
                    // Stale policy revision: clear the accepted job and observe
                    // against current extraction so the next scan enqueues it
                    // (ADR-0094).
                    if let Err(error) = crate::store::auto_ingest::reset_stale_album_state(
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
                };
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
                     videoDeleteReason={} emptyDirsRemoved={} rootAudioFilesIgnored={} \
                     stableHandledSkipped={} ignoredSkipped={} ignoredRootFiles={} residueDirs={} excludedSkipped={}",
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
                    scan.stable_handled_skipped,
                    ignored_skipped,
                    scan.ignored_root_files,
                    scan.residue_dirs,
                    scan.excluded_skipped,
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
            || scan.purge_files_deleted > 0
            || scan.video_only_skipped > 0
            || scan.video_delete_failures > 0
            || scan.empty_dirs_removed > 0
            || scan.root_audio_files_ignored > 0
            || ignored_skipped > 0
            || scan.ignored_root_files > 0
            || scan.residue_dirs > 0
            || scan.excluded_skipped > 0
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
                purgeFilesDeleted = scan.purge_files_deleted,
                videoOnlySkipped = scan.video_only_skipped,
                videoDeleteFailed = scan.video_delete_failures,
                videoDeleteReason = scan.first_video_delete_failure.unwrap_or("none"),
                emptyDirsRemoved = scan.empty_dirs_removed,
                rootAudioFilesIgnored = scan.root_audio_files_ignored,
                stableHandledSkipped = scan.stable_handled_skipped,
                ignoredSkipped = ignored_skipped,
                ignoredRootFiles = scan.ignored_root_files,
                residueDirs = scan.residue_dirs,
                excludedSkipped = scan.excluded_skipped,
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
