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

/// Bounded counters for actual ingestion work, used to prove that exact-byte
/// reuse skips redundant reads without weakening verification (DATA-11).
///
/// These are fixed-name counters only; no paths, digests or operation ids become
/// labels, so memory use cannot grow with input volume.
#[derive(Debug)]
pub struct WorkMetrics {
    discovery_operations: AtomicU64,
    tag_probes: AtomicU64,
    media_probes: AtomicU64,
    full_decodes: AtomicU64,
    fingerprint_operations: AtomicU64,
    hash_operations: AtomicU64,
    bytes_hashed: AtomicU64,
    existing_object_checks: AtomicU64,
    publications: AtomicU64,
    exact_reuse_decisions: AtomicU64,
    conflict_reviews: AtomicU64,
    decode_skips: AtomicU64,
}

impl WorkMetrics {
    /// An empty registry.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            discovery_operations: AtomicU64::new(0),
            tag_probes: AtomicU64::new(0),
            media_probes: AtomicU64::new(0),
            full_decodes: AtomicU64::new(0),
            fingerprint_operations: AtomicU64::new(0),
            hash_operations: AtomicU64::new(0),
            bytes_hashed: AtomicU64::new(0),
            existing_object_checks: AtomicU64::new(0),
            publications: AtomicU64::new(0),
            exact_reuse_decisions: AtomicU64::new(0),
            conflict_reviews: AtomicU64::new(0),
            decode_skips: AtomicU64::new(0),
        }
    }

    /// A consistent-enough snapshot.
    #[must_use]
    pub fn snapshot(&self) -> WorkSnapshot {
        let get = |counter: &AtomicU64| counter.load(Ordering::Relaxed);
        WorkSnapshot {
            discovery_operations: get(&self.discovery_operations),
            tag_probes: get(&self.tag_probes),
            media_probes: get(&self.media_probes),
            full_decodes: get(&self.full_decodes),
            fingerprint_operations: get(&self.fingerprint_operations),
            hash_operations: get(&self.hash_operations),
            bytes_hashed: get(&self.bytes_hashed),
            existing_object_checks: get(&self.existing_object_checks),
            publications: get(&self.publications),
            exact_reuse_decisions: get(&self.exact_reuse_decisions),
            conflict_reviews: get(&self.conflict_reviews),
            decode_skips: get(&self.decode_skips),
        }
    }

    /// Reset every counter. Intended for tests and explicit measurement windows.
    pub fn reset(&self) {
        for counter in [
            &self.discovery_operations,
            &self.tag_probes,
            &self.media_probes,
            &self.full_decodes,
            &self.fingerprint_operations,
            &self.hash_operations,
            &self.bytes_hashed,
            &self.existing_object_checks,
            &self.publications,
            &self.exact_reuse_decisions,
            &self.conflict_reviews,
            &self.decode_skips,
        ] {
            counter.store(0, Ordering::Relaxed);
        }
    }
}

impl WorkMetrics {
    fn bump(counter: &AtomicU64, value: u64) {
        counter.fetch_add(value, Ordering::Relaxed);
    }

    /// Record one discovery scan.
    pub fn record_discovery(&self) {
        Self::bump(&self.discovery_operations, 1);
    }

    /// Record one tag probe.
    pub fn record_tag_probe(&self) {
        Self::bump(&self.tag_probes, 1);
    }

    /// Record one `ffprobe` invocation and whether it also decoded.
    pub fn record_media_probe(&self, full_decode: bool) {
        Self::bump(&self.media_probes, 1);
        if full_decode {
            Self::bump(&self.full_decodes, 1);
        } else {
            Self::bump(&self.decode_skips, 1);
        }
    }

    /// Record one fingerprint capture.
    pub fn record_fingerprint(&self) {
        Self::bump(&self.fingerprint_operations, 1);
    }

    /// Record one content hash of `bytes` bytes.
    pub fn record_hash(&self, bytes: u64) {
        Self::bump(&self.hash_operations, 1);
        Self::bump(&self.bytes_hashed, bytes);
    }

    /// Record one existing-object verification during publication.
    pub fn record_existing_object_check(&self) {
        Self::bump(&self.existing_object_checks, 1);
    }

    /// Record one new physical publication.
    pub fn record_publication(&self) {
        Self::bump(&self.publications, 1);
    }

    /// Record one exact-byte Track/asset reuse.
    pub fn record_exact_reuse(&self) {
        Self::bump(&self.exact_reuse_decisions, 1);
    }

    /// Record one semantic conflict routed to review.
    pub fn record_conflict_review(&self) {
        Self::bump(&self.conflict_reviews, 1);
    }
}

impl Default for WorkMetrics {
    fn default() -> Self {
        Self::new()
    }
}

/// Immutable view of the work counters.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct WorkSnapshot {
    /// Discovery scans started.
    pub discovery_operations: u64,
    /// Per-file tag probes attempted.
    pub tag_probes: u64,
    /// `ffprobe` invocations.
    pub media_probes: u64,
    /// Full decode verifications.
    pub full_decodes: u64,
    /// Fingerprint captures.
    pub fingerprint_operations: u64,
    /// Content hash operations.
    pub hash_operations: u64,
    /// Bytes read for content hashing.
    pub bytes_hashed: u64,
    /// Existing-object digest verifications during publication.
    pub existing_object_checks: u64,
    /// New physical publications (reuse excluded).
    pub publications: u64,
    /// Exact-byte reuse decisions that skipped decode/publication.
    pub exact_reuse_decisions: u64,
    /// Exact-byte semantic conflicts routed to review.
    pub conflict_reviews: u64,
    /// Decode checks skipped because a trusted prior probe matched.
    pub decode_skips: u64,
}

/// The process-wide work registry.
pub static WORK: WorkMetrics = WorkMetrics::new();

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
