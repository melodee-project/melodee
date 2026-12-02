# Original independent reproductions (pre-correction)

These are the reviewer's own results from
`independent-verification/kimi-followup-20261202T185857Z`, reproduced on the
reviewed base `04a0956a6833a07be508c7db88e048b72da2ff79`. They are copied here
unchanged as the "before" baseline; they were not produced by this corrective
pass.

## DATA-02 — third equivalent import after approved shared bytes

Source: `results/data02-shared-reimport.json`.

```json
{
  "actualRequirementMet": false,
  "approvedCreated": 1,
  "conflictReasons": ["ingest.identity_conflict"],
  "digestOwners": 2,
  "expected": "third equivalent import reuses Artist One Track with no review",
  "firstCreated": 1,
  "thirdMembershipsAdded": 0,
  "thirdReviewReasons": ["ingest.identity_ambiguous"],
  "thirdTracksReused": 0
}
```

The reviewer's harness executes, against the real API library and a disposable
PostgreSQL database:

1. import Artist One → one Track;
2. import identical bytes as Artist Two → `ingest.identity_conflict`;
3. approve the distinct Track → two digest owners;
4. import a third equivalent of Artist One → `ingest.identity_ambiguous`, zero
   reuse, zero membership.

Harness: `scripts/shared-bytes-reimport` in the reviewer package (copy retained
under `../CORRECTED-REPRODUCTION/harness`).

## DATA-08 — stale MoveHandler

Source: `results/data08-stale-worker.json`.

```json
{
  "actualRequirementMet": false,
  "expected": "stale attempt has no externally visible quarantine or audit mutation",
  "lifecycleAfterStaleAttempt": "quarantined",
  "quarantineAuditRows": 1,
  "runResult": "Ok(Some(RunReport { ... state: \"succeeded\", owner_epoch: 1, terminal_failure: false }))"
}
```

The stale handler committed `lifecycle_state=quarantined` plus one audit row and
the runner reported success after the owner epoch had been replaced.

## KF-02 — heartbeat/job-row lock self-deadlock

Source: `results/data08-runner-lock-deadlock.json` (copied unchanged). PostgreSQL
showed one session `idle in transaction` with the terminal job `UPDATE`, a second
session `active` waiting on a `transactionid` lock for the heartbeat
`UPDATE job SET lease_expires_at ...`, and the full-gate ingestion test stuck for
more than nine minutes until `SIGTERM` (`logs/api-gate-3.log`).
