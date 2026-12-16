---
id: ADR-0091
title: "Empty inbound directories are removed during ingestion scans"
status: Accepted
record_kind: decision
scope: "component"
components:
  - "api"
categories:
  - "ingestion"
  - "automation"
  - "storage"
summary: "Automatic-ingestion scans delete truly empty directories under the watched drop bottom-up, bounded and fail-closed, while keeping the drop root, hidden trees and non-empty parents."
date_recorded: "2026-12-16"
date_proposed: "2026-12-16"
date_accepted: "2026-12-16"
date_rejected: null
date_superseded: null
decision_authority: "Project owner"
decision_reference: "Owner instruction in the 2026-12-16 session: 'also empty directories discoverd during process/ingestion runs/jobs should automatically get deleted'"
status_authority: "Project owner"
status_reference: "Same owner instruction of 2026-12-16."
supersedes: []
superseded_by: []
amends: []
amended_by: []
refines:
  - ADR-0004
  - ADR-0067
related_adrs:
  - ADR-0064
  - ADR-0084
legacy_ids: []
qualification: "Accepted by the project owner on 2026-12-16. Implemented in the automatic-ingest scan with unit and disposable-database suite coverage. Not released."
---

# ADR 0091 — Empty inbound directories are removed during ingestion scans

## 1. Context and problem statement

Automatic ingestion walks the watched inbound drop tree and only enqueues
directories that contain audio. Directories that never contain media, or that
become empty after cleanup/consumption, remain in the drop: ADR-0067 classifies
truly empty directories, but its destructive cleanup is gated behind the
opt-in `MELODEE_DROP_JANITOR_ENFORCE` mode, which production keeps off. The
owner expects empty directories discovered during ingestion jobs to leave the
drop automatically, without waiting for an operator or an enforce rollout.

## 2. Requirements and decision drivers

| Requirement or constraint | Source/reference | Impact on this decision |
|---|---|---|
| Empty directories found during ingestion runs/jobs are deleted automatically | Owner instruction 2026-12-16 | Automatic-ingest scan performs bounded empty-directory cleanup every run |
| Never blanket-delete or touch content | [ADR-0064](0064-auto-ingest-cleans-up-ingested-release-directories.md); [ADR-0050](0050-inbound-video-handling.md) | Only a directory that is still truly empty (`remove_dir` succeeds on an empty dir) is removed |
| Drop root and hidden/consumed state are protected | [ADR-0004](0004-automatic-ingest.md) C06; [ADR-0067](0067-drop-janitor-signature-bound-processing-receipts.md) | Drop root is not visited; hidden entries and `.consumed` are skipped |
| Fail closed on unreadable/symlinked paths | [ADR-0047](0047-inbound-sibling-of-volume.md) | Symlinks, unreadable entries and permission failures are left untouched |
| Keep janitor enforce gating unchanged for all other residue | [ADR-0067](0067-drop-janitor-signature-bound-processing-receipts.md) | Only empty-dir cleanup is added to the ingestion scan; other janitor actions remain opt-in |

## 3. Alternatives considered

| Alternative | Advantages | Disadvantages and risks | Disposition |
|---|---|---|---|
| Rely on the drop janitor enforce mode | Existing classifier | Production enforce remains off; empty directories persist | Rejected |
| Delete every media-free directory in the scan | Simpler | Violates no-blanket-delete; could delete video-only or unprocessed sidecar/artwork directories | Rejected |
| Remove only directories that `remove_dir` confirms are empty, bottom-up, after the scan walk | No content risk; no new deletion path | Needs bounded visited-directory tracking | Selected |
| Delete only on consumption | Event-driven | Misses empty directories that never had audio or were left by other tools | Rejected |

## 4. Decision

The automatic-ingest scan records every visible directory it visits below the
drop root and, after the bounded walk, sorts those paths deepest-first. For each
path it refuses symlinks and non-directories, opens the directory, and calls
`remove_dir` only when `read_dir` yields no entries at all. A directory holding
any file or hidden entry is never empty and is left alone; a parent becomes
eligible only when its child was the last entry and it is processed later in the
same deepest-first pass. At most 1,000 directories are removed per scan; the
count is reported in the `ingest.auto.scan` audit log as `emptyDirsRemoved`.

The drop root, hidden directories (including `.consumed`), symlinks,
storage-volume marker directories (non-empty) and directories with any content
are never removed. Failure to inspect or remove a path is ignored fail-closed and
retried on a later scan. The drop-janitor report-only/enforce behavior for other
residue is unchanged.

## 5. Rationale

Using `remove_dir` on a directory that `read_dir` just reported empty makes the
operation inherently content-safe: the filesystem refuses to delete a directory
if any entry appeared concurrently. Running the bounded pass inside the existing
one-minute watcher scan means empty directories disappear during normal
ingestion without enabling the broader janitor deletion mode or adding a new
job, service or contract surface.

## 6. Binding architectural constraints and invariants

| Constraint ID | Required or prohibited behavior | Verification reference |
|---|---|---|
| ADR-0091-C01 | A watched scan MUST remove truly empty directories below the drop root bottom-up, bounded per scan, without deleting any non-empty directory. | V01 |
| ADR-0091-C02 | The drop root, hidden directories (including `.consumed`), symlinks and storage-marker directories MUST NOT be removed. | V01 |
| ADR-0091-C03 | Unreadable, non-directory or concurrently changed paths MUST fail closed and remain for a later scan. | V01, V02 |
| ADR-0091-C04 | The scan audit/log MUST report the number of empty directories removed as `emptyDirsRemoved`. | V01 |
| ADR-0091-C05 | Drop-janitor enforce gating for non-empty residue MUST remain unchanged. | V03 |

## 7. Consequences and trade-offs

### Positive consequences

- Empty trees left by completed consumption, other tools or interrupted copies
  disappear automatically during the normal ingestion cadence.
- No new job, migration, API change or operator flag is required.

### Negative consequences and risks

- A directory that is intentionally empty and expected to be populated later
  will be removed within one scan. Operators should drop completed content, as
  the drop-discipline rule already requires; a later copy recreates the path.
- The scan tracks visible visited directories in memory; bounded by the existing
  per-scan entry budget.

### Compatibility and product behavior

No API contract, schema or CLI change. The scan audit gains `emptyDirsRemoved`.
Manual ingestion does not run the scan cleanup; automatic ingestion does.

## 8. Security, privacy and data integrity

Deletion is limited to paths inside the resolved drop tree, skips hidden and
symlinked entries, and uses the non-recursive `remove_dir` syscall, which fails
if any entry exists. No file bytes are read or deleted by this path. Path
resolution reuses the existing inbound-root and symlink-refusal helpers.

## 9. Performance, memory and operational implications

One extra `read_dir` probe and `remove_dir` attempt for each visited directory;
bounded to the existing scan entry budget and at most 1,000 removals per scan.
No database work. The scan audit and log include `emptyDirsRemoved`.

## 10. Implementation, migration and recovery

- `api/src/job_handlers.rs` (`scan_auto_ingest_drop_with_policy`): track visited
  visible directories, deepest-first empty check/removal, `AutoIngestScan.
  empty_dirs_removed`, audit/log field.
- No migration. Recreated directories are discovered normally. Removed empty
  directories contain no recoverable content by definition.

## 11. Verification and architectural fitness

| Verification ID | Constraint(s) | Test/check or review method | Expected result | Evidence/status |
|---|---|---|---|---|
| V01 | C01, C02, C03, C04 | `api/src/job_handlers.rs` unit test `scan_removes_truly_empty_directories_but_keeps_root_hidden_and_parents` | Nested empty dirs removed bottom-up; non-empty parent, hidden empty dir, album and drop root kept; count reported | Passed |
| V02 | C03 | Existing scan symlink/unsafe path tests plus code review | Symlinks and unreadable paths skipped; no traversal outside drop | Passed |
| V03 | C05 | Existing drop-janitor report-only/enforce suite (unchanged) | Janitor enforce gating unchanged for non-empty residue | Passed |

## 12. Related decisions and references

| Relationship | Reference | Explanation |
|---|---|---|
| Refines | [ADR-0004](0004-automatic-ingest.md) | Adds empty-directory cleanup to the watcher scan behavior |
| Refines | [ADR-0067](0067-drop-janitor-signature-bound-processing-receipts.md) | Implements the existing "empty directories are always deleted" requirement within the ingestion scan while preserving enforce gating for other residue |
| Related | [ADR-0064](0064-auto-ingest-cleans-up-ingested-release-directories.md) | Ancestor cleanup removes media-free release parents after consumption |
| Related | [ADR-0084](0084-inbound-drop-resolution-outcomes.md) | Drop resolution outcomes remain release-scoped |
| Evidence | `api/src/job_handlers.rs` | Implementation and unit verification |

## 13. Decision authority and lifecycle history

| Date | Event | Authority | Reference / explanation |
|---|---|---|---|
| 2026-12-16 | Proposed | Session (agent-authored) | Written from the owner's instruction that empty directories discovered during process/ingestion runs/jobs be deleted automatically |
| 2026-12-16 | Accepted | Project owner | Owner instruction: "also empty directories discoverd during process/ingestion runs/jobs should automatically get deleted" |

## 14. As-built reconstruction and outstanding decisions

Not an as-built reconstruction. Open follow-up: the drop janitor still reports
empty directories when enforce mode is off; the watcher removes them first, so
this does not strand content in normal operation.
