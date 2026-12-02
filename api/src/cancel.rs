//! Shared cooperative cancellation for bounded worker operations.
//!
//! A lease heartbeat runs on the job's async task. Any genuinely blocking call
//! made directly from the handler would stall that task, so the heartbeat could
//! not run and the handler could not observe cancellation. The token is the
//! small, cloneable signal passed into `spawn_blocking` closures and synchronous
//! subprocess loops so the async side stays free to heartbeat.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use tokio::sync::Notify;

/// A cloneable cancellation flag shared between an async owner and blocking work.
#[derive(Debug, Clone, Default)]
pub struct CancellationToken {
    cancelled: Arc<AtomicBool>,
    notify: Arc<Notify>,
}

impl CancellationToken {
    /// A fresh, uncancelled token.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Request cancellation. Idempotent.
    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::Release);
        // Wake current waiters and leave a permit for a waiter that registers
        // between the flag check and `notified()`.
        self.notify.notify_waiters();
        self.notify.notify_one();
    }

    /// Whether cancellation has been requested.
    #[must_use]
    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::Acquire)
    }

    /// Wait until cancellation is requested.
    ///
    /// Returns immediately when the token is already cancelled. The loop closes
    /// the small race where cancellation happens between the flag check and the
    /// waiter registration.
    pub async fn cancelled(&self) {
        loop {
            if self.is_cancelled() {
                return;
            }
            self.notify.notified().await;
        }
    }
}
