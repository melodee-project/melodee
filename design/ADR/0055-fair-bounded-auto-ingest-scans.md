---
id: ADR-0055
title: "Fair bounded auto-ingest scans"
status: Accepted
record_kind: decision
scope: component
components:
  - api
categories:
  - background-processing
  - ingestion
summary: "Watcher scan budgets bound per-scan work but truncate fairly instead of failing the whole scan, so a drop tree larger than one scan's budget keeps ingesting instead of stalling entirely."
date_recorded: "2026-12-08"
date_proposed: "2026-12-08"
date_accepted: "2026-12-12"
date_rejected: null
date_superseded: null
decision_authority: "Project owner"
decision_reference: "Owner instruction in the 2026-12-12 session: all ADRs are approved and any remaining Proposed records must be marked Accepted."
status_authority: "Project owner"
status_reference: "Owner instruction in the 2026-12-12 session: all ADRs are approved and any remaining Proposed records must be marked Accepted."
supersedes: []
superseded_by: []
amends: []
amended_by: []
refines: []
related_adrs:
  - ADR-0009
legacy_ids: []
qualification: "Accepted by the project owner on 2026-12-12. Fair truncating auto-ingest scan budgets are implemented and shipped in API 1.4.8; the owner directed this behavior after the all-or-nothing scan bounds stalled the library migration."
---

# ADR 0055 — Fair bounded auto-ingest scans

## 1. Context and problem statement

The auto-ingest watcher (`api/src/job_handlers.rs`) bounds each scan with two
hard ceilings: at most `AUTO_INGEST_MAX_ALBUMS` (1,000) release directories
emitted per scan and at most `AUTO_INGEST_MAX_ENTRIES` directory entries
visited. Historically both returned `Err("job.scan.limit")`, failing the whole
scan job.

During the 2026-12-07/08 full-library migration the drop tree grew to roughly
175,000 entries and thousands of undiscovered release directories. Every scan
then failed at the 1,000-candidate ceiling within ~100 ms, requeued forever,
and no release was ingested at all overnight despite batches moving into the
drop. The same failure had occurred the previous night; the owner identified
the fixed ceilings as a significant scalability design problem on 2026-12-08.

The underlying defect is not the existence of bounds — a synchronous scan in a
job worker needs a bound so one pathological tree cannot hold a worker slot or
memory indefinitely — but the all-or-nothing failure mode and the fact that
every scan re-walks the entire tree.

## 2. Requirements and decision drivers

| Requirement or constraint | Source/reference | Impact on this decision |
|---|---|---|
| Per-scan work must stay bounded | Job worker lease/timeout model | Budgets remain |
| A tree larger than one budget must still ingest | Owner observation 2026-12-08 (overnight stall) | Budgets may not fail the scan |
| Discovered releases must be enqueued promptly | Migration batch flow | Truncated scans must emit what they found |
| Ingested candidates are tracked per-directory | `auto_ingest_album_state` signatures | Continuation works without a cursor |

## 3. Alternatives considered

| Alternative | Advantages | Disadvantages and risks | Disposition |
|---|---|---|---|
| Keep all-or-nothing failure, raise ceilings | Minimal change | Ceilings are eventually exceeded by any growing tree; failure mode remains | Rejected |
| Resumable scan cursor (persisted walk stack) | Bounded work, exact continuation | New state table, stack serialization, recovery complexity | Not recommended now |
| Fair truncation: emit found candidates, stop, continue next scan | Bounded per-scan work; guaranteed progress; no new state | Full-tree cycle time = tree size / budget | Recommended |

## 4. Decision

Accepted (owner-approved correction of the scalability defect; the behavioral
direction was owner-directed):

1. Reaching `AUTO_INGEST_MAX_ALBUMS` or `AUTO_INGEST_MAX_ENTRIES` MUST NOT
   fail the scan. The scan emits the candidates found so far, records
   `truncated = true` on the scan result, and stops the walk.
2. `AUTO_INGEST_MAX_ENTRIES` is raised to 4,000,000 so the entry bound covers
   the largest drop the migration produces; the album budget (1,000) remains
   the per-scan candidate budget.
3. The next scan continues the tree: candidates already emitted have
   `auto_ingest_album_state` rows and are skipped, so the backlog drains
   fairly across successive scans.
4. Video-deletion sub-walks keep their own bounded behavior (a failed policy
   skips the candidate, never the scan).
5. Out of scope: persisted scan cursors, event-driven (inotify) discovery,
   skipping already-consumed subtrees.

## 5. Rationale

Fair truncation converts a fatal bound into a scheduling parameter: per-scan
work stays bounded, progress is guaranteed, and the existing per-directory
signature state provides continuation for free. It fixes the observed stall
with a small, auditable change; a resumable cursor is unnecessary at this
scale and can be added later if cycle time ever matters.

## 6. Binding architectural constraints and invariants

| Constraint ID | Required or prohibited behavior | Verification reference |
|---|---|---|
| ADR-0055-C01 | A scan reaching either budget MUST return success with its found candidates and `truncated = true` | V01, V03 |
| ADR-0055-C02 | Emitted candidates MUST be enqueued and recorded so later scans skip them | V02 |
| ADR-0055-C03 | Per-scan work MUST remain bounded by the budgets | V01 |

## 7. Consequences and trade-offs

### Positive consequences

- Large drop trees ingest continuously instead of stalling entirely.
- The failure mode that stalled the migration cannot recur from budget
  overflow.

### Negative consequences and risks

- A tree with more candidates than one budget discovers later candidates only
  on subsequent scans (cycle time = candidates / budget × scan period);
  accepted for this product's scale.
- `truncated` scans make candidate order within one scan budget-dependent;
  candidates are sorted by path, so emission order is deterministic.

### Compatibility and product behavior

No wire contract change. Ingestion resumes for large trees; behavior of trees
smaller than the budgets is unchanged.

## 8. Security, privacy and data integrity

No new trust boundary; scan bounds remain a resource-safety mechanism.
Candidate enqueues keep the existing signature deduplication and job fencing.

## 9. Performance, memory and operational implications

Per-scan entry walk remains bounded by `AUTO_INGEST_MAX_ENTRIES`; a truncated
scan costs at most the budget. Operators see an info log when a scan truncates.

## 10. Implementation, migration and recovery

Change confined to `api/src/job_handlers.rs` (scan loop + result field). No
schema change; rollback is reverting the commit. Shipped in API 1.4.8.

## 11. Verification and architectural fitness

| Verification ID | Constraint(s) | Test/check or review method | Expected result | Evidence/status |
|---|---|---|---|---|
| V01 | C01, C03 | Auto-ingest suite under disposable cluster; production scan jobs | Scans succeed on oversized trees; budget bounded | Planned; production observed post-1.4.8 |
| V02 | C02 | Production: candidates enqueued, state rows written, catalog count grows | Ingest progresses | Planned |
| V03 | C01 | Code review of scan loop | No `Err` on budget overflow | Passed (review) |

## 12. Related decisions and references

| Relationship | Reference | Explanation |
|---|---|---|
| related | [ADR-0009](0009-storage-and-ingestion.md) | Storage and ingestion boundaries |
| related | migration `api/migrations/0076_auto_ingest.sql` | Watcher drop and album-state model this record changes the bounds of |
| requirement | Owner observation 2026-12-08 | Overnight stall identified as scalability defect |

## 13. Decision authority and lifecycle history

| Date | Event | Authority | Reference / explanation |
|---|---|---|---|
| 2026-12-08 | Proposed | Coding agent on owner instruction | Owner identified the fixed ceilings as a design problem after the migration stall; fair-truncation correction presented for acceptance |
| 2026-12-12 | Accepted | Project owner | Owner instruction: all ADRs are approved. |

## 14. As-built reconstruction and outstanding decisions

Not an as-built reconstruction. Accepted 2026-12-12; a possible future
resumable-cursor refinement remains if scan cycle time ever matters.