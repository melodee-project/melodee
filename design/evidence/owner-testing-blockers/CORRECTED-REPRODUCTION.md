# Corrected independent reproductions

Executed against the corrected working tree on `work/audit-remediation-102`. The
reviewer's original harness is retained under `harness/` (only the two absolute
`melodee-api`/`melodee-domain` paths were repointed at this repository). No test
logic, assertion or expected value was changed.

## Commands

The harness needs a disposable PostgreSQL URL. The repository's `dev-db.sh exec`
supplies one and refuses non-`melodee_test` databases:

```sh
cd api
CARGO_TARGET_DIR=<scratch-with-space> bash scripts/dev-db.sh exec \
  cargo run --manifest-path <evidence>/CORRECTED-REPRODUCTION/harness/Cargo.toml \
  --bin melodee-independent-shared-bytes-reimport

CARGO_TARGET_DIR=<scratch-with-space> bash scripts/dev-db.sh exec \
  cargo run --manifest-path <evidence>/CORRECTED-REPRODUCTION/harness/Cargo.toml \
  --bin stale-worker
```

## DATA-02 result — PASS

Artifact: `results/data02-shared-reimport.json`.

```json
{
  "actualRequirementMet": true,
  "approvedCreated": 1,
  "conflictReasons": ["ingest.identity_conflict"],
  "digestOwners": 2,
  "expected": "third equivalent import reuses Artist One Track with no review",
  "firstCreated": 1,
  "thirdMembershipsAdded": 1,
  "thirdReviewReasons": [],
  "thirdTracksReused": 1
}
```

The same bytes still enter conflict review when the semantic identity genuinely
differs (step 2 is unchanged). Once two distinct Tracks own the bytes, the third
equivalent import selects its unique semantic owner, reuses that Track and adds
only the new membership. No digest-only deduplication occurs.

## DATA-08 stale worker result — PASS

Artifact: `results/data08-stale-worker.json`.

```json
{
  "actualRequirementMet": true,
  "expected": "stale attempt has no externally visible quarantine or audit mutation",
  "lifecycleAfterStaleAttempt": "available",
  "quarantineAuditRows": 0,
  "runResult": "Ok(Some(RunReport { ... state: \"cancelled\", owner_epoch: 1, terminal_failure: false }))"
}
```

The stale handler observes the replacement at the transaction boundary, rolls
back the quarantine and audit rows, and does not report authoritative success.

## KF-02 lock interleaving result — PASS

The deterministic replacement is
`api/tests/ingest.rs::heartbeat_job_row_lock_interleaving_completes_without_deadlock`.
The handler opens a transaction, updates its own job row (taking the lock), then
sleeps across a heartbeat interval. Before the correction the inline heartbeat
could wait on that row and prevent the handler from being polled; now the handler
finishes and the attempt records `succeeded` in ~1.8 s under a one-second lease.
It passes in the full ingest suite. The formerly stuck production test
`production_ingest_handler_records_attempt_effect_and_reason` completes in the
same suite (≈2.7 s).

## Additional corrected regressions

- `handler_self_completion_is_not_reported_as_lease_loss` — a handler that records
  its own terminal state before returning is not misread as lost ownership when a
  heartbeat tick lands afterwards.
- `stale_move_handler_cannot_quarantine_or_audit` — independent in-repo port of
  the adverse lock/replacement sequence.
- `stale_attempt_cannot_record_progress_audit_or_effect` — progress, audit and
  committed-effect writes are refused after the epoch advances.
- `lease_loss_cancels_the_handler_without_recording_success` — real replacement
  still terminates the stale attempt and records no success.
- `equivalent_reimports_reuse_each_unique_semantic_owner_after_shared_bytes`,
  `reversed_shared_byte_ingestion_order_reuses_each_unique_owner`,
  `concurrent_equivalent_imports_converge_on_one_canonical_track`,
  `approved_conflict_review_allows_the_originating_ingest_job_to_be_re_run` —
  durable convergence, ordering, concurrency and approval-workflow coverage.
