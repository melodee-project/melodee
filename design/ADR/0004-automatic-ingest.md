---
id: ADR-0004
title: "Automatic ingestion from reserved inbound drop directories"
status: Accepted
record_kind: decision
scope: cross-component
components:
  - api
  - infrastructure
categories:
  - ingestion
  - automation
  - storage
summary: "An auto_ingest job scans each volume's inbound drop directory and enqueues the existing ingest pipeline, then consumes completed directories."
date_recorded: "2026-12-03"
date_proposed: null
date_accepted: "2026-08-10"
date_rejected: null
date_superseded: null
decision_authority: "Project owner"
decision_reference: "Owner acceptance recorded in the pre-migration root ADR 0004 (accepted 2026-08-10; record committed with the feature on 2026-12-03)."
status_authority: "Project owner"
status_reference: "Owner acceptance recorded in the pre-migration root ADR 0004 (accepted 2026-08-10)."
supersedes: []
superseded_by: []
amends: []
amended_by: []
refines: []
related_adrs:
  - ADR-0009
  - ADR-0018
legacy_ids:
  - "design/adr/0004-automatic-ingest.md"
qualification: "Accepted decision. The feature was committed with this record on 2026-12-03; the acceptance date predates the 2026-12-01 consolidation and is preserved as recorded. Operational qualification of a real inbound volume remains separate."
---

# ADR 0004 — Automatic ingestion from reserved inbound drop directories

## 1. Context and problem statement

Ingestion was operator-submitted only: a signed-in administrator had to queue a
`JobKind::Ingest` job for every album directory, even though the storage layout
already reserves `/inbound` on every volume (the inbound drop directories). The
owner wants the classic appliance behaviour: copy album folders into the volume's
inbound tree and have them appear in the catalog with no manual trigger. Without a
recorded decision, future work could either resurrect manual-only ingestion or
invent a second ingestion pipeline.

## 2. Requirements and decision drivers

| Requirement or constraint | Source/reference | Impact on this decision |
|---|---|---|
| Drop folders in and have them appear in the catalog without a manual trigger | Owner acceptance recorded in this ADR | An automatic scan must discover and enqueue releases |
| The existing ingest pipeline keeps all authority | [ADR-0009](0009-storage-and-ingestion.md), [ADR-0013](0013-quality-assessment.md) | Auto-ingest reuses `JobKind::Ingest`; it is not a second pipeline |
| No HTTP contract change | [ADR-0016](0016-ecosystem-versioning.md); `api/openapi/v1/openapi.json` | Control uses the existing schedule endpoints and payloads |
| Inbound is the only staging root; library scans must be impossible | Pre-migration ADR 0004 | Drop paths are inbound-root-relative and traversal/symlinks are rejected |
| Completed sources are consumed; review/rejection/partial sources remain | Pre-migration ADR 0004 | Consumption has precise success and failure rules |

## 3. Alternatives considered

| Alternative | Advantages | Disadvantages and risks | Disposition |
|---|---|---|---|
| Reuse the schedule control plane and existing ingest jobs | No contract change; existing diagnostics and pipeline authority | Scan runs on an interval; coarse change detection | Selected |
| Add a filesystem watcher process or broker | Near-real-time discovery | New runtime component, operational surface and failure modes | Rejected |
| Extend the OpenAPI contract with new auto-ingest endpoints | Explicit API surface | Contract change and consumer re-vendoring for no product need | Rejected |
| Automatically scan the whole library tree | Simpler path handling | Could mass-scan and re-ingest the library; violates source bounds | Rejected |

## 4. Decision

- Add a ninth job kind, `auto_ingest`, handled in-process by the existing
  worker. It is not a new pipeline: a scan resolves one registered volume and
  its inbound drop directory (default `incoming` under the inbound root,
  created when absent), finds release directories — directories containing at
  least one regular, non-hidden audio file the ingest pipeline accepts, not
  descended further, symlinked entries skipped, directory and entry counts
  bounded — and enqueues the existing manual `JobKind::Ingest` jobs for the
  new or changed ones. The existing
  ingest pipeline keeps all authority: validation, duplicate/metadata merge,
  fingerprints, artwork, waveform, MQS, catalog writes and job diagnostics.
- Reuse the schedule control plane with **zero contract change**. One
  `auto_ingest` schedule per active volume (payload: `action=scan`, `volume`,
  optional `dropDirectory`, optional `generation`), created automatically at
  first use (`ensure_default` seeding) and controlled through the existing
  `GET /api/v1/admin/job-schedules` endpoints: `schedule` controls when scans
  run, `paused` stops them, `run-due` scans immediately. No new HTTP endpoint,
  request body, response body or error code; the OpenAPI contract and its
  vendored copies are untouched.
- Change detection lives in a new table, `auto_ingest_album_state`, keyed by
  `(schedule_id, source_path)`. A directory is enqueued when its current
  content signature (path, size and modified time of every contained file,
  recursively) differs from the last scanned signature. Signature detection is
  time-based on purpose: the ingest pipeline's content hashes and exact-duplicate
  detection still run per track, so a re-scanned changed directory can never
  duplicate the catalog, and unchanged directories never re-run expensive work.
  Album state is deleted when its watcher is deleted, and an ingest job for a
  watched path that disappears is resolved with a re-scan instruction.
- The drop directory is always inbound-root-relative (`inbound` is the single
  staging root of every volume). Absolute paths, traversal components and
  symlinks in the drop directory are rejected with `job.argument.invalid` /
  `job.source.unsafe`; scanning anything outside inbound is impossible by
  construction, so the library tree can never be mass-scanned.
- The watcher consumes a watched directory once its ingestion is complete. After
  the ingest job has committed a Track count equal to the number of audio files
  the ingest pipeline would discover beneath the directory, the next scan moves
  the directory out of the drop tree into a hidden `.consumed` area and deletes
  it. The move is a rename followed by deletion, so the service user needs write
  access to the release directory tree: a cross-directory rename updates the
  moved directory's `..` entry, and deletion unlinks its entries. A directory
  the service user cannot write is left untouched and the scan records
  `consumeFailed` with an actionable `consumeReason` (for example
  `job.source.permission`); it is never partially deleted. A directory that
  moves successfully but whose contents cannot be deleted waits in `.consumed`
  and a bounded purge pass retries. Empty parent directories left by a consumed
  nested release are pruned. A directory whose ingest reported review cases,
  rejected files or a partial publication is left in the drop for the operator.
  The drop root itself is never consumed, because other pending releases may
  live directly inside it.
- The scan runs as a job kind like everything else: `job_type_control` limits
  it to one running scan at a time with a 120-second timeout, and every run
  writes an `ingest.auto.scan` operations-audit entry
  (`volume/dropDirectory/candidates/enqueued/skipped/removed/deferred/consumeFailed/consumeReason/purged`).
- Manual ingestion is unchanged and remains available; it still leaves its
  source in place because the operator selected that path explicitly.
- The consumed path's `auto_ingest_album_state` row is deleted once the
  directory leaves the drop, so a later re-drop of the same path is discovered
  and ingested again instead of being mistaken for unchanged scan state.

## 5. Rationale

Reusing the existing schedule and ingest machinery gives the requested appliance
behaviour with no contract change, no new service and no second duplicate-detection
path. The pipeline's content-hash duplicate detection makes coarse time-based scan
signatures safe. Inbound-relative drop paths make library mass-scanning impossible
by construction rather than by a fragile check.

## 6. Binding architectural constraints and invariants

| Constraint ID | Required or prohibited behavior | Verification reference |
|---|---|---|
| ADR-0004-C01 | `auto_ingest` MUST enqueue the existing `JobKind::Ingest`; it MUST NOT implement a parallel ingestion pipeline. | V01 |
| ADR-0004-C02 | Auto-ingest control MUST use the existing schedule endpoints and payloads; the OpenAPI contract MUST NOT change for it. | V02 |
| ADR-0004-C03 | Drop directories MUST be inbound-root-relative; absolute paths, traversal components and symlinks MUST be rejected. | V03 |
| ADR-0004-C04 | A watched directory MUST be consumed only after the ingest job committed one Track per discovered audio file; review, rejection and partial runs MUST leave the source. | V04 |
| ADR-0004-C05 | A directory the service user cannot write MUST be left untouched and reported with an actionable reason; it MUST NOT be partially deleted. | V04 |
| ADR-0004-C06 | The drop root itself MUST NOT be consumed. | V04 |
| ADR-0004-C07 | The scan MUST be bounded to one running scan per `job_type_control`, with a 120-second timeout and an operations-audit entry per run. | V05 |

## 7. Consequences and trade-offs

### Positive consequences

- Owners get "drop folders in, watch them appear": discovery latency is the
  schedule interval (default one minute), visible in the Admin UI schedule
  list, with normal ingest jobs (and their per-track diagnostics) underneath.
  The drop holds only pending work after ingestion completes.
- No new secrets, ports, services, mounts or background processes beyond the
  existing worker.

### Negative consequences and risks

- Consuming a release needs write access to the copied directory tree. The drop
  workflow must copy with group write (`umask 002`, `chmod -R g+rwX` with the
  storage group, or a default ACL that grants it); the dev launcher repairs its
  disposable drop tree on every start. A tree the service user cannot write is
  kept in the drop and reported, never partially deleted.
- Two tables (`auto_ingest_album_state`) and one migration (0076) plus seeding
  logic.
- Signature-based detection is deliberately coarse; a file rewritten with the
  same size and timestamp inside one scan window is not detected until it
  changes further. This is acceptable because the authoritative duplicate
  detection is content-hash based inside the ingest pipeline.
- Deleting a volume's schedule removes its watcher state (cascade); pausing is
  the operator's tool for temporary stops.

### Compatibility and product behavior

Manual ingestion remains unchanged and available. The OpenAPI contract and its
vendored copies are untouched. Existing clients need no change.

## 8. Security, privacy and data integrity

- Path handling is confined to the inbound root; traversal and symlinks are
  rejected, so the library tree cannot be mass-scanned or mutated.
- Consumption is fail-closed and never partially deletes an unwritable tree; a
  failed consume is reported with a reason.
- The scan records no credentials or private media content; it records counts,
  paths and an actionable reason.
- Content-hash duplicate detection in the ingest pipeline remains the integrity
  authority.

## 9. Performance, memory and operational implications

- Scans are bounded in directory/entry counts and run at most one at a time with a
  120-second timeout.
- Change signatures avoid re-running expensive ingestion for unchanged
  directories.
- Discovery latency equals the schedule interval (default one minute).
- A later scan consumes completed directories and a bounded purge pass retries
  stuck `.consumed` trees.

## 10. Implementation, migration and recovery

The feature was implemented with migration 0076 and the
`auto_ingest_album_state` table. The schedule is seeded at first use under a fixed
advisory lock key. Recovery rules are: an interrupted consume leaves the tree in
the drop or in `.consumed`; a bounded purge retries; deleting a schedule cascades
its watcher state; re-dropping a consumed path is discovered again because its
state row is deleted. Manual ingestion remains the recovery path for an operator.

## 11. Verification and architectural fitness

| Verification ID | Constraint(s) | Test/check or review method | Expected result | Evidence/status |
|---|---|---|---|---|
| V01 | ADR-0004-C01 | API auto-ingest tests inspect enqueued job kind | `auto_ingest` enqueues existing `Ingest` jobs | API `suite:auto_ingest` |
| V02 | ADR-0004-C02 | OpenAPI drift check and route review | No contract change attributable to auto-ingest | `scripts/contracts.py check` |
| V03 | ADR-0004-C03 | Path-validation tests | Absolute/traversal/symlink drop paths are rejected | API auto-ingest tests |
| V04 | ADR-0004-C04, C05, C06 | Consumption tests including unwritable tree and partial run | Only complete ingestion is consumed; failures are retained/reported; drop root untouched | API auto-ingest tests |
| V05 | ADR-0004-C07 | Concurrency/timeout and operations-audit tests | One scan at a time, 120-second timeout, audit entry per run | API tests and review |

## 12. Related decisions and references

| Relationship | Reference | Explanation |
|---|---|---|
| Related | [ADR-0009](0009-storage-and-ingestion.md) | The ingest pipeline remains authoritative for published content |
| Related | [ADR-0018](0018-ingestion-pipeline-as-built.md) | As-built record of the pipeline behavior used by auto-ingest |
| Requirement | `design/STATUS.md` | Records the auto-ingest implementation history |
| Evidence | API `suite:auto_ingest` and migration 0076 | Implementation and test evidence |

## 13. Decision authority and lifecycle history

| Date | Event | Authority | Reference / explanation |
|---|---|---|---|
| 2026-08-10 | Accepted | Project owner | Owner acceptance recorded in the pre-migration root ADR 0004 |
| 2026-12-03 | Recorded in consolidated repository | Author / repository | Record committed with the feature implementation; acceptance date preserved |

## 14. As-built reconstruction and outstanding decisions

This is not an as-built reconstruction; it is the accepted decision record. The
as-built description of the ingest pipeline is separate at
[ADR-0018](0018-ingestion-pipeline-as-built.md). No unresolved decision remains
for auto-ingest; real-volume operational qualification remains separate from the
implementation.
