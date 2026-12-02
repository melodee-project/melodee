# Regression tests and execution commands

All tests use generated sine-tone MP3/WAV fixtures, a disposable PostgreSQL
database whose name starts with `melodee_test`, and temporary storage volumes.
No owner collection, NAS, production database or existing installation is used.

## Commands

```sh
cd api

# Full ingest suite (includes every new DATA-02/DATA-08 regression)
bash scripts/dev-db.sh run --test ingest

# Targeted subsets
bash scripts/dev-db.sh run --test ingest equivalent_reimports --no-capture
bash scripts/dev-db.sh run --test ingest reversed_shared_byte concurrent_equivalent \
  stale_move_handler stale_attempt_cannot heartbeat_job_row lease_loss_cancels \
  handler_self_completion approved_conflict_review --no-capture

# Database suite (retains grace-window and job-fencing coverage)
bash scripts/dev-db.sh run --test database

# Full API quality gate
bash scripts/dev-db.sh exec python3 scripts/do-prechecks.py
```

`dev-db.sh` creates an isolated cluster on a unix socket and exports
`MELODEE_TEST_DATABASE_URL`; the suites refuse a database name that does not start
with `melodee_test`.

## DATA-02 / DATA-11 — identity convergence

File: `api/tests/ingest.rs`.

| Test | Proves |
|---|---|
| `equivalent_reimports_reuse_each_unique_semantic_owner_after_shared_bytes` | third/subsequent equivalent imports reuse the unique compatible owner; membership idempotence; reversed semantic owner also converges; independent favorites and preferred assets; shared-object reclamation is refused |
| `reversed_shared_byte_ingestion_order_reuses_each_unique_owner` | ingestion order does not change canonical selection |
| `concurrent_equivalent_imports_converge_on_one_canonical_track` | two concurrent equivalent imports create one Track and share one digest association |
| `approved_conflict_review_allows_the_originating_ingest_job_to_be_re_run` | conflict review remains explicit; a resolved conflict permits re-running the originating ingest job; unrelated succeeded jobs remain non-retriable |
| retained `exact_bytes_with_conflicting_semantics_review_then_share_bytes_as_distinct_tracks` | conflict review and approved distinct Track creation |
| retained `membership_commit_is_fenced_inside_its_own_transaction` | membership commit fencing |
| retained `catalog_commit_rejects_a_retried_attempt_inside_its_transaction` | stale catalog commit is refused |

Reference-aware deletion/reclamation is asserted in the first test: attempting to
reclaim an asset whose physical object is also referenced by another non-reclaimed
asset returns `None`, leaves the asset `available`, and leaves the shared object
in place. Existing storage tests continue to cover ordinary reclamation.

## DATA-08 / KF-02 — worker fencing and runner scheduling

File: `api/tests/ingest.rs`.

| Test | Proves |
|---|---|
| `stale_move_handler_cannot_quarantine_or_audit` | the real MoveHandler blocked behind an asset row lock cannot quarantine or add audit evidence after the owner epoch is replaced |
| `stale_attempt_cannot_record_progress_audit_or_effect` | progress, audit and committed ingestion-effect writes are refused after replacement |
| `heartbeat_job_row_lock_interleaving_completes_without_deadlock` | the reproduced handler-holds-job-row / heartbeat-waits interleaving completes; no self-deadlock |
| `lease_loss_cancels_the_handler_without_recording_success` | real replacement terminates the attempt, leaves no success outcome and does not mark the job succeeded |
| `handler_self_completion_is_not_reported_as_lease_loss` | a handler that records its own terminal state before returning is not misread as lost ownership |
| retained `production_ingest_handler_records_attempt_effect_and_reason` | the production ingestion handler completes (previously stuck >9 minutes) and records the correct attempt/effect |
| retained `database::job_runtime_observes_cancellation_and_times_out_safely` | cancellation, timeout and grace-window success |
| retained `database::expired_lease...` / jobs tests | lease expiry, retry and epoch fencing |

The repository `api/tests/jobs_flow.rs` in-memory scheduler suite continues to
cover admission, limits and completion errors.

## Independent adverse harness

The reviewer's harness (`CORRECTED-REPRODUCTION/harness`) is run unchanged apart
from dependency paths. Results and commands are in `CORRECTED-REPRODUCTION.md`.
