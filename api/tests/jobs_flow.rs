//! S0-07 job scheduling suite (spike scope).
//!
//! Exercises the public scheduler model: priority admission, per-type and
//! resource ceilings, pause/drain, lease expiry with fencing, bounded retries and
//! restart reconstruction. The durable claim race is covered by `tests/database.rs`
//! with `FOR UPDATE SKIP LOCKED`; this suite stays filesystem/database-free.

use melodee_domain::jobs::{
    Admission, AdmissionError, CompletionError, FailureClass, JobKind, JobState, Limits,
    ResourceClass, Scheduler,
};
use melodee_domain::reporting::Timestamp;

fn at(ms: u64) -> Timestamp {
    Timestamp::from_millis(ms)
}

fn admit(scheduler: &mut Scheduler, now: u64) -> melodee_domain::jobs::Lease {
    match scheduler.admit_next(at(now), 1_000) {
        Admission::Admitted(lease) => lease,
        other => panic!("expected admission, got {other:?}"),
    }
}

#[test]
fn priority_and_effective_limits_shape_admission() {
    let mut limits = Limits::reference();
    limits.global = 2;
    limits.per_kind.insert(JobKind::Normalize, 1);
    limits.resources.insert(ResourceClass::Subprocess, 1);
    let mut scheduler = Scheduler::new(limits);

    scheduler.enqueue(JobKind::Ingest, 0, [ResourceClass::Cpu], at(0), 3);
    scheduler.enqueue(
        JobKind::Normalize,
        10,
        [ResourceClass::Subprocess],
        at(0),
        3,
    );
    scheduler.enqueue(JobKind::Reconcile, 5, [], at(0), 3);

    let lease = admit(&mut scheduler, 1);
    let running = scheduler.jobs_in(JobState::Running);
    assert_eq!(running.len(), 1);
    assert_eq!(
        running[0].kind,
        JobKind::Normalize,
        "highest priority is admitted first"
    );
    assert_eq!(lease.owner_epoch, 1);

    // The subprocess ceiling now blocks another normalizer; reconcile still fits.
    scheduler.enqueue(
        JobKind::Normalize,
        10,
        [ResourceClass::Subprocess],
        at(0),
        3,
    );
    match scheduler.admit_next(at(2), 1_000) {
        Admission::Admitted(lease) => {
            assert_eq!(
                scheduler.job(lease.job).expect("record").kind,
                JobKind::Reconcile
            );
        }
        other => panic!("expected the reconcile job, got {other:?}"),
    }
}

#[test]
fn pause_and_drain_boundaries_are_explicit() {
    let mut scheduler = Scheduler::new(Limits::reference());
    let job = scheduler.enqueue(JobKind::Ingest, 0, [ResourceClass::Cpu], at(0), 3);
    let lease = admit(&mut scheduler, 1);
    scheduler.set_paused(true);
    scheduler.enqueue(JobKind::Ingest, 0, [], at(0), 3);
    assert_eq!(
        scheduler.admit_next(at(2), 1_000),
        Admission::Rejected(AdmissionError::Paused)
    );
    scheduler.cancel(job).expect("cancel running job");
    assert_eq!(
        scheduler.succeed(lease),
        Err(CompletionError::NotRunning),
        "a drained worker is fenced out"
    );
}

#[test]
fn lease_expiry_retries_then_permanently_fails() {
    let mut scheduler = Scheduler::new(Limits::reference());
    scheduler.enqueue(JobKind::Probe, 0, [ResourceClass::Subprocess], at(0), 2);

    let first = admit(&mut scheduler, 1_000);
    let expired = scheduler.expire_leases(at(5_000));
    assert_eq!(expired.len(), 1);
    assert!(matches!(
        scheduler.succeed(first),
        Err(CompletionError::StaleEpoch { .. } | CompletionError::NotRunning)
    ));

    let second = admit(&mut scheduler, 6_000);
    scheduler.expire_leases(at(10_000));
    assert_eq!(scheduler.jobs_in(JobState::Failed).len(), 1);
    assert_eq!(
        scheduler.succeed(second).unwrap_err(),
        CompletionError::NotRunning
    );
}

#[test]
fn transient_and_permanent_failures_differ() {
    let mut scheduler = Scheduler::new(Limits::reference());
    scheduler.enqueue(JobKind::Cleanup, 0, [], at(0), 3);
    let lease = admit(&mut scheduler, 1);
    scheduler
        .fail(lease, FailureClass::Transient, at(2))
        .expect("transient");
    assert_eq!(scheduler.jobs_in(JobState::Queued).len(), 1);
    let lease = admit(&mut scheduler, 3);
    scheduler
        .fail(lease, FailureClass::Permanent, at(4))
        .expect("permanent");
    assert_eq!(scheduler.jobs_in(JobState::Failed).len(), 1);
}

#[test]
fn restart_reconstruction_keeps_running_leases() {
    let mut scheduler = Scheduler::new(Limits::reference());
    scheduler.enqueue(JobKind::Publish, 0, [ResourceClass::Io], at(0), 3);
    let lease = admit(&mut scheduler, 1);
    let restored = Scheduler::restore(scheduler.snapshot());
    assert_eq!(restored.jobs_in(JobState::Running).len(), 1);
    assert!(restored.job(lease.job).is_some());
}
