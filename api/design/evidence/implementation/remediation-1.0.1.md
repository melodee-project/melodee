# Independent-review remediation — 1.0.1

**Baseline reviewed:** `v1.0.0` (tag preserved; not moved, not republished).
**Candidate:** working tree at `VERSION` 1.0.1, contract 1.0.1, OpenAPI artifact
SHA-256 `9241a9ab0606c30518d4d904d4dae1d1ea968414daf2d313c9eb9aaedf8d5281`.
**Status:** implementation and deterministic automated verification complete;
publication, deployment, hosted CI and production qualification remain external.
**Owner:** Melodee API remediation session, 2026-11-30.

This report is engineering evidence. User-facing instructions live in
[`docs/`](../../../docs/); the authoritative quality policy remains
[`AGENTS.md`](../../../AGENTS.md).

## 1. Method and scope

The seven findings were treated as claims, not instructions:

1. Locate the implementation the finding names.
2. Reproduce the defect with a deterministic test that fails against the baseline
   behaviour, or record the exact code-level proof when the defect is structural.
3. Fix the root cause without weakening an existing invariant.
4. Re-run the failing test and the affected suites.
5. Record the evidence and the remaining real-world qualification separately.

The work did not modify sibling repositories, production media, deployment, tags,
Git history or release publication. `v1.0.0` remains the first prepared baseline;
1.0.1 is the remediation candidate for a subsequent, explicitly authorized
release operation.

## 2. Finding-by-finding result

| # | Finding | Verdict | Regression evidence |
|---|---|---|---|
| 1 | Scheduler admission not atomic | **Fixed** | Concurrent PostgreSQL claims: 8 admitted before, 4 after |
| 2 | Blocking work prevents heartbeat/cancellation | **Fixed** | Blocked handler: lease expired before, live after; slow subprocess killed; bounded shutdown |
| 3 | Storage identity not revalidated live | **Fixed** | Marker deletion used to publish; now refuses; mount loss refuses; recovery passes |
| 4 | Share pagination has no limit-plus-one/composite cursor | **Fixed** | `LIMIT limit` produced no next cursor; page test fails pre-fix |
| 5 | One-use share playback broken/unbounded | **Fixed** | Stream returned 404 after the only metadata open; now 206/200 within a bounded window |
| 6 | Terminal job-failure notification not centralized | **Fixed** | Retry exhaustion produced 0 deliveries; now exactly 1 |
| 7 | Manual release verification could build the wrong revision | **Fixed** | Checkout had no `ref:`; new gate check rejects a mismatched HEAD |

### Finding 1 — atomic scheduler admission

**Validation.** `src/store/jobs.rs::claim_next_matching` selected a candidate with
`FOR UPDATE SKIP LOCKED`, then read global/per-kind/resource counts. Under
PostgreSQL `READ COMMITTED`, two transactions locking *different* candidate rows
each see the pre-claim counts and both admit. The row lock prevents double-claiming
one job, not exceeding a ceiling.

**Root cause.** The counting decision and the state transition were not serialized
across transactions.

**Implementation.** A transaction-scoped `pg_advisory_xact_lock` is acquired before
reading the limit revision and the running counts. The lock releases on commit,
rollback or process death. The existing epoch fencing and `SKIP LOCKED` claim remain
unchanged.

**Tests and evidence.** `tests/database.rs::concurrent_admission_never_exceeds_configured_ceilings`
sets global 4, probe 2, cleanup 2, subprocess 2 and starts 16 simultaneous claims.
Baseline behaviour (lock temporarily removed):

```text
pre-fix exit=100
assertion `left == right` failed: global 4, probe 2, cleanup 2 and subprocess 2 allow exactly four jobs
  left: 8
 right: 4
```

After the fix the same test admits exactly four jobs, with no duplicate id, and
checks the per-kind and per-resource counts.

**Remaining qualification.** None for the database guarantee; production-scale
contention remains part of the normal load qualification.

### Finding 2 — heartbeats, cancellation, publication and shutdown

**Validation.** The job runner polls the handler future and its lease heartbeat in
the same async task. Any synchronous filesystem, hashing, media inspection,
normalization, publication or `std::process` wait blocked that task, so the
heartbeat could not extend the lease and cancellation could not be observed. The
handlers called those operations directly.

**Root cause.** Blocking work executed on the async task that owned the lease.

**Implementation.**
- `src/cancel.rs` adds a cloneable `CancellationToken`.
- `JobContext::run_blocking` and media task wrappers (`inspect_task`,
  `digest_of_task`, `normalize_task`, `prepare_and_publish_task`) move blocking work
  to the blocking pool. `ingest_release_with_cancel` now takes the token.
- Subprocess loops observe the token; `fpcalc` is also cancellation-aware.
- Ingest/Normalize/Move/Probe path resolution, directory discovery, copy, rename,
  storage open and publication run in blocking tasks.
- `run_once_kind_with_shutdown` cancels the in-flight handler on process shutdown;
  `main` waits a bounded 10 s and otherwise leaves the lease to expire and retry.
- Publication remains staged, digest-verified, fsynced and atomically renamed.

**Tests and evidence.** `tests/database.rs::lease_heartbeat_continues_while_handler_blocks`
probes the lease from an independent OS thread/runtime at 220 ms with a 120 ms
lease. Baseline behaviour (handler blocking the async task):

```text
pre-fix exit=100
assertion `left == right` failed: the heartbeat must keep the lease live while the handler blocks
  left: 1
 right: 0
```

With the fix, `expire_leases` reports zero and the job is still owned by
`worker-a` at the probe. `cancellation_kills_a_slow_subprocess_while_heartbeating`
kills a 10 s `sleep` promptly after cancellation. `process_shutdown_cancels_the_in_flight_handler`
proves bounded shutdown.

**Remaining qualification.** NFS/hung-syscall behaviour cannot be force-cancelled
by `spawn_blocking`; a hung syscall can hold a blocking thread until the kernel
returns. Publication is atomic and the lease is fenced, so the database does not
commit a second owner's effect. NAS timeout behaviour remains external.

### Finding 3 — live storage identity, readiness and recovery

**Validation.** `Volume::open` verified `.melodee-volume` only at startup.
`publish`, `publish_auxiliary`, `recover_staging` and `reclaim` mutated the stored
root without re-reading it. If a mount disappeared, the path resolved to the
underlying mount-point directory. `/readyz` used the startup `VolumeStatus` and
kept reporting `storage: ok`.

**Root cause.** Identity was treated as a one-time construction check and readiness
as a static status.

**Implementation.** `Volume::verify_identity` performs a bounded, read-only check
(root is a directory, marker is a regular file ≤ 1 KiB, id matches). It runs at the
start of every mutating operation and again immediately before object-tree
creation. `/readyz` probes writable volume identity in `spawn_blocking` with a 2 s
timeout; failure or timeout reports `missing`, and recovery is automatic on the
next probe.

**Tests and evidence.** `tests/storage.rs::post_startup_marker_loss_refuses_publication_and_recovers`
and `mount_loss_does_not_write_into_the_underlying_directory`. Pre-fix observations
recorded by the independent implementation pass:

```text
publish without a marker: PublishedObject { ... reused: false }
mount loss: left "storage.io" right "storage.volume_identity_mismatch"
```

After the fix the first operation fails with
`storage.volume_identity_mismatch`, the empty mount point contains no `objects/`
or `.staging/` tree, and publication succeeds after the marker or mount returns.
`identity_verification_and_readiness_recover_after_marker_loss` proves the readiness
path.

**Remaining qualification.** The check is bounded but not atomic with the
subsequent `create_dir_all`/`rename`; a mount disappearing in that tiny window is a
POSIX TOCTOU limit. Real NAS/NFS and container mount propagation remain external.

### Finding 4 — public-share pagination

**Validation.** `store::shares::items` applied `LIMIT limit`, while the HTTP layer
set `next_cursor` only when `len > limit`. A next cursor was therefore impossible.
Playlist order used `position`, and Release order ignored `disc_number`; neither
had a tie-breaker.

**Root cause.** Missing limit-plus-one retrieval and a non-composite cursor.

**Implementation.** `PageCursor` encodes `(kind, disc, position, row_id)` as opaque
URL-safe base64. Playlist pages order by `(position, entry id)`; Release pages by
`(disc_number, position, membership id)`. `items` fetches `limit + 1`, returns at
most `limit`, and emits `next_cursor` only when a successor exists. A malformed or
wrong-scope cursor is rejected with `400` before a metadata use is charged.

**Tests and evidence.**
`tests/api_v1.rs::public_share_pagination_is_stable_for_duplicates_and_multi_disc`
covers five occurrences including duplicate Tracks, exact boundaries (limit 5),
three pages of two, multi-disc ordering and malformed cursors. Baseline behaviour
(fetch changed to `limit`):

```text
pre-fix exit=100
public_share_pagination_is_stable_for_duplicates_and_multi_disc FAILED
```

After the fix the occurrences are returned exactly once in order 1–5 and the
multi-disc page returns disc 1 then disc 2.

**Remaining qualification.** None beyond the normal downstream client adoption.

### Finding 5 — one-use playback authorization

**Validation.** A metadata open incremented `use_count`, and streaming was gated by
`use_count < max_uses`. With `maxUses = 1`, the only open exhausted the counter, so
playback was impossible. Removing the counter check alone would have authorized
unbounded playback until share expiry.

**Root cause.** Metadata budget and playback authorization were conflated into one
counter, with no bounded playback lifetime.

**Implementation.** Migration 0058 adds `public_share.playback_authorized_at`. The
metadata open atomically increments the use counter and starts a one-hour playback
window (capped by share expiry) if absent/expired. Streaming checks the window,
share expiry and revocation, not the use counter; ranges do not consume uses. An
exhausted share cannot renew the window without a new metadata open. The recipient
view exposes `playbackExpiresAtMillis`.

**Tests and evidence.**
`tests/api_v1.rs::one_use_share_authorizes_bounded_playback_and_revocation` covers
one-use metadata, range and full playback, eight concurrent opens (exactly one
winner), revocation ending playback and an elapsed window that cannot be renewed.
Baseline behaviour (stream gated by the old counter):

```text
pre-fix exit=100
left: 404
right: 206
```

**Contract impact.** `ShareRecipientView` gains required
`playbackExpiresAtMillis`; `ShareRecipientItem` gains optional `discNumber`;
`nextCursor`/`cursor` change from integer to opaque string. See §4.

**Remaining qualification.** A real recipient web client must adopt the returned
stream paths and the new field. The window is a product choice (one hour); it is
documented and bounded, not a production-tuned value.

### Finding 6 — terminal job-failure notification

**Validation.** Only the Reassess branch in `main` called
`notify::emit_job_failure`; the other seven handlers did not. A transient failure
reported the synthetic state `retry_or_failed` even when retries were exhausted, so
the `state == "failed"` gate suppressed the terminal notification.

**Root cause.** Notification was a per-call-site side effect, and the runner did
not distinguish a scheduled retry from a terminal failure.

**Implementation.** `FailAttempt` returns `RetryScheduled`, `PermanentlyFailed` or
`Fenced`. `RunReport` carries `terminal_failure`. The runner emits the notification
once for any terminal failure, centrally for every handler; `emit_job_failure` is
idempotent and the existing delivery unique index remains the final duplicate
guard.

**Tests and evidence.** `tests/database.rs::retry_exhaustion_emits_one_terminal_failure_notification`
proves no notification on a scheduled retry, exactly one delivery after exhaustion,
and no second delivery on an explicit duplicate emission. Baseline behaviour
(central emission temporarily removed):

```text
pre-fix exit=100
left: 0
right: 1
```

**Remaining qualification.** Live Telegram/SMTP delivery remains a controlled
external qualification; the queue and deduplication are verified.

### Finding 7 — manual release verification

**Validation.** `.github/workflows/release.yml` accepted `workflow_dispatch` input
`tag`, but `actions/checkout` had no `ref:`. A manual run therefore checked out the
dispatching branch while validating the requested tag; the gate, binary and
container could all come from the wrong revision.

**Root cause.** The requested tag was used as metadata but not as the checkout
revision, and there was no assertion that HEAD was the tag commit.

**Implementation.** Checkout uses `inputs.tag` for dispatch and `github.ref` for a
tag push. A fail-closed step resolves `refs/tags/<tag>^{commit}`, compares it with
HEAD, asserts the exact tag, and exports the verified commit. The container
`VCS_REF`, revision-label assertion and run summary use that commit.

**Tests and evidence.** `scripts/release-workflow-test.py` (now the
`release-workflow` precheck) extracts the real verification step and executes it
against disposable Git repositories: annotated tag at HEAD passes, a later branch
HEAD is rejected, and a missing tag is rejected. `actionlint` and `shellcheck` were
also clean in the implementation pass.

**Remaining qualification.** A hosted `workflow_dispatch` run was not observed;
that requires a real tag and CI execution outside this session.

## 3. Architectural and security invariants

- No binary object entered PostgreSQL; migration 0058 adds only a timestamp.
- Domain crates remain free of web/runtime/database dependencies.
- Storage publication remains staged and atomic; owner fencing is unchanged.
- Share tokens remain digest-only; the playback window stores no raw token.
- No test was weakened, renamed away or moved out of the required gate.
- No commit, tag move, publication, deployment or sibling-repository change was
  performed.

## 4. OpenAPI and downstream impact

The artifact remains OpenAPI 3.1, URL major `/api/v1`, 159 paths / 183 operations /
76 administrative operations / 214 schemas. Functional changes are limited to the
public-share surface:

| Change | Direction | Downstream action |
|---|---|---|
| `cursor` parameter integer → string | Request | Send the opaque `nextCursor` verbatim; do not parse it |
| `nextCursor` integer → string/null | Response | Treat as opaque; stop at `null` |
| `playbackExpiresAtMillis` added (required) | Response | Display/refresh behavior; a new metadata open renews the window |
| `discNumber` added (nullable) | Response | Use for multi-disc display; ordering is already disc-major |
| one-use playback | Behavior | A metadata open no longer breaks playback; authorization lasts up to one hour or share expiry |

1.0.0 was never published or listed as a supported public version
(`supportedPublicVersions` is empty), so no supported consumer is broken. A
consumer of the 1.0.0 *candidate* must adopt the artifact by digest and update the
two cursor fields. The downstream handoff and CLI pin documents are updated.

## 5. Verification evidence

| Suite/check | Result |
|---|---|
| `tests/database.rs` (64 tests, disposable PostgreSQL) | passed |
| `tests/api_v1.rs` (68 tests, disposable PostgreSQL) | passed |
| `tests/ingest.rs` (16 tests, disposable PostgreSQL + media tools) | passed |
| `tests/storage.rs` (15 tests) | passed |
| Full gate: `scripts/dev-db.sh exec python3 scripts/do-prechecks.py` | exit 0; `33 checks: 33 passed, 0 failed, 0 skipped, 0 warnings`, `RESULT: PASS` |

The full gate runs every required suite with the disposable PostgreSQL harness;
there are no skipped checks or warnings. The verbatim final output accompanies the
repository-server handoff rather than being pasted into this tracked report, so a
later read-only review does not invalidate the recorded verdict.

## 6. Remaining external qualification

These are **not** claimed complete:

- hosted CI / `workflow_dispatch` release verification;
- real NAS/NFS and container mount propagation, hung-filesystem behaviour;
- real corpus/media breadth and media-tool licensing;
- live Telegram/SMTP delivery;
- downstream CLI/Admin/Auth UI/Android/MeloAmp adoption of contract 1.0.1;
- production restore/upgrade, load/endurance and production qualification;
- publication, deployment, tag movement or a GitHub release.

The completion claim for this candidate is limited to implementation plus the
deterministic suites and gate recorded here.
