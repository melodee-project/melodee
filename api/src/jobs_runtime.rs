//! In-process job execution (S2-05).
//!
//! The runner claims at most one durable job, executes a registered handler with a
//! bounded timeout and lease heartbeat, checks cancellation at each heartbeat, and
//! records the outcome through the epoch-fenced job store. It is deliberately a
//! library boundary: the binary decides which handlers to register.
//!
//! Safety boundaries:
//! * genuinely blocking handler work runs on the blocking pool and receives a
//!   [`crate::cancel::CancellationToken`]; subprocesses poll it, so cancellation and
//!   process shutdown can kill and reap them while the async task keeps
//!   heartbeating. A blocked filesystem syscall or a spawn-blocking task cannot be
//!   force-cancelled; publication remains staged/atomic and the lease is retried.
//! * a lease heartbeat failure stops the runner from committing; the handler is
//!   dropped, and any already-committed business effect remains fenced/idempotent.

use std::sync::Arc;
use std::time::Duration;

use melodee_domain::jobs::{FailureClass, JobId, JobKind};
use melodee_domain::public_id::{PublicId, kind};
use melodee_domain::reporting::{AttemptId, Timestamp};
use sqlx::PgPool;
use tokio::task::JoinSet;

use crate::cancel::CancellationToken;
use crate::store::operations;
use crate::store::{StoreError, jobs};

/// What a handler decided.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HandlerOutcome {
    /// Work completed successfully.
    Succeeded,
    /// A transient failure; retry while attempts remain.
    TransientFailure(String),
    /// A permanent failure; do not retry blindly.
    PermanentFailure(String),
    /// The handler observed cancellation at a safe boundary.
    Cancelled,
}

/// Context passed to one handler execution.
#[derive(Debug)]
pub struct JobContext {
    /// Internal job key (for progress and leases).
    pub internal_id: i64,
    /// Public job identity.
    pub job: JobId,
    /// Reporting attempt identity for this claim. Stable for the execution that
    /// owns [`JobContext::owner_epoch`], and distinct from every retry.
    pub attempt: AttemptId,
    /// Job kind.
    pub kind: JobKind,
    /// Configured batch bound.
    pub batch_size: i32,
    /// Owner label.
    pub owner: String,
    /// Claimed owner epoch.
    pub owner_epoch: i64,
    /// Shared cancellation flag updated by the heartbeat and read by blocking work.
    cancel: CancellationToken,
    pool: PgPool,
}

impl JobContext {
    /// The database pool for the handler.
    #[must_use]
    pub fn pool(&self) -> &PgPool {
        &self.pool
    }

    /// Whether cancellation was requested by an administrator.
    #[must_use]
    pub fn is_cancelled(&self) -> bool {
        self.cancel.is_cancelled()
    }

    /// A cloneable token for blocking work started by this handler.
    ///
    /// Blocking filesystem, hashing or media work must run through
    /// [`JobContext::run_blocking`] or `tokio::task::spawn_blocking`; passing this
    /// token lets a subprocess loop observe cancellation while the async task
    /// keeps heartbeating the lease.
    #[must_use]
    pub fn cancel_token(&self) -> CancellationToken {
        self.cancel.clone()
    }

    /// Run one genuinely blocking closure on the blocking pool.
    ///
    /// The async task remains free to extend the lease and observe cancellation
    /// while the closure runs.
    ///
    /// # Errors
    /// Returns the join error when the blocking task panics or is cancelled.
    pub async fn run_blocking<T, F>(&self, work: F) -> Result<T, tokio::task::JoinError>
    where
        F: FnOnce() -> T + Send + 'static,
        T: Send + 'static,
    {
        tokio::task::spawn_blocking(work).await
    }

    /// Update the transient progress snapshot.
    ///
    /// # Errors
    /// Returns [`StoreError`] for database failure.
    pub async fn progress(
        &self,
        stage: &str,
        percent: Option<u8>,
        bytes_processed: Option<u64>,
    ) -> Result<(), StoreError> {
        operations::update_progress_fenced(
            &self.pool,
            self.job,
            stage,
            percent,
            bytes_processed,
            &self.owner,
            jobs::AttemptFence::new(self.internal_id, self.owner_epoch),
        )
        .await
    }

    /// Record an audit row fenced to this claimed attempt.
    ///
    /// A replaced attempt cannot append externally visible audit evidence. The
    /// insert and the epoch verification share one transaction.
    ///
    /// # Errors
    /// Returns [`StoreError::StaleAttempt`] when a retry owns the job.
    pub async fn audit(&self, action: &str, target: &str, detail: &str) -> Result<(), StoreError> {
        operations::record_audit_fenced(
            &self.pool,
            "worker",
            action,
            target,
            detail,
            jobs::AttemptFence::new(self.internal_id, self.owner_epoch),
        )
        .await
    }
}

/// A registered job handler.
pub trait JobHandler {
    /// Execute one claimed job.
    fn handle(
        &self,
        context: &JobContext,
    ) -> impl std::future::Future<Output = HandlerOutcome> + Send;
}

/// Result of one execution attempt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunReport {
    /// Job identity.
    pub job: JobId,
    /// Final/recorded state (`succeeded`, `queued`, `failed`, `cancelled`).
    pub state: &'static str,
    /// Claimed epoch.
    pub owner_epoch: i64,
    /// Whether this attempt ended in a terminal (`failed`) state.
    pub terminal_failure: bool,
}

/// Claim and execute one job, or return `None` when none is admissible.
///
/// # Errors
/// Returns [`StoreError`] for database failure or when the lease was lost during
/// execution.
#[allow(clippy::too_many_lines)] // one claim/execute/record boundary, kept visible
pub async fn run_once<H: JobHandler + Sync>(
    pool: &PgPool,
    owner: &str,
    handler: &H,
    now: Timestamp,
    lease_ms: u64,
) -> Result<Option<RunReport>, StoreError> {
    run_once_matching(pool, owner, handler, now, lease_ms, None, None).await
}

/// Claim and execute one job of a specific kind.
///
/// # Errors
/// Same as [`run_once`].
pub async fn run_once_kind<H: JobHandler + Sync>(
    pool: &PgPool,
    owner: &str,
    handler: &H,
    now: Timestamp,
    lease_ms: u64,
    kind: JobKind,
) -> Result<Option<RunReport>, StoreError> {
    run_once_matching(pool, owner, handler, now, lease_ms, Some(kind), None).await
}

/// Claim and execute one job, also stopping cooperatively on process shutdown.
///
/// # Errors
/// Same as [`run_once`].
pub async fn run_once_with_shutdown<H: JobHandler + Sync>(
    pool: &PgPool,
    owner: &str,
    handler: &H,
    now: Timestamp,
    lease_ms: u64,
    shutdown: &CancellationToken,
) -> Result<Option<RunReport>, StoreError> {
    run_once_matching(pool, owner, handler, now, lease_ms, None, Some(shutdown)).await
}

/// Claim and execute one job of a kind, also stopping cooperatively on shutdown.
///
/// # Errors
/// Same as [`run_once_kind`].
pub async fn run_once_kind_with_shutdown<H: JobHandler + Sync>(
    pool: &PgPool,
    owner: &str,
    handler: &H,
    now: Timestamp,
    lease_ms: u64,
    kind: JobKind,
    shutdown: &CancellationToken,
) -> Result<Option<RunReport>, StoreError> {
    run_once_matching(
        pool,
        owner,
        handler,
        now,
        lease_ms,
        Some(kind),
        Some(shutdown),
    )
    .await
}

#[allow(clippy::too_many_lines)] // claim/execute/record boundary kept visible
async fn run_once_matching<H: JobHandler + Sync>(
    pool: &PgPool,
    owner: &str,
    handler: &H,
    now: Timestamp,
    lease_ms: u64,
    kind: Option<JobKind>,
    shutdown: Option<&CancellationToken>,
) -> Result<Option<RunReport>, StoreError> {
    jobs::expire_leases(pool, now).await?;
    let claimed = match kind {
        Some(kind) => jobs::claim_next_kind(pool, owner, now, lease_ms, kind).await?,
        None => jobs::claim_next(pool, owner, now, lease_ms).await?,
    };
    let Some(claimed) = claimed else {
        return Ok(None);
    };
    let started_at = std::time::Instant::now();
    let controls = operations::job_controls(pool).await?;
    let control = controls
        .iter()
        .find(|control| control.kind == claimed.kind.as_str());
    let timeout_ms = control
        .map_or(600_000, |control| {
            u64::try_from(control.timeout_ms).unwrap_or(600_000)
        })
        .max(1);
    let batch_size = control.map_or(1, |control| control.batch_size);
    let context = Arc::new(JobContext {
        internal_id: claimed.id,
        job: claimed.public_id,
        attempt: AttemptId::from_public(PublicId::<kind::Attempt>::from_uuid(
            claimed.attempt_public_id,
        )),
        kind: claimed.kind,
        batch_size,
        owner: owner.to_owned(),
        owner_epoch: claimed.owner_epoch,
        cancel: CancellationToken::new(),
        pool: pool.clone(),
    });
    tracing::info!(
        job = %context.job.public_id().to_hyphenated(),
        kind = context.kind.as_str(),
        attempt = %context.attempt,
        owner,
        lease_ms,
        timeout_ms,
        "job claimed"
    );

    // A cancelled handler is asked to stop and then given a bounded window to
    // unwind. Dropping the future alone is not proof that blocking work or a
    // subprocess stopped, so the token is always raised before this window.
    let grace = Duration::from_millis((lease_ms / 2).clamp(100, 5_000));
    let heartbeat = Duration::from_millis((lease_ms / 4).clamp(10, 1_000));
    // Lease renewal must never share a task with the handler. The handler owns
    // database transactions that lock its own job row; waiting for that row lock
    // on the handler-polling task would stop the very future that must commit and
    // release it. A dedicated heartbeat task renews the lease, reports ownership
    // loss over a channel, and bounds every renewal attempt so a lock wait cannot
    // silently expire the lease.
    let heartbeat_budget = Duration::from_millis((lease_ms / 2).clamp(50, 5_000));
    let (heartbeat_tx, mut heartbeat_rx) = tokio::sync::mpsc::channel(4);
    let heartbeat_task = tokio::spawn(heartbeat_loop(
        pool.clone(),
        claimed.id,
        claimed.owner_epoch,
        lease_ms,
        heartbeat,
        heartbeat_budget,
        context.cancel.clone(),
        heartbeat_tx,
    ));
    let mut handler_future = Box::pin(handler.handle(&context));
    let mut outcome: Option<HandlerOutcome> = None;
    let mut timed_out = false;
    let mut shutdown_requested = false;
    let mut lease_error: Option<StoreError> = None;
    let deadline = tokio::time::sleep(Duration::from_millis(timeout_ms));
    tokio::pin!(deadline);
    loop {
        tokio::select! {
            result = &mut handler_future => {
                outcome = Some(result);
                break;
            }
            () = &mut deadline => {
                // Cancellation is cooperative: signal blocking/subprocess work
                // instead of dropping the await and pretending it stopped.
                context.cancel.cancel();
                timed_out = true;
                break;
            }
            () = wait_for_shutdown(shutdown) => {
                // Stop cooperative work promptly during process shutdown. Any
                // blocking publication already in flight is staged and atomic;
                // the stale lease is fenced or retried after restart.
                context.cancel.cancel();
                shutdown_requested = true;
                break;
            }
            event = heartbeat_rx.recv() => {
                match event {
                    Some(HeartbeatEvent::LeaseLost(error)) => {
                        // Lost ownership: stop the handler before a retry can
                        // claim the same work, and refuse to record any outcome.
                        context.cancel.cancel();
                        lease_error = Some(error);
                        break;
                    }
                    Some(HeartbeatEvent::CancelRequested) => {
                        context.cancel.cancel();
                    }
                    None => {
                        // The renewal task is gone without a lease verdict. Treat
                        // that as lost ownership rather than run unbounded.
                        context.cancel.cancel();
                        lease_error = Some(StoreError::InvalidState {
                            entity: "job",
                            state: "heartbeat_stopped".to_owned(),
                        });
                        break;
                    }
                }
            }
        }
    }

    if let Some(error) = lease_error {
        // Bounded join boundary: cooperative handlers observe the token; the
        // durable epoch already fences further catalog/reservation effects.
        heartbeat_task.abort();
        let _ = tokio::time::timeout(grace, &mut handler_future).await;
        let _ = heartbeat_task.await;
        tracing::error!(
            job = %context.job.public_id().to_hyphenated(),
            kind = context.kind.as_str(),
            attempt = %context.attempt,
            owner,
            reason = error.reason_code(),
            elapsed_ms = u64::try_from(started_at.elapsed().as_millis()).unwrap_or(u64::MAX),
            "job lease lost; no outcome recorded"
        );
        return Err(error);
    }
    if timed_out || shutdown_requested {
        // The handler gets a bounded window to finish. A successful completion
        // inside that window is authoritative: overwriting it with a synthetic
        // timeout/cancellation would both lose real committed work and report a
        // false state. A non-success result still follows timeout semantics. The
        // heartbeat keeps running during this window so a real commit is not lost
        // because the lease was allowed to expire.
        if let Ok(HandlerOutcome::Succeeded) =
            tokio::time::timeout(grace, &mut handler_future).await
        {
            outcome = Some(HandlerOutcome::Succeeded);
            timed_out = false;
            shutdown_requested = false;
        }
    }
    heartbeat_task.abort();
    let _ = heartbeat_task.await;

    let outcome = if timed_out {
        HandlerOutcome::TransientFailure("job.timeout".to_owned())
    } else if shutdown_requested {
        HandlerOutcome::Cancelled
    } else {
        outcome.unwrap_or(HandlerOutcome::TransientFailure(
            "job.no_handler_outcome".to_owned(),
        ))
    };
    let outcome_reason: Option<String> = match &outcome {
        HandlerOutcome::TransientFailure(reason) | HandlerOutcome::PermanentFailure(reason) => {
            Some(reason.clone())
        }
        HandlerOutcome::Cancelled => Some("operator_cancelled".to_owned()),
        HandlerOutcome::Succeeded => None,
    };
    let mut terminal_failure = false;
    let final_state = if context.is_cancelled() && outcome == HandlerOutcome::Succeeded {
        // The handler crossed a safe completion boundary before observing the
        // request. Record completion, not a false cancellation.
        jobs::complete(
            pool,
            claimed.id,
            claimed.owner_epoch,
            "succeeded",
            None,
            Some("cancel_requested_deferred"),
        )
        .await?;
        "succeeded_deferred_cancellation"
    } else {
        match outcome {
            HandlerOutcome::Succeeded => {
                jobs::complete(
                    pool,
                    claimed.id,
                    claimed.owner_epoch,
                    "succeeded",
                    None,
                    None,
                )
                .await?;
                "succeeded"
            }
            HandlerOutcome::Cancelled => {
                jobs::complete(
                    pool,
                    claimed.id,
                    claimed.owner_epoch,
                    "cancelled",
                    None,
                    Some("operator_cancelled"),
                )
                .await?;
                "cancelled"
            }
            HandlerOutcome::TransientFailure(reason) => {
                let outcome = jobs::fail_attempt(
                    pool,
                    claimed.id,
                    claimed.owner_epoch,
                    FailureClass::Transient,
                    &reason,
                    Timestamp::from_millis(system_now_ms()),
                )
                .await?;
                match outcome {
                    jobs::FailureOutcome::RetryScheduled => "retry_scheduled",
                    jobs::FailureOutcome::PermanentlyFailed => {
                        terminal_failure = true;
                        "failed"
                    }
                    jobs::FailureOutcome::Fenced => "fenced",
                }
            }
            HandlerOutcome::PermanentFailure(reason) => {
                let outcome = jobs::fail_attempt(
                    pool,
                    claimed.id,
                    claimed.owner_epoch,
                    FailureClass::Permanent,
                    &reason,
                    Timestamp::from_millis(system_now_ms()),
                )
                .await?;
                match outcome {
                    jobs::FailureOutcome::PermanentlyFailed => {
                        terminal_failure = true;
                        "failed"
                    }
                    jobs::FailureOutcome::RetryScheduled => "retry_scheduled",
                    jobs::FailureOutcome::Fenced => "fenced",
                }
            }
        }
    };
    let final_reason = if final_state == "succeeded_deferred_cancellation" {
        Some("cancel_requested_deferred")
    } else {
        outcome_reason.as_deref()
    };
    let elapsed_ms = u64::try_from(started_at.elapsed().as_millis()).unwrap_or(u64::MAX);
    let job = claimed.public_id.public_id().to_hyphenated();
    let kind = claimed.kind.as_str();
    let reason = final_reason.unwrap_or("none");
    match final_state {
        "succeeded" | "succeeded_deferred_cancellation" => tracing::info!(
            job = %job,
            kind,
            attempt = %context.attempt,
            owner,
            state = final_state,
            reason,
            terminal_failure,
            elapsed_ms,
            "job finished"
        ),
        "failed" => tracing::error!(
            job = %job,
            kind,
            attempt = %context.attempt,
            owner,
            state = final_state,
            reason,
            terminal_failure,
            elapsed_ms,
            "job finished"
        ),
        _ => tracing::warn!(
            job = %job,
            kind,
            attempt = %context.attempt,
            owner,
            state = final_state,
            reason,
            terminal_failure,
            elapsed_ms,
            "job finished"
        ),
    }
    if terminal_failure
        && let Err(error) = crate::notify::emit_job_failure(pool, claimed.public_id, "failed").await
    {
        // Notification delivery is operational telemetry: a queue failure must
        // not turn a durably recorded failure into a runner error, but it must
        // be visible to the operator.
        tracing::error!(
            job = %claimed.public_id.public_id().to_hyphenated(),
            reason = %error,
            "terminal job notification enqueue failed"
        );
    }
    Ok(Some(RunReport {
        job: claimed.public_id,
        state: final_state,
        owner_epoch: claimed.owner_epoch,
        terminal_failure,
    }))
}

/// Events reported by the dedicated lease-renewal task.
enum HeartbeatEvent {
    /// The attempt no longer owns the job lease.
    LeaseLost(StoreError),
    /// An administrator requested cancellation of the running job.
    CancelRequested,
}

/// Renew one claimed job's lease independently of the handler.
///
/// The handler frequently holds a transaction that locks its own job row (for
/// example the fenced catalog/membership commit or the terminal completion). If
/// lease renewal ran on the same task that polls the handler, waiting for that
/// row lock would stop the handler from ever committing and releasing it — a
/// self-deadlock. Running here means the handler keeps making progress; every
/// renewal attempt is bounded so a lock wait cannot hold a connection or silently
/// let the lease expire, and ownership is confirmed with a read (which is not
/// blocked by the handler's row lock) before a deferral is tolerated.
#[allow(clippy::too_many_arguments)] // one explicit lease-renewal boundary
async fn heartbeat_loop(
    pool: PgPool,
    job: i64,
    owner_epoch: i64,
    lease_ms: u64,
    interval: Duration,
    budget: Duration,
    cancel: CancellationToken,
    events: tokio::sync::mpsc::Sender<HeartbeatEvent>,
) {
    let mut ticker = tokio::time::interval(interval);
    ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    let mut cancellation_reported = false;
    loop {
        ticker.tick().await;
        let now = Timestamp::from_millis(system_now_ms());
        match tokio::time::timeout(
            budget,
            jobs::extend_lease(&pool, job, owner_epoch, lease_ms, now),
        )
        .await
        {
            Ok(Ok(true)) => {}
            Ok(Ok(false)) => {
                // The row did not change. Either this attempt already recorded
                // its own terminal state (the handler may complete its job before
                // returning) or a retry owns the job. A replacement always
                // increments the epoch, so same-claim terminal completion means
                // success, not lease loss.
                let terminal = matches!(
                    tokio::time::timeout(budget, jobs::claim_is_terminal(&pool, job, owner_epoch),)
                        .await,
                    Ok(Ok(true))
                );
                if !terminal {
                    let _ = events
                        .send(HeartbeatEvent::LeaseLost(StoreError::InvalidState {
                            entity: "job",
                            state: "lease_lost".to_owned(),
                        }))
                        .await;
                    return;
                }
                tracing::debug!(job, "job already terminal for this claim");
            }
            Ok(Err(error)) => {
                let _ = events.send(HeartbeatEvent::LeaseLost(error)).await;
                return;
            }
            Err(_) => {
                // The renewal UPDATE is waiting on a row lock held by this
                // attempt's own transaction. Do not declare loss: confirm durable
                // running ownership, or same-claim terminal completion, with
                // non-blocking reads and renew again next tick.
                let owned = matches!(
                    tokio::time::timeout(budget, jobs::owns_attempt(&pool, job, owner_epoch)).await,
                    Ok(Ok(true))
                );
                if owned {
                    tracing::warn!(
                        job,
                        "lease renewal deferred by a job-row lock; ownership retained"
                    );
                } else {
                    let terminal = matches!(
                        tokio::time::timeout(
                            budget,
                            jobs::claim_is_terminal(&pool, job, owner_epoch),
                        )
                        .await,
                        Ok(Ok(true))
                    );
                    if !terminal {
                        let _ = events
                            .send(HeartbeatEvent::LeaseLost(StoreError::InvalidState {
                                entity: "job",
                                state: "lease_lost".to_owned(),
                            }))
                            .await;
                        return;
                    }
                    tracing::debug!(job, "job already terminal for this claim");
                }
            }
        }
        if !cancellation_reported {
            match tokio::time::timeout(budget, jobs::cancellation_requested(&pool, job)).await {
                Ok(Ok(true)) => {
                    cancellation_reported = true;
                    cancel.cancel();
                    let _ = events.send(HeartbeatEvent::CancelRequested).await;
                }
                // A read that cannot complete is retried next tick; the bounded
                // renewal above already protects ownership.
                Ok(Ok(false)) | Err(_) => {}
                Ok(Err(error)) => {
                    let _ = events.send(HeartbeatEvent::LeaseLost(error)).await;
                    return;
                }
            }
        }
    }
}

/// Durable attempt ownership used to fence side effects from a stale execution.
///
/// A handler that outlives its lease (for example a blocking filesystem call on
/// a stalled mount) must not commit catalog or reporting effects after a retry
/// owns the same job. Callers check [`EffectFence::is_current`] at safe
/// boundaries immediately before a protected write. The window between the
/// check and the write is closed by the epoch-conditioned job completion
/// (`jobs::complete`/`jobs::fail_attempt`): a stale writer cannot mark the job
/// finished, and `commit_effect` is keyed to one operation/generation.
#[derive(Debug, Clone)]
pub struct EffectFence {
    pool: PgPool,
    job: i64,
    owner_epoch: i64,
}

impl EffectFence {
    /// Build a fence for one claimed job execution.
    #[must_use]
    pub fn new(pool: &PgPool, job: i64, owner_epoch: i64) -> Self {
        Self {
            pool: pool.clone(),
            job,
            owner_epoch,
        }
    }

    /// Whether this execution still owns the job lease.
    ///
    /// # Errors
    /// Returns [`StoreError`] for database failure.
    pub async fn is_current(&self) -> Result<bool, StoreError> {
        jobs::owns_attempt(&self.pool, self.job, self.owner_epoch).await
    }

    /// The durable `(job, owner_epoch)` pair for a transactional commit fence.
    #[must_use]
    pub fn attempt(&self) -> (i64, i64) {
        (self.job, self.owner_epoch)
    }
}

/// Runnable policy for the bounded worker supervisor.
#[derive(Debug, Clone, Copy)]
pub struct WorkerSettings {
    /// Lease duration requested on each claim and heartbeat.
    pub lease_ms: u64,
    /// Backoff when no job is admissible.
    pub idle_backoff: Duration,
    /// How often due schedules are coalesced and enqueued.
    pub scheduler_interval: Duration,
    /// Hard process-local ceiling on concurrent attempts, independent of the
    /// durable global limit. Keeps a large configured limit from exhausting the
    /// shared database pool and interactive capacity.
    pub max_slots: usize,
    /// Bounded drain window after shutdown.
    pub shutdown_grace: Duration,
}

impl Default for WorkerSettings {
    fn default() -> Self {
        Self {
            lease_ms: 60_000,
            idle_backoff: Duration::from_secs(2),
            scheduler_interval: Duration::from_secs(30),
            // The shared pool is 16 connections. Four attempts leave most of it
            // for HTTP, playback authorization and heartbeat traffic.
            max_slots: 4,
            shutdown_grace: Duration::from_secs(10),
        }
    }
}

/// Coalesce missed schedule intervals and enqueue one job per due schedule.
///
/// Idempotent for the same instant: occurrence identity and the schedule's
/// durable `next_run_at` prevent duplicate work. Also installs the reviewed
/// maintenance schedules once (a retired/deleted schedule is not recreated) and
/// installs one auto-ingest watcher per active storage volume, exactly once, so
/// a volume registered after boot starts being watched without a restart.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn scheduler_tick(
    pool: &PgPool,
    now: Timestamp,
    max_schedules: u32,
) -> Result<u64, StoreError> {
    operations::ensure_reference_schedules(pool, now).await?;
    crate::store::auto_ingest::ensure_volume_watchers(pool, now).await?;
    crate::store::auto_ingest::ensure_volume_janitors(pool, now).await?;
    operations::ensure_review_reconciler(pool, now).await?;
    operations::ensure_artwork_schedule(pool, now).await?;
    operations::enqueue_due_schedules(pool, now, max_schedules).await
}

/// Run the supervised worker: bounded concurrent attempts plus a periodic
/// scheduler tick, until `shutdown` is raised.
///
/// Concurrency is bounded by both the durable global limit (re-read at each
/// dispatch decision) and [`WorkerSettings::max_slots`]. Per-type and per-resource
/// ceilings are enforced inside the admission transaction, so two eligible jobs
/// overlap only when every durable ceiling permits it.
///
/// # Errors
/// Returns [`StoreError`] only for an unrecoverable dispatch failure; a single
/// failed attempt is logged and does not stop the supervisor.
#[allow(clippy::too_many_lines)] // one supervised worker loop with explicit shutdown branches
pub async fn run_worker<H>(
    pool: PgPool,
    owner: &str,
    handler: Arc<H>,
    shutdown: CancellationToken,
    settings: WorkerSettings,
) -> Result<(), StoreError>
where
    H: JobHandler + Send + Sync + 'static,
{
    let mut tasks: JoinSet<Result<Option<RunReport>, StoreError>> = JoinSet::new();
    let mut next_scheduler_tick = tokio::time::Instant::now();
    tracing::info!(
        owner,
        max_slots = settings.max_slots,
        lease_ms = settings.lease_ms,
        scheduler_interval_ms =
            u64::try_from(settings.scheduler_interval.as_millis()).unwrap_or(u64::MAX),
        idle_backoff_ms = u64::try_from(settings.idle_backoff.as_millis()).unwrap_or(u64::MAX),
        "worker supervisor starting"
    );
    loop {
        if shutdown.is_cancelled() {
            break;
        }
        if tokio::time::Instant::now() >= next_scheduler_tick {
            let now = Timestamp::from_millis(system_now_ms());
            match scheduler_tick(&pool, now, 16).await {
                Ok(0) => {}
                Ok(enqueued) => {
                    tracing::info!(enqueued, "scheduler enqueued due occurrences");
                }
                Err(error) => {
                    tracing::error!(reason = error.reason_code(), "scheduler tick failed");
                }
            }
            next_scheduler_tick = tokio::time::Instant::now() + settings.scheduler_interval;
        }
        let limits = match jobs::current_limits(&pool).await {
            Ok(limits) => limits,
            Err(error) => {
                tracing::error!(reason = error.reason_code(), "worker limit read failed");
                tokio::select! {
                    () = tokio::time::sleep(settings.idle_backoff) => {}
                    () = shutdown.cancelled() => {}
                }
                continue;
            }
        };
        let target = if limits.paused || limits.global <= 0 {
            0
        } else {
            usize::try_from(limits.global)
                .unwrap_or(settings.max_slots)
                .min(settings.max_slots)
        };
        // With no pending attempt there is nothing to join, so wait out the
        // idle backoff before claiming again. This is the only place a fully
        // idle worker probes for work.
        if tasks.is_empty() {
            tokio::select! {
                () = tokio::time::sleep(settings.idle_backoff) => {}
                () = shutdown.cancelled() => {}
            }
        }
        while tasks.len() < target && !shutdown.is_cancelled() {
            let pool = pool.clone();
            let owner = owner.to_owned();
            let handler = Arc::clone(&handler);
            let task_shutdown = shutdown.clone();
            let lease_ms = settings.lease_ms;
            tasks.spawn(async move {
                run_once_with_shutdown(
                    &pool,
                    &owner,
                    handler.as_ref(),
                    Timestamp::from_millis(system_now_ms()),
                    lease_ms,
                    &task_shutdown,
                )
                .await
            });
        }
        let mut found_work = false;
        if !tasks.is_empty() {
            tokio::select! {
                joined = tasks.join_next() => {
                    if let Some(joined) = joined {
                        match joined {
                            Ok(Ok(Some(_report))) => {
                                found_work = true;
                            }
                            Ok(Ok(None)) => {}
                            Ok(Err(error)) => {
                                tracing::error!(reason = error.reason_code(), "worker attempt failed");
                            }
                            Err(error) => {
                                tracing::error!(reason = %error, "worker task failed");
                            }
                        }
                    }
                }
                () = shutdown.cancelled() => {}
            }
        }
        // An attempt that found no admissible job releases its slot. Wait out the
        // backoff before refilling it: with a long-running attempt still in the
        // set, immediately refilling empty slots would spin on claim/limit
        // queries and burn a CPU core while the queue is empty.
        if !found_work && !shutdown.is_cancelled() {
            tokio::select! {
                () = tokio::time::sleep(settings.idle_backoff) => {}
                () = shutdown.cancelled() => {}
            }
        }
    }
    let _ = tokio::time::timeout(settings.shutdown_grace, async {
        while tasks.join_next().await.is_some() {}
    })
    .await;
    Ok(())
}

async fn wait_for_shutdown(shutdown: Option<&CancellationToken>) {
    match shutdown {
        Some(token) => token.cancelled().await,
        None => std::future::pending().await,
    }
}

fn system_now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |duration| {
            u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)
        })
}
