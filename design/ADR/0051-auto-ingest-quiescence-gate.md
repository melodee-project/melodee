---
id: ADR-0051
title: "Automatic ingestion enqueues only after observed quiescence"
status: Accepted
record_kind: decision
scope: cross-component
components:
  - api
  - infrastructure
categories:
  - ingestion
  - automation
summary: "The auto-ingest watcher enqueues a release directory only after its content signature is observed unchanged across two consecutive scans, so directories that are still being written are never ingested mid-copy."
date_recorded: "2026-12-07"
date_proposed: "2026-12-07"
date_accepted: "2026-12-07"
date_rejected: null
date_superseded: null
decision_authority: "Project owner"
decision_reference: "Owner instruction in the 2026-12-07 migration session: acting on a directory that is being written to is a bug and the ingest engine must wait until a directory has no write operation ongoing."
status_authority: "Project owner"
status_reference: "Owner instruction of 2026-12-07 selecting this direction; recorded with provenance in section 13."
supersedes: []
superseded_by: []
amends: []
amended_by: []
refines:
  - ADR-0004
related_adrs:
  - ADR-0009
  - ADR-0018
  - ADR-0050
legacy_ids: []
qualification: "Accepted on owner direction the same day it was recorded. Implementation and the disposable-DB suite pass with this change; operational qualification of a real inbound volume remains separate."
---

# ADR 0051 — Automatic ingestion enqueues only after observed quiescence

## 1. Context and problem statement

[ADR-0004](0004-automatic-ingest.md) made ingestion appliance-style: a watcher
scans each volume's inbound drop tree and enqueues the existing ingest pipeline
for every release directory it finds. The watcher already computes a per-directory
content signature (sorted `name/size/mtime` facts) and documents that a directory
"whose files are still arriving changes signature between scans and is re-enqueued
once it stops changing".

In practice the signature only guarded re-enqueue; the **first** sighting of a
directory was enqueued and ingested immediately. During the 2026-12-07 old-library
batch move (cross-filesystem `mv` into `/incoming/complete`), the watcher scanned
directories while copies were still in flight. The engine ingested partial trees:
half-copied releases produced `audio_invalid` review cases in volume (300+ open
cases from one 100-directory drop), partial catalog commits, and
`source.incomplete` failures that then stranded the directories for manual retry.

Acting on a directory that is still being written is therefore an engine defect:
correctness of ingestion currently depends on the operator publishing atomically,
which the engine neither requires nor detects. Affected boundaries: the auto-ingest
watcher (api) and the operator-facing inbound drop tree (infrastructure).

## 2. Requirements and decision drivers

| Requirement or constraint | Source/reference | Impact on this decision |
|---|---|---|
| The engine must wait until a directory has no write operation ongoing before acting on it | Owner instruction, 2026-12-07 | A quiescence gate before enqueue is mandatory |
| Reuse the existing ingest pipeline and watcher machinery | [ADR-0004](0004-automatic-ingest.md), [ADR-0018](0018-ingestion-pipeline-as-built.md) | The gate lives in the watcher scan, not in a second pipeline |
| No HTTP contract change | [ADR-0016](0016-ecosystem-versioning.md) | Watcher behaviour changes only; the OpenAPI surface is untouched |
| Consumption rules of completed releases stay intact | [ADR-0004](0004-automatic-ingest.md) | The gate must not weaken consume-on-completion semantics |
| Behaviour must be deterministic over NFS and unprivileged containers | Platform constraints ([ADR-0047](0047-inbound-sibling-of-volume.md)) | No reliance on client-side file watching |

## 3. Alternatives considered

| Alternative | Advantages | Disadvantages and risks | Disposition |
|---|---|---|---|
| Retain enqueue-on-first-sighting with signature re-enqueue | No behaviour change; simplest | Partial commits, spurious reviews and stranded sources during any in-flight copy; the observed 2026-12-07 defect | Rejected |
| Job-side recheck at ingest start | Small diff, no schema change | Enqueue-to-start window still races; deferrals consume attempt budget; partial runs remain possible when a copy pauses | Rejected |
| Filesystem mtime quiet window | No schema change | A slow or paused copy slips through the window; mtime semantics over NFS depend on server clocks | Rejected |
| Inotify/fanotify write tracking | Immediate change detection | Unusable for the operator's NFS drop and unprivileged LXC containers; adds a durable watcher dependency | Rejected |
| Operator-only atomic publishing | No engine change | Pushes correctness onto operators and leaves the engine unsafe by default; the owner directed the engine fix | Rejected as sole answer |
| Two-consecutive-scan signature quiescence gate | Reuses the existing cheap signature primitive; robust to arbitrary copy pauses | Up to one scan interval (60 s) added ingest latency; one extra upsert per changing directory per scan | Selected (owner direction) |

## 4. Decision

The watcher enqueues a release directory **only after quiescence**: the directory's
content signature must be observed unchanged across two consecutive scans.

- The first sighting of a directory records the signature as "seen" and defers;
  it is never enqueued on first sighting.
- Each scan in which the signature changed refreshes the seen signature and
  defers again.
- When a scan sees the signature unchanged since the previous scan, the directory
  is quiescent and is enqueued once, recording the accepted signature as today.
- A directory already having a queued/running job, and the consume-on-completion
  path for finished jobs, keep their existing semantics; the consume branch now
  additionally requires an accepted job row so seen-only state rows can never be
  mistaken for completed ingests.

Scan state is recorded in `auto_ingest_album_state`; a new nullable
`seen_signature` column (migration 0088) carries the last observed signature
separately from the accepted `signature`. Manually enqueued ingest jobs are not
gated; the gate is watcher-local.

## 5. Rationale

The gate reuses the cheap, existing signature primitive instead of inventing new
watch machinery, and it is robust to arbitrary copy pauses: any content change
between scans resets quiescence. The cost is bounded and appliance-appropriate —
ingestion starts at most one scan interval (60 s) after a directory stops changing,
instead of the first second after it appears. The owner selected this direction
directly; the alternative analysis above refines, and does not override, that
decision.

## 6. Binding architectural constraints and invariants

| Constraint ID | Required or prohibited behavior | Verification reference |
|---|---|---|
| ADR-0051-C01 | The watcher MUST NOT enqueue an ingest job for a release directory whose content signature has not been observed unchanged across two consecutive scans of the same watcher | V01 |
| ADR-0051-C02 | The signature computation MUST remain the sorted `name/size/mtime` facts of regular, non-hidden files; the gate MUST NOT read file content | V02 |
| ADR-0051-C03 | Consumption of completed directories and the video policy of ADR-0050 MUST remain unchanged by the gate | V03 |
| ADR-0051-C04 | Seen-only state rows (no accepted job) MUST NOT be consumed or treated as completed ingests | V01 |

## 7. Consequences and trade-offs

### Positive consequences

- Ingest latency for a fully copied directory rises by at most one scan interval;
  correctness no longer depends on operator atomicity.
- Partial-state pollution such as the 2026-12-07 incident cannot recur from
  in-flight copies.
- Operators get a durable, observable deferral signal (`seen_signature`) instead
  of silent partial ingests.

### Negative consequences and risks

- First ingest of a freshly copied directory waits one extra scan (60 s); a
  directory that changes every scan never enqueues until it stops changing, which
  is the intended behaviour but delays a perpetually-changing drop.
- One additional small upsert per new-or-changing directory per scan.
- Mitigation: the scan interval is already 60 s; the upsert is indexed and bounded
  by the scan's discovery limits.

### Compatibility and product behavior

- No HTTP contract change (ADR-0016); no stored-data change beyond the additive
  `seen_signature` column; no client-visible API or CLI behaviour change.
- Authorized behaviour change: ingestion of a drop directory begins only after
  quiescence, which is a latency change for appliance users, not a capability
  change. Re-drops of already-consumed paths behave as before.

## 8. Security, privacy and data integrity

No new trust boundary, authentication or authorization surface; no secrets or
personal data involved. The change reduces accidental catalog writes (partial
commits from mid-copy scans), improving data integrity. Inbound path safety
traversal/symlink rules of ADR-0004 are untouched.

## 9. Performance, memory and operational implications

One extra indexed upsert per changing directory per scan; negligible against the
scan's directory walks and the existing signature computation, which already
stats every file. No new dependencies, threads, listeners or memory retention.
Reliability improves: the watcher no longer creates jobs for content it has only
observed once. Observability: deferrals are visible via the `seen_signature`
column and the existing scan audit.

## 10. Implementation, migration and recovery

Migration 0088 adds `auto_ingest_album_state.seen_signature` (nullable,
hex-constrained) and the domain migration-count constant update. The column is
purely additive: an older binary ignores it; rollback only requires dropping the
column. The watcher scan loop in `api/src/job_handlers.rs` and the scan-state
store in `api/src/store/auto_ingest.rs` are the sole behaviour change points; no
contract, schedule or payload shape changes. Deployment sequencing: ship the
image, let the API apply migration 0088 at startup; no operator action required.

## 11. Verification and architectural fitness

| Verification ID | Constraint(s) | Test/check or review method | Expected result | Evidence/status |
|---|---|---|---|---|
| V01 | ADR-0051-C01, ADR-0051-C04 | `watcher_consumes_a_fully_ingested_drop_directory` (api tests/ingest.rs, disposable DB) | First sighting defers (0 enqueued), changed scan defers, stable scan enqueues exactly once, consume afterwards | Passed 2026-12-07 |
| V02 | ADR-0051-C02 | `auto_ingest_signature_tracks_visible_regular_files` (api unit tests) | Signature covers regular non-hidden files only | Passed 2026-12-07 |
| V03 | ADR-0051-C03 | Same watcher scenario asserts consume-on-completion and video policy untouched | Directory consumed after complete ingest; states forgotten | Passed 2026-12-07 |
| V04 | migration 0088 | `migrations_apply_and_seed_matches_domain_constants` (api tests/database.rs, disposable DB) | 81 embedded migrations apply cleanly | Passed 2026-12-07 |

Operational probe planned: replay an in-flight drop (copy running while scans
fire) against a disposable volume and assert zero partial-ingest reviews and zero
`source.incomplete` failures for directories that become complete. Not yet
executed; recorded as follow-up.

## 12. Related decisions and references

| Relationship | Reference | Explanation |
|---|---|---|
| refines | [ADR-0004](0004-automatic-ingest.md) | Adds the quiescence gate to the automatic-ingest scan without changing its pipeline or consumption rules |
| related | [ADR-0009](0009-storage-and-ingestion.md) | Recoverable ingestion semantics the gate must preserve |
| related | [ADR-0018](0018-ingestion-pipeline-as-built.md) | As-built pipeline description; the gate sits before it |
| related | [ADR-0050](0050-inbound-video-handling.md) | Video policy remains unchanged by the gate |

## 13. Decision authority and lifecycle history

| Date | Event | Authority | Reference / explanation |
|---|---|---|---|
| 2026-12-07 | Proposed | Coding agent on owner instruction | Defect observed during the 2026-12-07 old-library batch move |
| 2026-12-07 | Accepted | Project owner | Owner instruction in the migration session: "acting on a directory being written to is a bug and the melodee ingest engine should be modified to wait until the directory does not have a write operation ongoing" |

## 14. As-built reconstruction and outstanding decisions

This is not an as-built reconstruction; the decision is prospective and was
authorized on 2026-12-07 before the implementation change. Outstanding items:
the operational in-flight-copy probe listed in section 11 (V04 follow-up) and
cleanup of the partial-state review cases created by the pre-gate 2026-12-07
incident, which is operator-side work, not an architectural decision.