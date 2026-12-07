---
id: ADR-0050
title: "Inbound video handling for automatic ingestion"
status: Accepted
record_kind: decision
scope: cross-component
components:
  - api
  - distribution
categories:
  - ingestion
  - storage
  - configuration
summary: "The watched inbound drop ignores directories that contain videos and no music, and deletes video files from music-bearing directories under a default-true configuration."
date_recorded: "2026-12-06"
date_proposed: "2026-12-06"
date_accepted: "2026-12-06"
date_rejected: null
date_superseded: null
decision_authority: "Project owner"
decision_reference: "Owner instruction in the 2026-12-06 session: a watched directory with videos and no music must be ignored, and video files must be deleted from directories that also contain music, controlled by a configuration defaulting to true."
status_authority: "Project owner"
status_reference: "Owner instruction in the 2026-12-06 session."
supersedes: []
superseded_by: []
amends: []
amended_by: []
refines: []
related_adrs:
  - ADR-0004
  - ADR-0009
  - ADR-0018
legacy_ids: []
qualification: "Accepted 2026-12-06. Implemented in the automatic-ingest watcher with unit coverage for skip, delete, policy-disabled and safety cases. No real-corpus or production ingestion qualification is claimed."
---

# ADR 0050 — Inbound video handling for automatic ingestion

## 1. Context and problem statement

The automatic-ingest watcher classifies only six audio extensions and silently
ignores every other file. Operators drop folders that may contain concert videos,
bonus clips or video-only material. The owner requires two rules for the watched
drop:

1. a directory that contains videos but no music anywhere beneath it is ignored
   and skipped; and
2. a directory that contains both videos and music has all its video files
   deleted, controlled by a configuration that defaults to `true`.

The existing watcher has no video classification. Mixed folders are currently
deleted in full only after a successful ingest consumes the whole directory, so
videos from folders that fail or wait in review remain. The new rule deliberately
deletes videos before ingestion.

This narrows the accepted "commit-before-delete" custody expectation recorded in
the automatic-ingest and ingestion-pipeline records: only identified video files
may be deleted before a successful commit, never audio, sidecars or unknown
files. This record does not rewrite those Accepted records; it records the
owner-authorized exception.

## 2. Requirements and decision drivers

| Requirement or constraint | Source/reference | Impact on this decision |
|---|---|---|
| Video-only directories are ignored | Owner instruction 2026-12-06 | Prune the subtree without enqueuing or deleting |
| Videos in music-bearing directories are deleted | Owner instruction 2026-12-06 | Recursive video removal under a candidate |
| Configuration defaults to true | Owner instruction 2026-12-06 | `MELODEE_AUTO_INGEST_DELETE_VIDEOS=true` |
| Never delete audio or non-video sidecars | [ADR-0004](0004-automatic-ingest.md), [ADR-0018](0018-ingestion-pipeline-as-built.md) | Extension allowlist and hidden/symlink guards |
| Bounded, fenced filesystem work | [ADR-0009](0009-storage-and-ingestion.md) | Depth/entry bounds and safe path resolution |
| Observable operation | ADR-0004/ADR-0018 audit requirements | Per-scan video counts in audit and logs |

## 3. Alternatives considered

| Alternative | Advantages | Disadvantages and risks | Disposition |
|---|---|---|---|
| Ignore all non-audio files, including videos | No deletion risk | Does not satisfy the owner's cleanup requirement | Rejected |
| Delete videos only after successful ingest consumption | Preserves commit-before-delete | Videos remain for failed/review folders; does not satisfy the requirement | Rejected |
| Delete every non-audio file in a mixed folder | Simple | Destroys artwork, cue sheets, NFO and unknown operator files | Rejected |
| Extension-based video classification with explicit skip/delete rules | Predictable, bounded, matches audio classification | Extension is not a codec proof; a mislabeled file can be missed | Selected |

## 4. Decision

The automatic-ingest watcher classifies video files by a conservative extension
list (`3g2`, `3gp`, `avi`, `divx`, `flv`, `m2ts`, `m4v`, `mkv`, `mov`, `mp4`,
`mpeg`, `mpg`, `ogv`, `ts`, `vob`, `webm`, `wmv`, `xvid`). `.m4a` remains audio.

- A directory with at least one direct video file and no audio anywhere in its
  bounded subtree is skipped without descending, enqueuing or deleting.
- A directory selected as a release candidate (at least one direct, non-empty
  audio file) has every non-hidden regular video file beneath it deleted when
  the delete policy is enabled, before its signature and audio count are
  computed.
- `MELODEE_AUTO_INGEST_DELETE_VIDEOS` (documented default `true`) controls the
  mixed-folder deletion. It is parsed strictly; an invalid value is a startup
  error. The policy applies only to the automatic watcher, not to a manually
  selected ingest source.
- Hidden files, symlinks and files outside the resolved drop subtree are never
  deleted. The walk is bounded by the existing scan depth and entry limits.
- A deletion failure skips that candidate for the current scan, keeps the
  source, and is retried on the next scan. The scan audit records
  `deleteVideos`, `videoFilesDeleted`, `videoOnlySkipped`, `videoDeleteFailed`
  and a stable failure reason, and a dedicated `ingest.auto.video_delete` audit
  row is written when a deletion fails.

## 5. Rationale

Extension classification mirrors the existing audio rule and is cheap enough for
a bounded watcher scan. Deleting before signature computation makes the next scan
idempotent instead of treating the removal as new content. Skipping a video-only
subtree avoids pointless descent and makes the operator-visible behavior match
the stated rule. Fail-closed per candidate preserves the source when the policy
cannot be completed.

## 6. Binding architectural constraints and invariants

| Constraint ID | Required or prohibited behavior | Verification reference |
|---|---|---|
| ADR-0050-C01 | A video-bearing directory with no audio anywhere beneath it MUST be skipped without enqueuing or deleting. | V01 |
| ADR-0050-C02 | With the policy enabled, a release candidate MUST have all non-hidden regular video files beneath it deleted before its signature is computed. | V02 |
| ADR-0050-C03 | Audio, hidden files, symlinks, sidecars and unknown files MUST NOT be deleted by this policy. | V03 |
| ADR-0050-C04 | The policy MUST default to enabled and MUST be disableable by `MELODEE_AUTO_INGEST_DELETE_VIDEOS`. | V04 |
| ADR-0050-C05 | A deletion failure MUST keep the source un-enqueued for that scan and MUST be audited. | V05 |
| ADR-0050-C06 | The walk MUST remain depth/entry bounded and confined to the resolved drop subtree. | V06 |
| ADR-0050-C07 | Manual ingestion MUST be unchanged by this policy. | V07 |

## 7. Consequences and trade-offs

### Positive consequences

- Video-only drop folders no longer produce noise or become ingestion candidates.
- Mixed music folders no longer carry video files into the stored catalog area.
- The behavior is configurable and auditable.

### Negative consequences and risks

- A mislabeled video (wrong extension) is not deleted; an audio file with a video
  extension could be misclassified, so the list is deliberately conservative.
- Deleting videos before a successful ingest is a narrow exception to
  "commit-before-delete". The owner accepted it for identified video files only.
- A partial multi-file deletion can occur before a failure; the candidate is
  retried and the failure is reported.

### Compatibility and product behavior

The setting is additive. On upgrade, the default `true` starts deleting video
files from music-bearing drop folders; operations documentation states this
explicitly. Manual ingestion and already-published catalog media are unaffected.

## 8. Security, privacy and data integrity

Every path is resolved under the volume's inbound root, symlinks are skipped,
hidden names are skipped and the walk is depth/entry bounded. Only the fixed
video extension allowlist is removable. Audio and sidecars are never touched.
Deletion failures do not silently proceed to enqueue. The policy reads process
configuration, not a database or network value, so it cannot be changed by a
request.

## 9. Performance, memory and operational implications

The scan already bounds visited entries; video classification adds one extension
check per file and an extra bounded recursive video walk only for candidates.
Video-only subtree probing stops at the first audio file. Deletion is blocking
work on the existing scan thread. Operators see counts in the scan audit and log
line and can disable the policy if they do not want pre-ingest cleanup.

## 10. Implementation, migration and recovery

`api/src/job_handlers.rs` owns the extension list, subtree check, deletion walk,
scan report and audit fields. `api/src/config.rs` owns the strict boolean
setting; `api/src/main.rs` threads it into the worker and handler. Documentation
and deployment templates are updated in `api/.env.example`, `.env.example`,
`compose.yaml`, `docs/configuration.md` and `docs/operations.md`. No schema
migration is required. Recovery for an accidental deletion is the operator's
source backup; the watcher never moves or restores deleted videos.

## 11. Verification and architectural fitness

| Verification ID | Constraint(s) | Test/check or review method | Expected result | Evidence/status |
|---|---|---|---|---|
| V01 | ADR-0050-C01 | Watcher unit test with a video-only subtree | No candidate and no deletion | Passed |
| V02 | ADR-0050-C02 | Watcher unit test with mixed release | Candidate emitted; videos gone; signature recomputed | Passed |
| V03 | ADR-0050-C03 | Hidden/symlink/audio/sidecar unit test | Protected files remain | Passed |
| V04 | ADR-0050-C04 | Config unit test and policy-disabled scan test | Default true; `false`/`0` disable; invalid errors | Passed |
| V05 | ADR-0050-C05 | Code review of failure path | Source kept; reason counted and audited | Code review; fault-injection test pending |
| V06 | ADR-0050-C06 | Existing scan-bound review | Depth and entry limits still enforced | Passed by construction |
| V07 | ADR-0050-C07 | Review of `IngestHandler` | Manual path has no video deletion | Passed by review |

## 12. Related decisions and references

| Relationship | Reference | Explanation |
|---|---|---|
| Related | [ADR-0004](0004-automatic-ingest.md) | Watcher discovery and consumption; this record narrows its commit-before-delete expectation for video files |
| Related | [ADR-0009](0009-storage-and-ingestion.md) | Source custody and bounded filesystem work |
| Related | [ADR-0018](0018-ingestion-pipeline-as-built.md) | Accepted inbound extension and scan rules |
| Evidence | `api/src/job_handlers.rs` unit tests | Skip, delete, disabled-policy, hidden and nested-music cases |

## 13. Decision authority and lifecycle history

| Date | Event | Authority | Reference / explanation |
|---|---|---|---|
| 2026-12-06 | Proposed | Project owner instruction | Owner required video-only skip and mixed-folder video deletion |
| 2026-12-06 | Accepted | Project owner | The same direct instruction selects the default-true deletion rule |

## 14. As-built reconstruction and outstanding decisions

This is not an as-built reconstruction. Open items: fault-injection coverage for
a mid-walk deletion failure, a real-corpus qualification run, and an operations
review of the default-true rollout risk for existing drops.
