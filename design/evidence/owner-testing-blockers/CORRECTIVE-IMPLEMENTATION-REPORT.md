# Corrective implementation report — owner-testing blockers (DATA-02/DATA-11, DATA-08/KF-02)

Status: **implementation complete and locally verified; uncommitted; not independently
re-accepted, merge-ready or release-ready.**

This package records a targeted correction of the two material defects that the
second independent acceptance review
(`kimi-followup-20261202T185857Z`) identified as blocking small copied-music
testing. It deliberately does not re-open the other 100 original actions or the
remaining release qualifications.

## Source identity

| Item | Value |
|---|---|
| Repository | `/home/steven/src/melodee-project/melodee` |
| Branch | `work/audit-remediation-102` (unchanged) |
| Reviewed base HEAD | `04a0956a6833a07be508c7db88e048b72da2ff79` |
| Working tree | dirty/uncommitted on top of the reviewed base |
| Tested source | the working tree recorded in `SOURCE-IDENTITY.json` |
| Product version | `1.1.0` (unchanged) |
| Migration set | 68 forward migrations through `0075_shared_media_identity.sql` (unchanged) |

No branch, worktree, commit, merge, push, tag, publication or deployment was
created.

## DATA-02 / DATA-11 — canonical identity resolution

### Demonstrated defect

Migration 0075 correctly separated physical bytes from semantic Track identity.
The resolver, however, only reused a compatible digest owner when that owner was
also the *only* digest owner:

```text
match compatible {
    [owner] if digest_owners.len() == 1 => reuse,
    []      if digest_owners.len() == 1 => conflict review,
    _                                   => identity_ambiguous,
}
```

After one approved distinct Track shared the bytes, a third import equivalent to
the first matched exactly one compatible owner but the *unrelated* owner made the
arm fail, producing `ingest.identity_ambiguous` with zero reuse and zero
membership.

### Correction

`api/src/ingest/pipeline.rs` now selects on the compatible set alone:

- exactly one compatible owner → reuse that Track and asset, ensure the
  membership, and keep unrelated owners untouched;
- no compatible owner → the approved conflict-review policy (review until an
  operator resolves the conflict, then create an explicitly distinct Track);
- two or more compatible owners → retain `ingest.identity_ambiguous`.

The data model (`media_asset` uniqueness per `(track_id, digest)` and shared
`asset_location`) is preserved. Digest-only semantic deduplication is not
reintroduced: reuse still requires the normalized title and exact primary-Artist
set to match.

A second, narrowly scoped workflow defect surfaced while composing the owner
journey: a review-only ingestion job ends in `succeeded`, and the retry endpoint
accepted only failed/cancelled jobs. The documented "resolve the conflict → re-run
the originating operation" policy was therefore unreachable from the public API
for the same operation. `store::operations::retry_job` now also accepts a
`succeeded` **ingest** job when its operation has a resolved
`ingest.identity_conflict` review. Retrying remains idempotent (the effect is keyed
to the operation/generation), and no other succeeded job kind becomes re-runnable.

### Evidence

- Independent reproduction: `CORRECTED-REPRODUCTION/results/data02-shared-reimport.json`
  (from the reviewer's own harness, now `actualRequirementMet: true`).
- Durable tests: `api/tests/ingest.rs`
  - `equivalent_reimports_reuse_each_unique_semantic_owner_after_shared_bytes`
  - `reversed_shared_byte_ingestion_order_reuses_each_unique_owner`
  - `concurrent_equivalent_imports_converge_on_one_canonical_track`
  - `approved_conflict_review_allows_the_originating_ingest_job_to_be_re_run`
  - plus the retained `exact_bytes_with_conflicting_semantics_review_then_share_bytes_as_distinct_tracks`.

## DATA-08 / KF-02 — stale worker effects and runner lock self-deadlock

### Demonstrated defects

1. The real `MoveHandler` wrote quarantine state and an audit row after its owner
   epoch had been replaced, then reported success.
2. A full-gate run reproduced a job-row lock/heartbeat self-deadlock: the
   handler's transaction held the job row, the inline heartbeat branch waited for
   that row, and because the branch was awaited on the handler-polling task the
   handler could not resume to commit and release it.

### Correction — attempt fencing

A single reusable `store::jobs::AttemptFence { job, owner_epoch }` now verifies
the claim **inside the transaction that commits the protected effect**, taking the
job-row lock in that same transaction. The fence is applied at the actual commit
boundary, after potentially blocking domain-resource locks, so it cannot be
overtaken by an epoch increment between check and write:

| Externally visible effect | Boundary |
|---|---|
| Track/asset/membership catalog commit | `store::ingest::commit_track`, `ensure_membership` |
| Quarantine/release transition + audit | `store::storage::set_asset_quarantine_fenced` (asset row locked first, then job fence, update and audit in one transaction) |
| Media move location switch | `store::storage::switch_location_after_copy` (asset row lock, job fence, switch in one transaction) |
| Committed ingestion effect (authoritative success) | `store::reporting::commit_effect` (epoch/claim fence) |
| Quality assessment, genre assignment, fingerprint evidence, milestones | fenced variants in `store::quality`, `store::listener`, `store::fingerprint`, `store::reporting` |
| Progress and audit records | `store::operations::update_progress_fenced`, `record_audit_fenced` via `JobContext::progress/audit` |
| Report rollups | `store::reports::recompute_ingestion` fence |
| User-state import batches | ownership verified at the batch plan lock, before each item, and in the fenced plan finalisation |
| Normalize output rename | ownership verified before the rename and again after it; a file this stale attempt created is removed when ownership changed during the rename |
| Reconcile | read-only; its audit/progress evidence is fenced |

A fenced move that loses ownership leaves the already-copied target object
unreferenced and deterministic (reusable/reclaimable), rather than deleting a
path that may be shared; the catalog never switches to it.

### Correction — runner lock interaction

`api/src/jobs_runtime.rs` now renews the lease in a **dedicated task** and reports
events over a channel. The handler-polling task can therefore never be stopped by
a lease `UPDATE` waiting on a row lock that the handler itself holds. Each renewal
attempt is bounded; when the `UPDATE` cannot acquire the row lock, ownership is
confirmed with a non-blocking read and renewal is retried instead of declaring a
false loss. A same-claim terminal row (a handler such as ingestion that records its
own completion before returning) is distinguished from a retry: `claim_is_terminal`
checks the epoch *and* a terminal state, so real replacement still cancels the
stale handler and is reported as lost ownership.

Preserved: lease renewal, cancellation checks, timeout handling, grace-window
success, worker recovery, replacement-attempt safety and bounded shutdown.

### Evidence

- Independent stale-worker reproduction:
  `CORRECTED-REPRODUCTION/results/data08-stale-worker.json`
  (`lifecycleAfterStaleAttempt: available`, `quarantineAuditRows: 0`).
- Deterministic lock reproduction: `heartbeat_job_row_lock_interleaving_completes_without_deadlock`
  (handler holds its job row across a heartbeat interval and still completes).
- Stale effects: `stale_move_handler_cannot_quarantine_or_audit`,
  `stale_attempt_cannot_record_progress_audit_or_effect`.
- Lease loss: `lease_loss_cancels_the_handler_without_recording_success`.
- Self-completion race: `handler_self_completion_is_not_reported_as_lease_loss`.
- Grace success retained: `database::job_runtime_observes_cancellation_and_times_out_safely`.
- Production handler completes in the full ingest suite (previously >9 minutes /
  deadlock): `production_ingest_handler_records_attempt_effect_and_reason`.

## Dependency quality gate (KF-03)

Replaced the two locked yanked releases with compatible non-yanked patch
releases:

| Crate | Before | After |
|---|---|---|
| `sha2` | `0.11.2` (yanked) | `0.11.3` |
| `pin-project-lite` | `0.2.18` (yanked) | `0.2.19` |

`cargo deny --all-features check advisories` reports `advisories ok`. No advisory
checking was disabled, no blanket exception was added and no unrelated dependency
was upgraded.

## Verification

See `API-GATE.md`, `OWNER-TESTING-REHEARSAL.md`, `REGRESSION-TESTS.md` and
`SOURCE-IDENTITY.json`. The full API gate and the composed rehearsal results are
recorded verbatim there.

## Remaining limitations

See `REMAINING-LIMITATIONS.md`. In particular this pass does **not** establish
merge or release readiness, does not close SEC-07/PROD-07/DATA-25/DATA-27 or the
other release qualifications, and does not constitute independent re-acceptance.
