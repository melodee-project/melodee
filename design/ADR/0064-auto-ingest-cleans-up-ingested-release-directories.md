---
id: ADR-0064
title: "Automatic ingestion cleans up fully ingested release directories"
status: Accepted
record_kind: decision
scope: component
components:
  - api
categories:
  - ingestion
  - storage
  - background-processing
summary: "After a watched directory is fully ingested and consumed, the watcher also consumes ancestor release directories whose remaining subtree holds no audio or video, so multi-disc releases leave no artwork-only residue in the drop."
date_recorded: "2026-12-11"
date_proposed: "2026-12-11"
date_accepted: "2026-12-11"
date_rejected: null
date_superseded: null
decision_authority: "Project owner"
decision_reference: "Owner instruction in the 2026-12-11 session: when Melodee ingests all usable files from a release sub-directory it cleans up and deletes the release sub-directory; directories that have tracks in them and were processed are cleaned up, and the watcher never blanket-deletes the drop because other inbound utilities create files there."
status_authority: "Project owner"
status_reference: "Owner instruction in the 2026-12-11 session selecting this direction."
supersedes: []
superseded_by: []
amends: []
amended_by: []
refines: []
related_adrs:
  - ADR-0004
  - ADR-0009
  - ADR-0018
  - ADR-0047
  - ADR-0050
  - ADR-0051
legacy_ids: []
qualification: "Accepted on owner direction the same day it was recorded. Implemented in the automatic-ingest watcher with unit and disposable-DB coverage; real-corpus qualification of the production drop remains separate."
---

# ADR 0064 — Automatic ingestion cleans up fully ingested release directories

## 1. Context and problem statement

[ADR-0004](0004-automatic-ingest.md) makes the auto-ingest watcher consume a
watched directory once its ingest job has committed one Track per discovered
audio file: the directory is renamed out of the drop tree into the hidden
`.consumed` area and deleted, and *empty* parent directories left behind are
pruned ([ADR-0018](0018-ingestion-pipeline-as-built.md) C11 records the same
custody rule).

Operator drops are routinely laid out as a release directory containing
`Disc 01/`, `Disc 02/` sub-directories plus artwork and utility metadata at
the release root (`cover.jpg`, `.blackbeard.provenance.json` from the
downloader that stages the drop). The watcher scan descends through the
release root because it holds no direct audio, and emits one candidate per
audio-bearing sub-directory. Each disc directory is ingested and consumed
independently, and the post-consume prune finds the release root *not empty*
because the artwork and utility files remain. The release root itself is
never a candidate (it holds no direct audio), so nothing ever consumes it:
every multi-disc release leaves an artwork-only directory behind in the
production drop. The 2026-12-11 production observation found three such
residue directories in `/incoming/complete` after their disc directories had
been ingested and consumed.

The owner requires that a release sub-directory whose usable files were all
ingested be cleaned up and deleted, while other inbound utilities continue to
create files in the same drop: the watcher must never blanket-delete the drop
tree. Without a decision, multi-disc releases keep accumulating empty-of-audio
residue directories that an operator must delete by hand.

## 2. Requirements and decision drivers

| Requirement or constraint | Source/reference | Impact on this decision |
|---|---|---|
| A release sub-directory with all usable files ingested is deleted | Owner instruction 2026-12-11 | Ancestor cleanup after consumption |
| No blanket deletion of the drop; other utilities create files there | Owner instruction 2026-12-11 | Cleanup is bounded to ancestors of consumed directories and stops at any remaining media |
| Consume only after full commit | [ADR-0004](0004-automatic-ingest.md) C04, [ADR-0018](0018-ingestion-pipeline-as-built.md) C11 | Cleanup runs only after the candidate consumption succeeded; every Track under the ancestor was committed by the child jobs |
| Never partially delete an unwritable tree | [ADR-0004](0004-automatic-ingest.md) C05 | Ancestors leave through the same rename-then-delete mechanism and the `.consumed` purge |
| The drop root is never consumed | [ADR-0004](0004-automatic-ingest.md) C06 | The ancestor walk stops below the drop root |
| Video-only material is never deleted by the watcher | [ADR-0050](0050-inbound-video-handling.md) C01 | A remaining video file blocks ancestor cleanup |
| Unchanged-signature acceptance governs consumption | [ADR-0051](0051-auto-ingest-quiescence-gate.md) | Cleanup inherits the existing accepted-state gate; it never runs on first sighting or on a changed tree |
| Inbound root is the volume sibling | [ADR-0047](0047-inbound-sibling-of-volume.md) | Ancestor paths stay inbound-relative and symlink-refusing |

## 3. Alternatives considered

| Alternative | Advantages | Disadvantages and risks | Disposition |
|---|---|---|---|
| Keep current behaviour; operator deletes residue by hand | No new deletion code | Operator toil; the owner explicitly expects automatic cleanup | Rejected |
| Delete every directory in the drop that holds no audio | Simple; also clears first-sighting residue | Blanket deletion of other utilities' image-only directories; violates the owner's no-blanket-delete constraint and [ADR-0050](0050-inbound-video-handling.md) C01 for video-only material | Rejected |
| Treat a media-bearing parent as one candidate and ingest the whole release tree in one job | One release, one job, one consumption | Changes ingest granularity, release grouping and review semantics established by [ADR-0004](0004-automatic-ingest.md)/[ADR-0018](0018-ingestion-pipeline-as-built.md); large contract-adjacent behaviour change | Rejected |
| Consume ancestors of a consumed directory when their remaining subtree holds no audio or video | Bounded, fail-closed, never touches untouched directories; matches the owner's expectation | Slightly more deletion surface than empty-parent pruning | Selected |

## 4. Decision

The automatic-ingest watcher extends post-consumption cleanup from empty
parents to media-free release ancestors. After a watched directory has been
fully ingested and renamed out of the drop tree (the existing
[ADR-0004](0004-automatic-ingest.md) consumption), the scan walks the
inbound-relative ancestor chain of the consumed directory up to, but not
including, the drop root. Each ancestor is consumed through the same
rename-into-`.consumed`-then-delete mechanism when and only when its remaining
bounded subtree contains no audio file and no video file: every Track it
accounted for has already been committed by the child ingest jobs, and only
non-media residue (artwork, sidecars, downloader metadata) remains.

The walk stops at the first ancestor that still holds audio or video, that
cannot be resolved inside the inbound root, or that cannot be moved. Ancestors
above a stopping point are never touched. The drop root itself is never
consumed. Symlinked ancestors are never followed. An unreadable or over-bound
subtree fails closed: it counts as media-bearing and stops the walk. A
consumed ancestor's `auto_ingest_album_state` row, if one exists, is deleted so
a later re-drop of the same path is discovered again, mirroring the consumed
candidate's state rule. The scan audit and log record the ancestor cleanup
counts and the first failure reason.

What is explicitly unchanged: the consumption gate (one committed Track per
discovered audio file, unchanged accepted signature), the quiescence gate of
[ADR-0051](0051-auto-ingest-quiescence-gate.md), the video-only skip and
video-deletion policy of [ADR-0050](0050-inbound-video-handling.md), manual
ingestion behaviour, and the OpenAPI contract. Like [ADR-0050](0050-inbound-video-handling.md),
this record does not rewrite the Accepted consumption records it extends; it
records the owner-authorized extension.

## 5. Rationale

Ancestor cleanup is the narrowest rule that satisfies the owner's expectation:
it deletes exactly the directories that a fully ingested release left behind,
and nothing else. The no-audio-no-video condition is a conservative proof that
no ingestible content remains: audio would have been discovered and enqueued by
the scan, and video is protected by the [ADR-0050](0050-inbound-video-handling.md)
policy, so a media-free ancestor can only hold residue. Reusing the existing
rename-then-delete consumption mechanism preserves every custody property
(never partially deleted, fail-closed on permissions, deferred purge) without a
second deletion path. Walking upward one ancestor at a time and stopping at the
first media-bearing directory guarantees that other utilities' directories and
unprocessed releases inside the same drop tree are never reached.

## 6. Binding architectural constraints and invariants

| Constraint ID | Required or prohibited behavior | Verification reference |
|---|---|---|
| ADR-0064-C01 | After a watched directory is consumed, ancestor directories between it and the drop root MUST be consumed only when their remaining bounded subtree holds no audio file and no video file. | V01, V02 |
| ADR-0064-C02 | The ancestor walk MUST stop at the first ancestor that holds media, cannot be resolved inside the inbound root, or cannot be moved; ancestors above the stop MUST NOT be touched. | V02, V03 |
| ADR-0064-C03 | The drop root MUST NOT be consumed by ancestor cleanup. | V02 |
| ADR-0064-C04 | An unreadable or over-bound ancestor subtree MUST fail closed (count as media-bearing); symlinks MUST NOT be followed or consumed. | V03 |
| ADR-0064-C05 | Ancestor cleanup MUST run only after the candidate directory's own consumption succeeded (renamed out of the drop); a failed candidate consumption MUST NOT trigger cleanup. | V04 |
| ADR-0064-C06 | The scan audit and log MUST report ancestor cleanup counts and the first failure reason. | V04 |

## 7. Consequences and trade-offs

### Positive consequences

- Multi-disc and nested releases leave no artwork-only residue in the drop;
  the drop holds only pending work, as [ADR-0004](0004-automatic-ingest.md)
  intends.
- Operator deletion toil for consumed releases disappears; other utilities
  keep full use of the drop tree.

### Negative consequences and risks

- Releases whose residue includes video files are not cleaned up automatically;
  the operator removes them (consciously accepted to protect video-only
  material per [ADR-0050](0050-inbound-video-handling.md) C01).
- The deletion surface grows from candidate directories to their media-free
  ancestors. Mitigation: the same guarded rename mechanism, fail-closed walks,
  and the hard stop at any media-bearing directory.
- Directories already left behind by earlier behaviour are not reached by this
  change (nothing consumes them); they need one-time operator cleanup.

### Compatibility and product behavior

- No API contract change; no schema change; no CLI or UI surface change.
- Unattended appliance behaviour extends: fully ingested release directories
  now fully leave the drop. The change is forward-only — residue created
  before it is not retroactively removed.

## 8. Security, privacy and data integrity

Cleanup stays inside the inbound root by construction: every ancestor path is
validated inbound-relative, resolved without following symlinks out of the root,
and refused outside the drop subtree. Only directories whose subtree is proven
media-free are deleted, so no ingestible content and no video material can be
destroyed by this path. Filesystem failures leave directories untouched and
report an actionable reason, preserving the [ADR-0009](0009-storage-and-ingestion.md)
source-custody recovery model. No secrets, credentials or trust boundaries are
affected.

## 9. Performance, memory and operational implications

The ancestor walk is bounded by the same depth limit as the scan and visits one
directory chain per consumed candidate; the media check reuses the scan's
bounded, entry-capped subtree walk. Cost is negligible against the existing
per-candidate consumption work. Observability: the `ingest.auto.scan` audit
entry and info log gain `ancestorsRemoved`, `ancestorsDeferred`, `pruneFailed`
and `pruneReason` fields; documentation of the audit schema is updated in the
same change.

## 10. Implementation, migration and recovery

Implementation lives in the API watcher
(`api/src/job_handlers.rs`): the post-consume prune becomes a media-aware
ancestor cleanup that reuses the guarded move-and-purge mechanism, and the scan
handler accounts for it in audit, log and state cleanup. There is no migration
and no configuration. Recovery: an interrupted ancestor cleanup leaves the
moved tree in `.consumed`, where the existing bounded purge retries it; a
failed move leaves the directory untouched in the drop, reported with a
reason. Rollback is a revert of the watcher change; no stored state depends on
the new behaviour.

## 11. Verification and architectural fitness

| Verification ID | Constraint(s) | Test/check or review method | Expected result | Evidence/status |
|---|---|---|---|---|
| V01 | ADR-0064-C01 | Unit test: consume one disc of a two-disc release with artwork residue; the release root survives while the other disc holds audio, and is consumed after the last disc | Release root deleted only when media-free | `job_handlers` unit tests |
| V02 | ADR-0064-C01, C02, C03 | Unit test: ancestor walk stops at media-bearing ancestors and never at the drop root; end-to-end watcher test consumes a multi-disc drop | Untouched directories remain; drop root remains | `job_handlers` unit tests; `tests/ingest.rs` watcher scenario |
| V03 | ADR-0064-C04 | Unit test: video residue blocks cleanup; symlinked/unresolvable ancestors are refused | Cleanup stops; source kept | `job_handlers` unit tests |
| V04 | ADR-0064-C05, C06 | Disposable-DB watcher scenario asserts audit/log fields and that a kept-source disc blocks cleanup | Audit reports ancestor counts and reason | `tests/ingest.rs`; `api/tests/auto_ingest.rs` suite |

## 12. Related decisions and references

| Relationship | Reference | Explanation |
|---|---|---|
| Related | [ADR-0004](0004-automatic-ingest.md) | Governs watcher discovery, consumption and the empty-parent prune this record extends |
| Related | [ADR-0018](0018-ingestion-pipeline-as-built.md) | As-built custody rule (C11) for post-ingest consumption; extended, not rewritten, here |
| Related | [ADR-0050](0050-inbound-video-handling.md) | Video-only material is never deleted by the watcher; its C01 shapes the media-free condition |
| Related | [ADR-0051](0051-auto-ingest-quiescence-gate.md) | Quiescence gate consumed cleanup inherits |
| Related | [ADR-0047](0047-inbound-sibling-of-volume.md) | Inbound-root resolution used by the ancestor walk |
| Related | [ADR-0009](0009-storage-and-ingestion.md) | Source custody and recoverable deletion model |

## 13. Decision authority and lifecycle history

| Date | Event | Authority | Reference / explanation |
|---|---|---|---|
| 2026-12-11 | Proposed and Accepted | Project owner | Owner instruction in the 2026-12-11 session: ingested release sub-directories are cleaned up and deleted; processed directories with tracks are cleaned up; no blanket deletion because other inbound utilities create files in the drop. |

## 14. As-built reconstruction and outstanding decisions

This is not an as-built reconstruction; it is an ordinary accepted decision
record. One follow-up remains outside this record: residue directories created
by the previous behaviour in the production drop are not reached by the new
code and need a one-time operator cleanup. No other unresolved decisions.