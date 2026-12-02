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
use melodee_domain::reporting::Timestamp;
use sqlx::PgPool;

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
        operations::update_progress(
            &self.pool,
            self.job,
            stage,
            percent,
            bytes_processed,
            &self.owner,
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
        kind: claimed.kind,
        batch_size,
        owner: owner.to_owned(),
        owner_epoch: claimed.owner_epoch,
        cancel: CancellationToken::new(),
        pool: pool.clone(),
    });

    let heartbeat = Duration::from_millis((lease_ms / 4).clamp(10, 1_000));
    let mut handler_future = Box::pin(handler.handle(&context));
    let mut outcome: Option<HandlerOutcome> = None;
    let mut timed_out = false;
    let mut shutdown_requested = false;
    let deadline = tokio::time::sleep(Duration::from_millis(timeout_ms));
    tokio::pin!(deadline);
    loop {
        tokio::select! {
            result = &mut handler_future => {
                outcome = Some(result);
                break;
            }
            () = &mut deadline => {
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
            () = tokio::time::sleep(heartbeat) => {
                let now = Timestamp::from_millis(system_now_ms());
                if !jobs::extend_lease(pool, claimed.id, claimed.owner_epoch, lease_ms, now).await? {
                    return Err(StoreError::InvalidState {
                        entity: "job",
                        state: "lease_lost".to_owned(),
                    });
                }
                if jobs::cancellation_requested(pool, claimed.id).await? {
                    context.cancel.cancel();
                }
            }
        }
    }

    let outcome = if timed_out {
        HandlerOutcome::TransientFailure("job.timeout".to_owned())
    } else if shutdown_requested {
        HandlerOutcome::Cancelled
    } else {
        outcome.unwrap_or(HandlerOutcome::TransientFailure(
            "job.no_handler_outcome".to_owned(),
        ))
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
