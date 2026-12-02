//! Bounded in-process ingestion metrics (S1-03).
//!
//! Stage latency and outcome counts are process-local counters with a fixed label
//! set: six stages and four outcomes. No operation id, provider string, filename or
//! other unbounded value can become a label, so memory use cannot grow with input
//! volume. These counters are for operational visibility and tests; they are never
//! persisted as per-request database telemetry (AGENTS.md reporting rules).
//!
//! This is not a metrics-server exporter and not a scale claim. A future exporter
//! reads [`IngestionMetrics::snapshot`] without changing the label contract.

use std::sync::atomic::{AtomicU64, Ordering};

/// Number of pipeline stages with counters.
pub const STAGE_COUNT: usize = 6;
/// Number of outcome classes per stage.
pub const OUTCOME_COUNT: usize = 4;

/// One observable ingestion stage.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Stage {
    /// Source discovery and readiness decision.
    Discover,
    /// Claim/admission of the durable job.
    Ready,
    /// Media inspection.
    Inspect,
    /// Identity and metadata resolution, including admission.
    Resolve,
    /// Asset preparation and publication.
    Publish,
    /// Effect/operation commit.
    Commit,
}

impl Stage {
    /// Every stage, in pipeline order.
    pub const ALL: [Self; STAGE_COUNT] = [
        Self::Discover,
        Self::Ready,
        Self::Inspect,
        Self::Resolve,
        Self::Publish,
        Self::Commit,
    ];

    /// Stable name for logs.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Discover => "discover",
            Self::Ready => "ready",
            Self::Inspect => "inspect",
            Self::Resolve => "resolve",
            Self::Publish => "publish",
            Self::Commit => "commit",
        }
    }

    fn index(self) -> usize {
        match self {
            Self::Discover => 0,
            Self::Ready => 1,
            Self::Inspect => 2,
            Self::Resolve => 3,
            Self::Publish => 4,
            Self::Commit => 5,
        }
    }
}

/// Outcome class for one stage observation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StageOutcome {
    /// The stage completed successfully.
    Succeeded,
    /// The stage produced work for human/editorial review.
    Review,
    /// The stage rejected the input for a stable reason.
    Rejected,
    /// The stage failed and remains retryable or blocked.
    Failed,
}

impl StageOutcome {
    /// Stable name for logs.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Succeeded => "succeeded",
            Self::Review => "review",
            Self::Rejected => "rejected",
            Self::Failed => "failed",
        }
    }

    fn index(self) -> usize {
        match self {
            Self::Succeeded => 0,
            Self::Review => 1,
            Self::Rejected => 2,
            Self::Failed => 3,
        }
    }
}

/// A read-only view of one stage's counters.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StageSnapshot {
    /// Stage name.
    pub stage: &'static str,
    /// Outcome counts, in [`StageOutcome`] order.
    pub outcomes: [u64; OUTCOME_COUNT],
    /// Number of timed observations for the stage.
    pub timed_samples: u64,
    /// Sum of timed observation durations.
    pub total_ms: u64,
    /// Longest observed duration.
    pub max_ms: u64,
}

impl StageSnapshot {
    /// Total observations across outcomes.
    #[must_use]
    pub fn observations(&self) -> u64 {
        self.outcomes
            .iter()
            .fold(0, |sum, value| sum.saturating_add(*value))
    }
}

/// Fixed-size ingestion metric registry.
#[derive(Debug)]
pub struct IngestionMetrics {
    outcomes: [[AtomicU64; OUTCOME_COUNT]; STAGE_COUNT],
    timed_samples: [AtomicU64; STAGE_COUNT],
    total_ms: [AtomicU64; STAGE_COUNT],
    max_ms: [AtomicU64; STAGE_COUNT],
}

impl IngestionMetrics {
    /// An empty registry.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            outcomes: [const { [const { AtomicU64::new(0) }; OUTCOME_COUNT] }; STAGE_COUNT],
            timed_samples: [const { AtomicU64::new(0) }; STAGE_COUNT],
            total_ms: [const { AtomicU64::new(0) }; STAGE_COUNT],
            max_ms: [const { AtomicU64::new(0) }; STAGE_COUNT],
        }
    }

    /// Record one observation.
    pub fn observe(&self, stage: Stage, outcome: StageOutcome, elapsed_ms: u64) {
        let index = stage.index();
        self.outcomes[index][outcome.index()].fetch_add(1, Ordering::Relaxed);
        self.timed_samples[index].fetch_add(1, Ordering::Relaxed);
        self.total_ms[index].fetch_add(elapsed_ms, Ordering::Relaxed);
        self.max_ms[index].fetch_max(elapsed_ms, Ordering::Relaxed);
    }

    /// Record an outcome without a timing sample.
    pub fn count(&self, stage: Stage, outcome: StageOutcome) {
        let index = stage.index();
        self.outcomes[index][outcome.index()].fetch_add(1, Ordering::Relaxed);
    }

    /// A consistent-enough operational snapshot.
    #[must_use]
    pub fn snapshot(&self) -> Vec<StageSnapshot> {
        Stage::ALL
            .into_iter()
            .map(|stage| {
                let index = stage.index();
                StageSnapshot {
                    stage: stage.as_str(),
                    outcomes: std::array::from_fn(|outcome| {
                        self.outcomes[index][outcome].load(Ordering::Relaxed)
                    }),
                    timed_samples: self.timed_samples[index].load(Ordering::Relaxed),
                    total_ms: self.total_ms[index].load(Ordering::Relaxed),
                    max_ms: self.max_ms[index].load(Ordering::Relaxed),
                }
            })
            .collect()
    }

    /// Clear every counter. Intended for tests and explicit admin resets.
    pub fn reset(&self) {
        for (index, outcomes) in self.outcomes.iter().enumerate() {
            for counter in outcomes {
                counter.store(0, Ordering::Relaxed);
            }
            self.timed_samples[index].store(0, Ordering::Relaxed);
            self.total_ms[index].store(0, Ordering::Relaxed);
            self.max_ms[index].store(0, Ordering::Relaxed);
        }
    }
}

impl Default for IngestionMetrics {
    fn default() -> Self {
        Self::new()
    }
}

/// The process-wide registry.
pub static INGESTION: IngestionMetrics = IngestionMetrics::new();

/// A running stage timer that records exactly one observation when finished.
#[derive(Debug)]
pub struct StageTimer {
    stage: Stage,
    started: std::time::Instant,
}

impl StageTimer {
    /// Start timing `stage`.
    #[must_use]
    pub fn start(stage: Stage) -> Self {
        Self {
            stage,
            started: std::time::Instant::now(),
        }
    }

    /// Finish the timer and record the outcome and elapsed milliseconds.
    pub fn finish(self, outcome: StageOutcome) {
        let elapsed_ms = u64::try_from(self.started.elapsed().as_millis()).unwrap_or(u64::MAX);
        INGESTION.observe(self.stage, outcome, elapsed_ms);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_are_bounded_and_outcomes_are_disjoint() {
        let mut names: Vec<&str> = Stage::ALL.iter().map(|stage| stage.as_str()).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), STAGE_COUNT);
        assert_ne!(
            StageOutcome::Succeeded.as_str(),
            StageOutcome::Failed.as_str()
        );
    }

    #[test]
    fn observations_accumulate_counts_and_timings() {
        let metrics = IngestionMetrics::new();
        metrics.observe(Stage::Inspect, StageOutcome::Succeeded, 12);
        metrics.observe(Stage::Inspect, StageOutcome::Succeeded, 30);
        metrics.observe(Stage::Inspect, StageOutcome::Failed, 8);
        metrics.count(Stage::Resolve, StageOutcome::Review);

        let snapshot = metrics.snapshot();
        let inspect = snapshot
            .iter()
            .find(|stage| stage.stage == "inspect")
            .expect("inspect stage");
        assert_eq!(inspect.outcomes, [2, 0, 0, 1]);
        assert_eq!(inspect.observations(), 3);
        assert_eq!(inspect.timed_samples, 3);
        assert_eq!(inspect.total_ms, 50);
        assert_eq!(inspect.max_ms, 30);

        let resolve = snapshot
            .iter()
            .find(|stage| stage.stage == "resolve")
            .expect("resolve stage");
        assert_eq!(resolve.outcomes, [0, 1, 0, 0]);
        assert_eq!(resolve.timed_samples, 0);

        metrics.reset();
        assert_eq!(
            metrics
                .snapshot()
                .iter()
                .map(StageSnapshot::observations)
                .sum::<u64>(),
            0
        );
    }

    #[test]
    fn concurrent_observations_are_counted_exactly() {
        let metrics = std::sync::Arc::new(IngestionMetrics::new());
        let handles: Vec<_> = (0..8)
            .map(|_| {
                let shared = std::sync::Arc::clone(&metrics);
                std::thread::spawn(move || {
                    for _ in 0..100 {
                        shared.observe(Stage::Publish, StageOutcome::Succeeded, 1);
                    }
                })
            })
            .collect();
        for handle in handles {
            handle.join().expect("worker");
        }
        let snapshot = metrics.snapshot();
        let publish = snapshot
            .iter()
            .find(|stage| stage.stage == "publish")
            .expect("publish stage");
        assert_eq!(publish.observations(), 800);
        assert_eq!(publish.total_ms, 800);
    }
}
