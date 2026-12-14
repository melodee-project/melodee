---
id: ADR-0083
title: "Open reviews whose source evidence vanished are closed automatically"
status: Accepted
record_kind: decision
scope: "component"
components:
  - "api"
categories:
  - "review-queue"
  - "background-processing"
  - "retention"
summary: "The daily cleanup job closes an open review as rejected once its source path has not existed for a minimum age, because no operator action can ever resolve it."
date_recorded: "2026-12-14"
date_proposed: "2026-12-14"
date_accepted: "2026-12-14"
date_rejected: null
date_superseded: null
decision_authority: "Project owner"
decision_reference: "Owner instruction in the 2026-12-14 session accepting the remediation plan item 'stale-review reaper': 'do all but 5 as 5 is good for 1.10.0'."
status_authority: "Project owner"
status_reference: "Owner instruction in the 2026-12-14 session accepting the remediation plan item 'stale-review reaper': 'do all but 5 as 5 is good for 1.10.0'."
supersedes: []
superseded_by: []
amends: []
amended_by: []
refines:
  - ADR-0052
related_adrs:
  - ADR-0052
  - ADR-0064
  - ADR-0067
  - ADR-0078
legacy_ids: []
qualification: "Accepted by the project owner on 2026-12-14. Implemented in the cleanup job and verified by the disposable-database suite (94 tests, including the new reaper test). 1.10.0 is unreleased; production has not run the reaper."
---

# ADR 0083 — Open reviews whose source evidence vanished are closed automatically

## 1. Context and problem statement

On 2026-12-13 the production review queue held 5,182 open cases. After the owner
removed the junk and pre-ADR-0056 variant rows, 2,984 remained — and measurement
showed **2,968 of them (99.5%) pointed at source paths that no longer exist**:

| Reason | Rows | Unique paths | Paths still on disk |
|---|---|---|---|
| `source.incomplete` | 2,619 | 1,425 | 0 |
| `ingest.track_title_invalid` | 194 | 99 | 0 |
| `ingest.release_title_invalid` | 95 | 72 | 0 |
| `ingest.identity_conflict` | 29 | 27 | 0 |
| `ingest.identity_ambiguous` | 47 | 25 | 16 |

A review exists so a person can decide something. When the evidence is gone there is
nothing to inspect, re-read or re-ingest, so the case is permanently unresolvable —
yet it consumes the same triage attention as a real decision. The queue therefore
degrades over time until it stops being a work list.

## 2. Requirements and decision drivers

| Requirement or constraint | Source/reference | Impact on this decision |
|---|---|---|
| Reviews must be resolvable by a human decision | review queue behaviour, ADR-0052 | Unresolvable rows are noise |
| Nothing is deleted from durable report history | ADR-0053, ADR-0067 retention habits | Close the case, keep the row and its reason |
| Closure must be attributable | ADR-0006 evidence principle | Audit row per run with counts |
| Existing cleanup runs daily and is bounded | `CleanupHandler` | Reuse it; no new schedule |
| A path may reappear (re-dropped media) | owner's re-drop workflow | Age threshold, not immediate closure |

## 3. Alternatives considered

| Alternative | Advantages | Disadvantages and risks | Disposition |
|---|---|---|---|
| Leave the queue as is | No code | 99.5% noise; operators stop reading it | Rejected |
| Delete the rows | Clean table | Destroys the record of what was reviewed and why | Rejected |
| Close on the first missing path | Simplest | Closes a review whose media was mid-move or about to be re-dropped | Rejected |
| Close after a minimum age, bounded per run, audited | Keeps history, tolerant of re-drops, attributable | A resolved-by-re-drop review inside the window still closes | **Selected** |

## 4. Decision

1. The **daily cleanup job** closes open reviews whose `source_path` no longer
   exists, bounded to **500 distinct paths per run**.
2. A review is eligible only when it is at least **7 days old**
   (`REAP_MIN_AGE_DAYS`), so a re-drop has time to arrive.
3. Closure sets `state = 'rejected'`, `resolved_at = now()` and
   `resolution_note = 'source no longer exists; closed automatically'`. The row and
   its reason code are retained, so the history of what was reviewed survives.
4. Existence is decided by the worker, which owns the mounts; the database selects
   candidates by age only. **Only `NotFound` closes a review** — a permission or
   transient error leaves it open.
5. Each run that closes anything writes one audit row
   (`review.reaped_unresolvable`) with the number closed and examined.

Out of scope: reaping reviews whose media still exists, deleting review rows,
purging audit or report history, and any change to the review lifecycle states.

## 5. Rationale

`rejected` is the honest state: no operator decided anything, and the evidence
disappeared. Keeping the row preserves the record of *why* the case existed, which
matters for understanding ingest quality later; deleting it would erase the only
trace that a dozen Tracks from a release never landed.

The age threshold and the `NotFound`-only rule are the two safety valves against
over-eager closure: media that is mid-transfer or about to be re-dropped keeps its
review, and an unreadable mount (permission, timeout) never closes anything.

Bounding the run at 500 paths per day keeps the job cheap; a large backlog drains
over a few days instead of stalling a cycle, consistent with ADR-0055's fair
truncation.

## 6. Binding architectural constraints and invariants

| Constraint ID | Required or prohibited behavior | Verification reference |
|---|---|---|
| ADR-0083-C01 | Only reviews older than `REAP_MIN_AGE_DAYS` (7) are eligible. | V01 |
| ADR-0083-C02 | Only a `NotFound` filesystem result closes a review; other errors leave it open. | V02 |
| ADR-0083-C03 | Closure MUST set `state='rejected'` with a resolution note; the row MUST NOT be deleted. | V01 |
| ADR-0083-C04 | A run MUST be bounded (≤500 distinct paths) and MUST audit the count closed. | V03 |
| ADR-0083-C05 | Reviews whose source path exists MUST NOT be closed by this mechanism. | V01 |

## 7. Consequences and trade-offs

### Positive consequences

- The queue converges on decisions a person can actually make.
- The history of what failed to ingest survives.
- No new schedule, service or table.

### Negative consequences and risks

- A review whose media is re-dropped after 7 days has already been closed; the new
  ingest creates a fresh review if it fails again.
- Operators lose the old case as a reminder that the release is missing.
- Reaping runs inside the cleanup job, so a slow mount delays that job (it is
  bounded, and the per-path stat is a single metadata call).

### Compatibility and product behavior

No API, schema or client change. Operator-visible: stale reviews close themselves
with a note; the queue shrinks to actionable items.

## 8. Security, privacy and data integrity

Nothing is deleted. Paths are read from the database and stat'd by the worker
inside its own mounts; no user input reaches the filesystem, and the reaper never
writes to a path. Only an explicit `NotFound` closes a case, so an unreadable mount
cannot silently erase a queue.

## 9. Performance, memory and operational implications

At most 500 metadata calls per day, in a job that already performs dozens of
maintenance queries. No memory growth: candidates are a bounded `Vec<String>`.

## 10. Implementation, migration and recovery

- `api/src/store/review.rs`: `REAP_MIN_AGE_DAYS`, `REAP_BATCH`,
  `reaper_candidates` (age-filtered paths) and `reap_unresolvable` (close + note).
- `api/src/job_handlers.rs`: `reap_unresolvable_reviews` inside `CleanupHandler`,
  stat'ing candidates and auditing the outcome.
- No migration, no new job kind, no schema change.
- Recovery: closure is a state change, reversible by an operator resolving or
  re-opening the case (the row is intact).

## 11. Verification and architectural fitness

| Verification ID | Constraint(s) | Test/check or review method | Expected result | Evidence/status |
|---|---|---|---|---|
| V01 | C01, C03, C05 | `api/tests/database.rs::stale_reviews_with_missing_sources_are_reaped_not_resolved` | only the aged row is a candidate; it becomes `rejected` with the note; the recent row stays `open` | Passed |
| V02 | C02 | code review of `reap_unresolvable_reviews` (only `ErrorKind::NotFound` collects a path) | other errors leave the review open | Passed (review) |
| V03 | C04 | `REAP_BATCH = 500`, audit row written when `reaped > 0` | bounded and attributable | Passed (review) |
| V04 | all | `make -C api test-database` (94 tests) and `make -C api prechecks` | suites pass | Passed |

## 12. Related decisions and references

| Relationship | Reference | Explanation |
|---|---|---|
| Refines | [ADR-0052](0052-membership-variant-conflict-review.md) | Adds a terminal state for reviews whose evidence is gone |
| Related | [ADR-0067](0067-drop-janitor-signature-bound-processing-receipts.md) | The other drop/review hygiene mechanism; this one is database-side |
| Related | [ADR-0078](0078-junk-source-deletion-on-ingest.md) | Junk deletion prevents many of these reviews from being created |
| Related | [ADR-0064](0064-auto-ingest-cleans-up-ingested-release-directories.md) | Consumption is what removes the evidence that reviews point at |
| Evidence | `design/evidence/2026-12-13-junk-source-deletion.md` | The measurement of the stale queue |

## 13. Decision authority and lifecycle history

| Date | Event | Authority | Reference / explanation |
|---|---|---|---|
| 2026-12-14 | Proposed | Session (agent-authored) | Written from the stale-queue measurement |
| 2026-12-14 | Accepted | Project owner | Owner accepted the remediation plan item: "do all but 5 as 5 is good for 1.10.0" |

## 14. As-built reconstruction and outstanding decisions

Not an as-built reconstruction.

Open follow-up: the 2,968 rows that are already stale on production are not
reaped retroactively by this record; the first cleanup run after 1.10.0 deploys
will close up to 500 per day unless the owner prefers a one-time bulk closure.
