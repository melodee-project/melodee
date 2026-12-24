//! Durable job and resource contracts (S0-07 / V16, A41–A43).
//!
//! Pure model of the scheduler semantics that S1/S2 will persist and S6 will soak:
//!
//! * a logical job is claimed by one attempt at a time; every claim increments the
//!   job's owner epoch, and a result is accepted only from the current epoch;
//! * admission is atomic against the *effective* limits: global, per job type and
//!   each resource class, at the limit revision read at admission time;
//! * reducing limits, pausing or draining affects new admissions only; running
//!   work is never silently over-committed or killed;
//! * expired leases requeue a job while attempts remain, and fail it permanently
//!   otherwise — the physical subprocess/I/O work may outlive the lease, so the
//!   stale lease is fenced rather than trusted;
//! * a snapshot can be restored to prove restart reconstruction.

use crate::public_id::{PublicId, kind};
use crate::reporting::Timestamp;
use std::collections::{BTreeMap, BTreeSet};

/// A logical unit of work.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum JobKind {
    /// Discover/inspect/ingest inbound content.
    Ingest,
    /// Scan a reserved inbound drop directory and enqueue one bounded ingest
    /// job per new or changed Release directory.
    AutoIngest,
    /// Probe media facts.
    Probe,
    /// Normalize audio.
    Normalize,
    /// Reconcile metadata/memberships.
    Reconcile,
    /// Publish stored objects.
    Publish,
    /// Import historical user state.
    ImportState,
    /// Reassess quality.
    Reassess,
    /// Reclaim or clean up.
    Cleanup,
    /// Recompute bounded report rollups.
    Report,
    /// Reclaim processed residue from a reserved inbound drop directory
    /// (ADR-0067): classify every drop directory and, in enforce mode, delete
    /// only what a processing receipt or the catalog ledger verifies.
    DropJanitor,
    /// Re-evaluate sources that still carry an open review against the current
    /// ingestion code (ADR-0089): re-enqueue ingestion for a bounded batch of
    /// open review sources under change detection and backoff, so extractor
    /// improvements and operator media edits heal the case without a release.
    ReviewReconcile,
    /// Execute one durable artwork-discovery batch or one nightly due check
    /// (ADR-0100). The handler owns provider requests and conditional artwork
    /// publication; the job is only the durable admission and lease boundary.
    ArtworkSearch,
    /// Download and atomically import a `MetaBrainz` full-export + Cover Art
    /// Archive snapshot into the optional separate `MusicBrainz` PostgreSQL
    /// mirror database (ADR-0104).
    MusicbrainzSync,
    /// Fetch, parse and stage one Curation import (ADR-0106, ADR-0107).
    CurationImport,
    /// Coalesced reconciliation of Curation references, collection state and
    /// score generations after catalog or Curation changes (ADR-0106).
    CurationReconcile,
    /// Scheduled conditional check for changed public Curation sources
    /// (ADR-0107).
    CurationRefreshCheck,
}

impl JobKind {
    /// Every kind, for limit defaults and parity tests.
    pub const ALL: [Self; 17] = [
        Self::Ingest,
        Self::AutoIngest,
        Self::Probe,
        Self::Normalize,
        Self::Reconcile,
        Self::Publish,
        Self::ImportState,
        Self::Reassess,
        Self::Cleanup,
        Self::Report,
        Self::DropJanitor,
        Self::ReviewReconcile,
        Self::ArtworkSearch,
        Self::MusicbrainzSync,
        Self::CurationImport,
        Self::CurationReconcile,
        Self::CurationRefreshCheck,
    ];

    /// Stable name.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Ingest => "ingest",
            Self::AutoIngest => "auto_ingest",
            Self::Probe => "probe",
            Self::Normalize => "normalize",
            Self::Reconcile => "reconcile",
            Self::Publish => "publish",
            Self::ImportState => "import_state",
            Self::Reassess => "reassess",
            Self::Cleanup => "cleanup",
            Self::Report => "report",
            Self::DropJanitor => "drop_janitor",
            Self::ReviewReconcile => "review_reconcile",
            Self::ArtworkSearch => "artwork_search",
            Self::MusicbrainzSync => "musicbrainz_sync",
            Self::CurationImport => "curation_import",
            Self::CurationReconcile => "curation_reconcile",
            Self::CurationRefreshCheck => "curation_refresh_check",
        }
    }
}

/// A bounded physical resource a job consumes while running.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ResourceClass {
    /// CPU-bound work in-process.
    Cpu,
    /// A child process (encoder/probe).
    Subprocess,
    /// Local or network filesystem I/O.
    Io,
    /// Remote provider/network work.
    Network,
}

impl ResourceClass {
    /// Every resource class.
    pub const ALL: [Self; 4] = [Self::Cpu, Self::Subprocess, Self::Io, Self::Network];

    /// Stable name.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Cpu => "cpu",
            Self::Subprocess => "subprocess",
            Self::Io => "io",
            Self::Network => "network",
        }
    }
}

/// Job state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JobState {
    /// Waiting for admission.
    Queued,
    /// Admitted and leased to one owner.
    Running,
    /// Finished successfully.
    Succeeded,
    /// Finished permanently failed.
    Failed,
    /// Cancelled by an operator or due to drain policy.
    Cancelled,
}

impl JobState {
    /// Stable name.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Queued => "queued",
            Self::Running => "running",
            Self::Succeeded => "succeeded",
            Self::Failed => "failed",
            Self::Cancelled => "cancelled",
        }
    }

    /// Whether the job still competes for a permit.
    #[must_use]
    pub fn is_open(self) -> bool {
        matches!(self, Self::Queued | Self::Running)
    }
}

/// Whether a failure may be retried.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FailureClass {
    /// Worth retrying (temporary I/O, provider timeout, lease loss).
    Transient,
    /// Will not succeed by retrying (invalid input, permanent rejection).
    Permanent,
}

/// Job identifier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct JobId(PublicId<kind::Job>);

impl JobId {
    /// Generate a new job identifier.
    #[must_use]
    pub fn generate() -> Self {
        Self(PublicId::generate())
    }

    /// Wrap an existing public identifier.
    #[must_use]
    pub fn from_public(public_id: PublicId<kind::Job>) -> Self {
        Self(public_id)
    }

    /// The underlying public identifier.
    #[must_use]
    pub fn public_id(self) -> PublicId<kind::Job> {
        self.0
    }
}

impl core::fmt::Display for JobId {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(formatter, "{}", self.0)
    }
}

/// A lease granting one worker exclusive execution rights for one attempt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Lease {
    /// The job.
    pub job: JobId,
    /// Owner epoch this lease presents to results.
    pub owner_epoch: u64,
    /// When the lease stops being valid without a heartbeat.
    pub expires_at: Timestamp,
}

/// A durable job record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JobRecord {
    /// Job identifier.
    pub id: JobId,
    /// Job type.
    pub kind: JobKind,
    /// Current state.
    pub state: JobState,
    /// Priority; higher is admitted first.
    pub priority: i16,
    /// Attempts started so far.
    pub attempts: u32,
    /// Maximum attempts before permanent failure.
    pub max_attempts: u32,
    /// Current owner epoch (0 before the first claim).
    pub owner_epoch: u64,
    /// Resources required while running.
    pub resources: BTreeSet<ResourceClass>,
    /// Lease expiry while running.
    pub lease_expires_at: Option<Timestamp>,
    /// Earliest time the job may be claimed.
    pub run_after: Timestamp,
    /// Last failure classification.
    pub last_failure: Option<FailureClass>,
}

impl JobRecord {
    /// Whether the job is currently leased and its lease has expired at `now`.
    #[must_use]
    pub fn lease_expired(&self, now: Timestamp) -> bool {
        self.state == JobState::Running && self.lease_expires_at.is_some_and(|at| now > at)
    }
}

/// Concurrency limits at one revision.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Limits {
    /// Revision identifier; changes are recorded, not inferred.
    pub revision: u64,
    /// Global running-job ceiling.
    pub global: u32,
    /// Per-type ceiling; missing means "global only".
    pub per_kind: BTreeMap<JobKind, u32>,
    /// Per-resource ceiling; missing means "unbounded".
    pub resources: BTreeMap<ResourceClass, u32>,
    /// Whether new admissions are paused.
    pub paused: bool,
}

impl Limits {
    /// The reference defaults: 4 global, 2 concurrent subprocesses, 4 I/O, 2 network.
    #[must_use]
    pub fn reference() -> Self {
        Self {
            revision: 1,
            global: 4,
            per_kind: BTreeMap::new(),
            resources: BTreeMap::from([
                (ResourceClass::Cpu, 4),
                (ResourceClass::Subprocess, 2),
                (ResourceClass::Io, 4),
                (ResourceClass::Network, 2),
            ]),
            paused: false,
        }
    }
}

/// Why a job could not be admitted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AdmissionError {
    /// Admission is paused.
    Paused,
    /// The global ceiling is reached.
    GlobalLimit,
    /// The per-type ceiling is reached.
    TypeLimit {
        /// The type.
        kind: JobKind,
    },
    /// A resource class ceiling is reached.
    ResourceLimit {
        /// The class.
        resource: ResourceClass,
    },
    /// The job is not queued.
    NotQueued,
}

/// Result of an admission attempt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Admission {
    /// A lease was granted.
    Admitted(Lease),
    /// No queued job is ready.
    Idle,
    /// A queued job was considered and refused.
    Rejected(AdmissionError),
}

/// Result of a completion attempt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CompletionError {
    /// No such job.
    UnknownJob,
    /// The job is not running.
    NotRunning,
    /// The presented epoch is not current (stale worker).
    StaleEpoch {
        /// Current epoch.
        current: u64,
    },
}

/// A scheduler snapshot for restart reconstruction.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SchedulerSnapshot {
    /// Limits in force.
    pub limits: Limits,
    /// All job records.
    pub jobs: Vec<JobRecord>,
}

/// In-process scheduler model with atomic admission.
#[derive(Debug, Clone)]
pub struct Scheduler {
    limits: Limits,
    jobs: BTreeMap<JobId, JobRecord>,
}

impl Scheduler {
    /// Create an empty scheduler.
    #[must_use]
    pub fn new(limits: Limits) -> Self {
        Self {
            limits,
            jobs: BTreeMap::new(),
        }
    }

    /// The limits in force.
    #[must_use]
    pub fn limits(&self) -> &Limits {
        &self.limits
    }

    /// Add a job to the queue.
    pub fn enqueue(
        &mut self,
        kind: JobKind,
        priority: i16,
        resources: impl IntoIterator<Item = ResourceClass>,
        run_after: Timestamp,
        max_attempts: u32,
    ) -> JobId {
        let id = JobId::generate();
        self.jobs.insert(
            id,
            JobRecord {
                id,
                kind,
                state: JobState::Queued,
                priority,
                attempts: 0,
                max_attempts: max_attempts.max(1),
                owner_epoch: 0,
                resources: resources.into_iter().collect(),
                lease_expires_at: None,
                run_after,
                last_failure: None,
            },
        );
        id
    }

    /// Admit the highest-priority ready job that fits every effective limit.
    ///
    /// Admission is a single call: the caller cannot observe limits and then
    /// admit separately, so there is no check-then-admit window in the model.
    pub fn admit_next(&mut self, now: Timestamp, lease_ms: u64) -> Admission {
        if self.limits.paused {
            return Admission::Rejected(AdmissionError::Paused);
        }
        let running: Vec<JobRecord> = self
            .jobs
            .values()
            .filter(|job| job.state == JobState::Running)
            .cloned()
            .collect();
        if u32::try_from(running.len()).unwrap_or(u32::MAX) >= self.limits.global {
            return Admission::Rejected(AdmissionError::GlobalLimit);
        }
        let mut candidates: Vec<JobRecord> = self
            .jobs
            .values()
            .filter(|job| job.state == JobState::Queued && job.run_after <= now)
            .cloned()
            .collect();
        if candidates.is_empty() {
            return Admission::Idle;
        }
        candidates.sort_by(|left, right| {
            right
                .priority
                .cmp(&left.priority)
                .then_with(|| left.id.cmp(&right.id))
        });

        let mut last_refusal: Option<AdmissionError> = None;
        for job in candidates {
            let type_running = count_kind(&running, job.kind);
            if let Some(limit) = self.limits.per_kind.get(&job.kind)
                && type_running >= *limit
            {
                last_refusal = Some(AdmissionError::TypeLimit { kind: job.kind });
                continue;
            }
            let mut refused = None;
            for resource in &job.resources {
                if let Some(limit) = self.limits.resources.get(resource)
                    && count_resource(&running, *resource) >= *limit
                {
                    refused = Some(*resource);
                    break;
                }
            }
            if let Some(resource) = refused {
                last_refusal = Some(AdmissionError::ResourceLimit { resource });
                continue;
            }

            let record = self.jobs.get_mut(&job.id).expect("candidate exists");
            record.state = JobState::Running;
            record.attempts = record.attempts.saturating_add(1);
            record.owner_epoch = record.owner_epoch.saturating_add(1);
            record.lease_expires_at = Some(Timestamp::from_millis(
                now.as_millis().saturating_add(lease_ms),
            ));
            return Admission::Admitted(Lease {
                job: record.id,
                owner_epoch: record.owner_epoch,
                expires_at: record.lease_expires_at.expect("set above"),
            });
        }
        Admission::Rejected(last_refusal.unwrap_or(AdmissionError::NotQueued))
    }

    /// Extend a current lease.
    ///
    /// # Errors
    /// Returns [`CompletionError::StaleEpoch`] for a superseded owner.
    pub fn heartbeat(
        &mut self,
        lease: Lease,
        now: Timestamp,
        lease_ms: u64,
    ) -> Result<(), CompletionError> {
        let job = self
            .jobs
            .get_mut(&lease.job)
            .ok_or(CompletionError::UnknownJob)?;
        if job.state != JobState::Running {
            return Err(CompletionError::NotRunning);
        }
        if job.owner_epoch != lease.owner_epoch {
            return Err(CompletionError::StaleEpoch {
                current: job.owner_epoch,
            });
        }
        job.lease_expires_at = Some(Timestamp::from_millis(
            now.as_millis().saturating_add(lease_ms),
        ));
        Ok(())
    }

    /// Record a successful completion from the current owner.
    ///
    /// # Errors
    /// Returns [`CompletionError`] for unknown, not-running or stale owners.
    pub fn succeed(&mut self, lease: Lease) -> Result<(), CompletionError> {
        self.finish(lease, JobState::Succeeded)
    }

    /// Record a failure. Transient failures requeue while attempts remain.
    ///
    /// # Errors
    /// Returns [`CompletionError`] for unknown, not-running or stale owners.
    pub fn fail(
        &mut self,
        lease: Lease,
        class: FailureClass,
        now: Timestamp,
    ) -> Result<(), CompletionError> {
        let job = self.fence(lease)?;
        job.state = match class {
            FailureClass::Transient if job.attempts < job.max_attempts => JobState::Queued,
            _ => JobState::Failed,
        };
        job.last_failure = Some(class);
        job.lease_expires_at = None;
        if job.state == JobState::Queued {
            job.run_after = now;
        }
        Ok(())
    }

    /// Cancel a queued or running job. A running job's worker is fenced out.
    ///
    /// # Errors
    /// Returns [`CompletionError::UnknownJob`] when the job does not exist.
    pub fn cancel(&mut self, job: JobId) -> Result<(), CompletionError> {
        let record = self.jobs.get_mut(&job).ok_or(CompletionError::UnknownJob)?;
        if record.state.is_open() {
            record.state = JobState::Cancelled;
            record.lease_expires_at = None;
            record.owner_epoch = record.owner_epoch.saturating_add(1);
        }
        Ok(())
    }

    /// Expire leases at `now`, retrying or failing the affected jobs.
    ///
    /// A lease expiry does not prove the subprocess stopped; the epoch is
    /// incremented so that any late result is rejected by [`Self::succeed`].
    pub fn expire_leases(&mut self, now: Timestamp) -> Vec<JobId> {
        let expired: Vec<JobId> = self
            .jobs
            .values()
            .filter(|job| job.lease_expired(now))
            .map(|job| job.id)
            .collect();
        for id in &expired {
            if let Some(job) = self.jobs.get_mut(id) {
                job.state = if job.attempts < job.max_attempts {
                    JobState::Queued
                } else {
                    JobState::Failed
                };
                job.last_failure = Some(FailureClass::Transient);
                job.lease_expires_at = None;
                job.owner_epoch = job.owner_epoch.saturating_add(1);
            }
        }
        expired
    }

    /// Pause or resume new admissions.
    pub fn set_paused(&mut self, paused: bool) {
        self.limits.paused = paused;
    }

    /// Apply a new limit revision. Running work is untouched; only future
    /// admissions use the new values.
    pub fn reconfigure(&mut self, limits: Limits) {
        self.limits = limits;
    }

    /// The current record of a job.
    #[must_use]
    pub fn job(&self, id: JobId) -> Option<&JobRecord> {
        self.jobs.get(&id)
    }

    /// Jobs in a given state.
    #[must_use]
    pub fn jobs_in(&self, state: JobState) -> Vec<&JobRecord> {
        self.jobs
            .values()
            .filter(|job| job.state == state)
            .collect()
    }

    /// Snapshot for restart reconstruction.
    #[must_use]
    pub fn snapshot(&self) -> SchedulerSnapshot {
        SchedulerSnapshot {
            limits: self.limits.clone(),
            jobs: self.jobs.values().cloned().collect(),
        }
    }

    /// Restore from a snapshot. Running leases are preserved, so a restart cannot
    /// silently grant a second concurrent execution of the same job.
    #[must_use]
    pub fn restore(snapshot: SchedulerSnapshot) -> Self {
        Self {
            limits: snapshot.limits,
            jobs: snapshot.jobs.into_iter().map(|job| (job.id, job)).collect(),
        }
    }

    fn finish(&mut self, lease: Lease, state: JobState) -> Result<(), CompletionError> {
        let job = self.fence(lease)?;
        job.state = state;
        job.lease_expires_at = None;
        Ok(())
    }

    fn fence(&mut self, lease: Lease) -> Result<&mut JobRecord, CompletionError> {
        let job = self
            .jobs
            .get_mut(&lease.job)
            .ok_or(CompletionError::UnknownJob)?;
        if job.state != JobState::Running {
            return Err(CompletionError::NotRunning);
        }
        if job.owner_epoch != lease.owner_epoch {
            return Err(CompletionError::StaleEpoch {
                current: job.owner_epoch,
            });
        }
        Ok(job)
    }
}

fn count_kind(running: &[JobRecord], kind: JobKind) -> u32 {
    u32::try_from(running.iter().filter(|job| job.kind == kind).count()).unwrap_or(u32::MAX)
}

fn count_resource(running: &[JobRecord], resource: ResourceClass) -> u32 {
    u32::try_from(
        running
            .iter()
            .filter(|job| job.resources.contains(&resource))
            .count(),
    )
    .unwrap_or(u32::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    fn at(ms: u64) -> Timestamp {
        Timestamp::from_millis(ms)
    }

    fn scheduler(global: u32) -> Scheduler {
        let mut limits = Limits::reference();
        limits.global = global;
        Scheduler::new(limits)
    }

    #[test]
    fn last_permit_goes_to_exactly_one_worker() {
        let scheduler = Arc::new(Mutex::new(scheduler(1)));
        let mut handles = Vec::new();
        for _ in 0..8 {
            let shared = Arc::clone(&scheduler);
            handles.push(std::thread::spawn(move || {
                let mut guard = shared.lock().expect("lock");
                guard.enqueue(JobKind::Ingest, 0, [ResourceClass::Cpu], at(0), 3);
                matches!(guard.admit_next(at(1), 1_000), Admission::Admitted(_))
            }));
        }
        let admitted = handles
            .into_iter()
            .map(|handle| handle.join().expect("thread"))
            .filter(|admitted| *admitted)
            .count();
        assert_eq!(admitted, 1, "one global permit admits exactly one job");
        assert_eq!(
            scheduler
                .lock()
                .expect("lock")
                .jobs_in(JobState::Running)
                .len(),
            1
        );
    }

    #[test]
    fn per_type_and_resource_limits_are_independent() {
        let mut limits = Limits::reference();
        limits.global = 10;
        limits.per_kind.insert(JobKind::Normalize, 1);
        limits.resources.insert(ResourceClass::Subprocess, 1);
        let mut scheduler = Scheduler::new(limits);

        scheduler.enqueue(JobKind::Normalize, 0, [ResourceClass::Subprocess], at(0), 3);
        scheduler.enqueue(JobKind::Normalize, 0, [ResourceClass::Cpu], at(0), 3);
        assert!(matches!(
            scheduler.admit_next(at(1), 1_000),
            Admission::Admitted(_)
        ));
        // Second Normalize is refused by the per-type limit.
        assert_eq!(
            scheduler.admit_next(at(2), 1_000),
            Admission::Rejected(AdmissionError::TypeLimit {
                kind: JobKind::Normalize
            })
        );

        scheduler.enqueue(JobKind::Probe, 0, [ResourceClass::Subprocess], at(0), 3);
        assert_eq!(
            scheduler.admit_next(at(3), 1_000),
            Admission::Rejected(AdmissionError::ResourceLimit {
                resource: ResourceClass::Subprocess
            })
        );
    }

    #[test]
    fn pausing_blocks_new_admission_but_not_running_work() {
        let mut scheduler = scheduler(4);
        scheduler.enqueue(JobKind::Ingest, 0, [ResourceClass::Cpu], at(0), 3);
        let lease = match scheduler.admit_next(at(1), 1_000) {
            Admission::Admitted(lease) => lease,
            other => panic!("expected admission, got {other:?}"),
        };
        scheduler.set_paused(true);
        scheduler.enqueue(JobKind::Ingest, 0, [ResourceClass::Cpu], at(0), 3);
        assert_eq!(
            scheduler.admit_next(at(2), 1_000),
            Admission::Rejected(AdmissionError::Paused)
        );
        scheduler
            .succeed(lease)
            .expect("running work completes while paused");
        assert_eq!(scheduler.jobs_in(JobState::Succeeded).len(), 1);
    }

    #[test]
    fn limit_reduction_applies_to_the_next_admission_only() {
        let mut scheduler = scheduler(4);
        scheduler.enqueue(JobKind::Ingest, 0, [ResourceClass::Cpu], at(0), 3);
        scheduler.enqueue(JobKind::Ingest, 0, [ResourceClass::Cpu], at(0), 3);
        assert!(matches!(
            scheduler.admit_next(at(1), 1_000),
            Admission::Admitted(_)
        ));
        let mut reduced = scheduler.limits().clone();
        reduced.revision = 2;
        reduced.global = 1;
        scheduler.reconfigure(reduced);
        assert_eq!(
            scheduler.admit_next(at(2), 1_000),
            Admission::Rejected(AdmissionError::GlobalLimit)
        );
        assert_eq!(scheduler.jobs_in(JobState::Running).len(), 1);
    }

    #[test]
    fn expired_lease_requeues_and_fences_the_stale_worker() {
        let mut scheduler = scheduler(4);
        scheduler.enqueue(JobKind::Ingest, 0, [ResourceClass::Cpu], at(0), 2);
        let stale = match scheduler.admit_next(at(1_000), 1_000) {
            Admission::Admitted(lease) => lease,
            other => panic!("{other:?}"),
        };
        assert_eq!(scheduler.expire_leases(at(3_000)).len(), 1);
        assert_eq!(scheduler.jobs_in(JobState::Queued).len(), 1);

        let fresh = match scheduler.admit_next(at(4_000), 1_000) {
            Admission::Admitted(lease) => lease,
            other => panic!("{other:?}"),
        };
        assert_ne!(fresh.owner_epoch, stale.owner_epoch);
        assert_eq!(
            scheduler.succeed(stale),
            Err(CompletionError::StaleEpoch {
                current: fresh.owner_epoch
            })
        );
        scheduler.succeed(fresh).expect("current owner completes");
    }

    #[test]
    fn attempts_are_bounded_and_permanent_failures_stop_retrying() {
        let mut scheduler = scheduler(4);
        scheduler.enqueue(JobKind::Probe, 0, [ResourceClass::Subprocess], at(0), 2);
        let first = match scheduler.admit_next(at(1), 1_000) {
            Admission::Admitted(lease) => lease,
            other => panic!("{other:?}"),
        };
        scheduler
            .fail(first, FailureClass::Transient, at(2))
            .expect("transient failure");
        assert_eq!(scheduler.jobs_in(JobState::Queued).len(), 1);

        let second = match scheduler.admit_next(at(3), 1_000) {
            Admission::Admitted(lease) => lease,
            other => panic!("{other:?}"),
        };
        scheduler
            .fail(second, FailureClass::Transient, at(4))
            .expect("second failure");
        assert_eq!(
            scheduler.jobs_in(JobState::Failed).len(),
            1,
            "attempts are capped"
        );

        scheduler.enqueue(JobKind::Probe, 0, [], at(0), 3);
        let third = match scheduler.admit_next(at(5), 1_000) {
            Admission::Admitted(lease) => lease,
            other => panic!("{other:?}"),
        };
        scheduler
            .fail(third, FailureClass::Permanent, at(6))
            .expect("permanent failure");
        assert_eq!(scheduler.jobs_in(JobState::Failed).len(), 2);
    }

    #[test]
    fn restart_preserves_running_leases() {
        let mut scheduler = scheduler(4);
        scheduler.enqueue(JobKind::Ingest, 0, [ResourceClass::Cpu], at(0), 3);
        let lease = match scheduler.admit_next(at(1), 10_000) {
            Admission::Admitted(lease) => lease,
            other => panic!("{other:?}"),
        };
        let restored = Scheduler::restore(scheduler.snapshot());
        assert_eq!(restored.jobs_in(JobState::Running).len(), 1);
        // A second worker cannot re-claim the running job after restart.
        let mut restored = restored;
        assert_eq!(restored.admit_next(at(2), 1_000), Admission::Idle);
        assert!(restored.heartbeat(lease, at(2), 10_000).is_ok());
    }

    #[test]
    fn cancellation_fences_a_running_worker() {
        let mut scheduler = scheduler(4);
        let id = scheduler.enqueue(JobKind::Publish, 0, [ResourceClass::Io], at(0), 3);
        let lease = match scheduler.admit_next(at(1), 1_000) {
            Admission::Admitted(lease) => lease,
            other => panic!("{other:?}"),
        };
        scheduler.cancel(id).expect("cancel");
        assert_eq!(scheduler.succeed(lease), Err(CompletionError::NotRunning));
        assert_eq!(scheduler.jobs_in(JobState::Cancelled).len(), 1);
    }
}
