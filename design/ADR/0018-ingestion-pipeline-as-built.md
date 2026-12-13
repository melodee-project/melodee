---
id: ADR-0018
title: "Ingestion pipeline as built"
status: Accepted
record_kind: as-built
scope: component
components:
  - api
categories:
  - ingestion
  - as-built
  - drift-control
summary: "As-built reconstruction of the ingestion pipeline stages, fencing, exact-byte reuse, source bounds and automatic ingestion integration."
date_recorded: "2026-12-04"
date_proposed: "2026-12-04"
date_accepted: "2026-12-05"
date_rejected: null
date_superseded: null
decision_authority: "Project owner"
decision_reference: "Owner instruction in session on 2026-12-05: review all non-accepted ADRs and approve those with low or no risk."
status_authority: "Project owner"
status_reference: "Owner instruction in session on 2026-12-05: review all non-accepted ADRs and approve those with low or no risk."
supersedes: []
superseded_by: []
amends: []
amended_by:
  - ADR-0059
refines:
  - ADR-0009
  - ADR-0013
related_adrs:
  - ADR-0004
  - ADR-0009
  - ADR-0013
legacy_ids:
  - "api/0012"
  - "design/adr/api/0012-ingestion-pipeline-as-built.md"
qualification: "Accepted on 2026-12-05 as an accurate as-built description after verification of the cited source, tests and commits. Acceptance confirms the description, not inferred owner intent or production qualification; inferred rationale remains labelled and future changes still require an ADR."
---

# ADR 0018 — Ingestion pipeline as built

> **As-built reconstruction.** This is not a new decision. It records the
> ingestion behavior implemented in the 1.1.0 candidate so future changes can be
> checked against it and drift is detectable. The governing decisions remain
> [ADR-0009](0009-storage-and-ingestion.md) (storage and ingestion) and
> [ADR-0013](0013-quality-assessment.md) (MQS admission), both as amended, and
> automatic ingestion is governed by root [ADR-0004](0004-automatic-ingest.md).
> Where rationale below is inferred rather than on record, it is marked.

## 1. Context and problem statement

The API carries several accepted ingestion decisions (ADR 0003/0007, now
[ADR-0009](0009-storage-and-ingestion.md) and
[ADR-0013](0013-quality-assessment.md); root
[ADR-0004](0004-automatic-ingest.md); `api/design/DECISIONS.md` D15–D20), but the
implementation-level behavior accumulated across the DATA-08/11/16 remediation
commits and the auto-ingest feature was never consolidated into one record. This
document preserves what the pipeline actually does, citing its evidence.

The problem is drift detection. Without a record of the implemented stages,
fencing, bounds and consumption rules, a future change can alter behavior that no
decision covers and no reviewer can compare against. This record is intentionally
descriptive: it does not propose a new architecture and it does not authorize any
change.

## 2. Requirements and decision drivers

| Requirement or constraint | Source/reference | Impact on this decision |
|---|---|---|
| Record implemented ingestion behavior against the accepted decisions | [ADR-0009](0009-storage-and-ingestion.md), [ADR-0013](0013-quality-assessment.md), [ADR-0004](0004-automatic-ingest.md) | The record tracks the accepted decisions rather than replacing them |
| Required admission facts must never be fabricated | `api/design/DECISIONS.md` D18 | A required-field failure becomes a review case and publishes nothing |
| Identity, audio and membership are independent decisions | [ADR-0009](0009-storage-and-ingestion.md), [ADR-0007](0007-canonical-catalog.md) | The pipeline resolves them separately |
| At-least-once work must have idempotent effects | [ADR-0009](0009-storage-and-ingestion.md) | Job fencing, effect identity and retry semantics are recorded |
| Exact byte reuse must avoid repeated inspection and conversion | [ADR-0009](0009-storage-and-ingestion.md); commit `5811eab` | Byte reuse is part of the recorded publication stage |
| Automatic ingestion consumption must be explicit | [ADR-0004](0004-automatic-ingest.md); `design/STATUS.md` (2026-12-04) | Watch interval, drop directory and consumption rules are recorded |
| Preferred-audio replacement must remain conservative | [ADR-0013](0013-quality-assessment.md) V23 calibration | The policy keeps the incumbent rather than upgrading automatically |
| Scan cost must stay bounded | Recorded source bounds in this ADR | Bounded file, depth, cue, playlist, line and sidecar limits are recorded as built |

## 3. Alternatives considered

An as-built record documents one implemented design; it does not re-select among
alternatives. The table records the implemented option and the observable
alternatives that the source record itself identifies, with their recorded status.

| Alternative | Advantages | Disadvantages and risks | Disposition |
|---|---|---|---|
| Five-stage pipeline with recoverable publication and independent identity/audio/membership resolution | Reproducible stages, recoverable publication, one decision per concern | Requires fencing, effect identity and durable milestones | Implemented and recorded (observed, not a new selection) |
| Re-inspect and re-convert identical bytes on every re-import | No reuse bookkeeping | Wastes conversion work on duplicate arrivals | Superseded in practice by exact-byte reuse (commit `5811eab`, DATA-11) |
| Automatic preferred-audio upgrade when a better candidate arrives | Best audio without operator action | Unsafe before calibration; the reference policy keeps the incumbent until V23 calibration | Deferred, not implemented |
| Separate scheduled promotion/insertion phases after discovery | Batch-friendly scheduling | Delays playable content, which [ADR-0009](0009-storage-and-ingestion.md) rejects | Not implemented; the pipeline publishes in one workflow |
| Fabricate placeholder metadata to satisfy admission | Always publishes | Contradicts D18 and [ADR-0013](0013-quality-assessment.md) | Rejected; a review case is created instead |

## 4. Decision

This section records as-built behavior only. It is not an owner decision and
confers no authorization.

### Pipeline stages

One Release input passes five stages (`api/src/ingest/pipeline.rs` module header):

1. **discover/ready** — create the operation and record Durability milestones;
2. **inspect** — verified media facts (`ffprobe` plus bounded decode);
3. **resolve** — conservative billing parsing, scoped Artist/Release/Track
   resolution and MQS admission with required facts;
4. **publish** — exact-byte reuse before any conversion, otherwise prepare and
   atomically publish through the storage boundary, then fingerprint evidence;
5. **commit** — Track, credits, asset, verified location, preferred reference and
   membership in one PostgreSQL transaction.

Identity, audio and membership are independent decisions. A required-field failure
becomes a durable review case and publishes nothing for that Track; it never
fabricates a title, year, Artist or Track (D18). Preferred-audio upgrades are not
performed automatically: the reference policy keeps the incumbent until V23
calibration.

### Job lifecycle and fencing

Execution is wired as claim → milestone → capture → finish
(`api/src/ingest/mod.rs` module header):

- A job is claimed with the current limits and owner epoch; the claim milestone
  is recorded once (first write wins).
- Exactly one effect is committed per operation generation, then the job is
  completed under the same epoch. The `EffectId` is generated at claim time so
  retries are stable; a retry of the effect step with the same identity returns
  the existing effect and adds no counters.
- A transient failure finishes the attempt, requeues and bumps the epoch so a
  late worker result is fenced; a permanent failure fails the job.

Evidence: commits `0f8cf9c` (fence catalog commits, verify inbound sources;
DATA-08, DATA-16, 2026-12-02) and `add7e2f` (canonical identity ownership and job
attempt safety, 2026-12-02).

### Exact-byte reuse

Re-importing identical bytes reuses verified asset facts instead of re-inspecting
and re-converting (commit `5811eab`, DATA-11, 2026-12-02).

### Source inspection bounds

`api/src/ingest/source.rs` pins the bounded scan contract: at most 2,000 source
files, depth 3, 1,000 cue tracks, 2,000 playlist entries, 4,096 characters per
line and 256 KiB per sidecar. Accepted audio extensions are `mp3`, `flac`, `m4a`,
`ogg`, `opus`, `wav`; sidecar parsers cover CUE, NFO, M3U and SFV.

*Inferred:* the specific bound values keep scans deterministic and memory
bounded; the numbers themselves are not on record as owner choices.

### Automatic ingestion

The watcher scans every 60 seconds (`AUTO_INGEST_INTERVAL_MS` in
`api/src/store/auto_ingest.rs`) with the default drop directory `incoming`,
seeded once under a fixed advisory lock key. Scan discovery, enqueueing and
post-ingest consumption rules are governed by root
[ADR-0004](0004-automatic-ingest.md) and `design/STATUS.md` (2026-12-04): a
watched directory is consumed only after one Track has committed for every audio
file discovered beneath it; review, rejection and partial runs keep their source;
a directory the service user cannot write is kept and reported
(`consumeReason=job.source.permission`). Evidence: commits `f84fbd6` (2026-12-03),
`51a1074` and `a559a9c` (2026-12-04).

## 5. Rationale

Recorded rationale, from the governing decisions and the source record: the
pipeline implements the accepted storage/ingestion workflow
([ADR-0009](0009-storage-and-ingestion.md)), MQS admission with required facts
([ADR-0013](0013-quality-assessment.md)) and automatic ingestion from reserved
drop directories ([ADR-0004](0004-automatic-ingest.md)). The stage order, effect
identity and consumption rules exist so publication is recoverable and retries
are idempotent.

Inferred from the recorded implementation evidence: separating discover, inspect,
resolve, publish and commit makes each decision observable and recoverable, and
recording the claim milestone once while generating the `EffectId` at claim time
is what makes a retry return the existing effect rather than add counters. The
bounded source scan and the "consume only after full commit" rule are consistent
with not losing inbound sources when a run is partial or fails.

Explicitly labelled inference from the source record: *the specific bound values
keep scans deterministic and memory bounded; the numbers themselves are not on
record as owner choices.*

## 6. Binding architectural constraints and invariants

These are recorded as-built invariants for drift detection. They are proposed, not
binding, until the owner confirms this reconstruction.

| Constraint ID | Required or prohibited behavior | Verification reference |
|---|---|---|
| ADR-0018-C01 | A Release input MUST pass the five recorded stages in order: discover/ready, inspect, resolve, publish, commit. | V01 |
| ADR-0018-C02 | Identity, audio and membership MUST remain independent decisions within the pipeline. | V01 |
| ADR-0018-C03 | A required-field failure MUST become a durable review case and MUST publish nothing for that Track; the pipeline MUST NOT fabricate a title, year, Artist or Track. | V02 |
| ADR-0018-C04 | Preferred-audio upgrades MUST NOT be automatic; the reference policy keeps the incumbent until V23 calibration. | V02 |
| ADR-0018-C05 | A job MUST be claimed with current limits and owner epoch, and the claim milestone MUST be recorded once (first write wins). | V03 |
| ADR-0018-C06 | Exactly one effect MUST be committed per operation generation, under the claim epoch, with the `EffectId` generated at claim time so a retry returns the existing effect and adds no counters. | V04 |
| ADR-0018-C07 | A transient failure MUST finish the attempt, requeue and bump the epoch so a late worker result is fenced; a permanent failure MUST fail the job. | V04 |
| ADR-0018-C08 | Re-importing identical bytes MUST reuse verified asset facts instead of re-inspecting and re-converting. | V05 |
| ADR-0018-C09 | The source scan MUST enforce the recorded bounds (2,000 files, depth 3, 1,000 cue tracks, 2,000 playlist entries, 4,096 characters per line, 256 KiB per sidecar) and accept only `mp3`, `flac`, `m4a`, `ogg`, `opus`, `wav`, with CUE, NFO, M3U and SFV sidecar parsers. | V06 |
| ADR-0018-C10 | The automatic-ingestion watcher MUST scan every 60 seconds with the `incoming` default drop directory, seeded once under a fixed advisory lock key. | V07 |
| ADR-0018-C11 | A watched directory MUST be consumed only after one Track has committed for every audio file discovered beneath it; review, rejection and partial runs MUST keep their source; an unwritable directory MUST be kept and reported as `consumeReason=job.source.permission`. | V08 |

## 7. Consequences and trade-offs

### Positive consequences

- Ingestion behavior is now recorded and reviewable, so a change can be compared
  against it instead of inferred from code.
- The five-stage order and one-effect-per-generation rule make publication
  recoverable and idempotent.
- Exact-byte reuse avoids repeated inspection and conversion for duplicate
  arrivals.
- The bounded scan and explicit consumption rules protect inbound sources during
  partial or failed runs.

### Negative consequences and risks

- The record describes a moving implementation; if a change does not update it,
  the record becomes stale and drift detection fails.
- Pinned bound values (2,000 files, depth 3, 1,000 cue tracks, 2,000 playlist
  entries, 4,096 characters, 256 KiB) can reject otherwise valid input, and they
  are not recorded as owner choices.
- Keeping the incumbent preferred audio means a genuinely better candidate is not
  adopted automatically until calibration.
- The 60-second scan interval is a fixed operational cadence, not a tunable
  promise.

### Compatibility and product behavior

This record does not change product behavior; it describes it. It is Accepted
(2026-12-05), so it does not authorize changes and does not supersede
[ADR-0009](0009-storage-and-ingestion.md) or
[ADR-0013](0013-quality-assessment.md). Where observed behavior conflicts with
those Accepted records, the conflict must be reported as a discrepancy rather
than resolved by this record.

## 8. Security, privacy and data integrity

The recorded integrity controls are: required-fact admission with review instead
of fabrication, effect identity and epoch fencing so a late worker cannot commit,
source custody during partial runs, and a bounded scan that ignores unsupported
file types. The automatic-ingestion rules keep a directory when the service user
cannot write it, so source material is not deleted by a failed consumption
attempt. The pipeline stores no binary objects in the database; publication goes
through the storage boundary under
[ADR-0008](0008-headless-services-and-storage-boundary.md) and
[ADR-0009](0009-storage-and-ingestion.md). Credentials are not handled by the
pipeline. No privacy-relevant listener data is processed here.

## 9. Performance, memory and operational implications

Recorded operational facts: the source scan is bounded to 2,000 files and depth
3, cover art and sidecars are bounded (256 KiB per sidecar, 4,096 characters per
line), decoding is bounded, and the watcher scans every 60 seconds. Exact-byte
reuse avoids repeated inspection and conversion for duplicate arrivals. No
throughput or latency measurement is recorded in this source record; the suite
counts below describe test volume, not performance. The recorded limits are
implementation bounds, not verified performance targets.

## 10. Implementation, migration and recovery

The source record is the implementation map: `api/src/ingest/{mod,pipeline,source,cover}.rs`,
`api/src/store/auto_ingest.rs` and `crates/melodee-domain/src/quality/`
(admission, audio, metadata, policy, registry). Recovery behavior is part of the
record: a transient failure requeues under a bumped epoch, a retried effect with
the same identity returns the existing effect, and a partial automatic run keeps
its source. Migration is not applicable to this record; it documents the 1.1.0
candidate as implemented.

Drift checks: a change to stage order, epoch/fencing semantics, effect identity,
the source bounds, the accepted audio extensions, the scan interval or the
consumption rules must update this record in the same change, or be explicitly
rejected against it.

## 11. Verification and architectural fitness

| Verification ID | Constraint(s) | Test/check or review method | Expected result | Evidence/status |
|---|---|---|---|---|
| V01 | ADR-0018-C01, C02 | Pipeline stage review and ingest integration tests (`suite:ingest`) | Stages run in the recorded order; identity, audio and membership resolve independently | Recorded — `suite:ingest` (37 tests) listed as run by the API gate on 2026-12-04; per-test results not stated in the source record |
| V02 | ADR-0018-C03, C04 | Ingest a fixture missing each required fact; inspect preferred reference after a better candidate arrives | Review case created and nothing published; incumbent preferred audio retained | Recorded as behavior in the source record (D18; V23 calibration gate); no executed test named |
| V03 | ADR-0018-C05 | Concurrent claim of one job; inspect claim milestone | Exactly one claim milestone is recorded | Recorded via commit `0f8cf9c` evidence; no separate test named |
| V04 | ADR-0018-C06, C07 | Retry the effect step with the same identity; inject transient and permanent failure | Existing effect returned with no added counters; requeue with bumped epoch; permanent failure fails the job | Recorded via commits `0f8cf9c` and `add7e2f`; `suite:database` (87 tests) listed as run on 2026-12-04 |
| V05 | ADR-0018-C08 | Re-import identical bytes and inspect inspection/conversion activity | Verified asset facts reused; no re-inspection or re-conversion | Recorded via commit `5811eab` (DATA-11, 2026-12-02) |
| V06 | ADR-0018-C09 | Source fixtures at each bound and with unsupported extensions/sidecars | Scan stops at the recorded bounds; only supported extensions and sidecar formats are parsed | Recorded as pinned in `api/src/ingest/source.rs`; `suite:media` (7 tests) listed as run on 2026-12-04 |
| V07 | ADR-0018-C10 | Auto-ingest startup and scan cadence review; advisory-lock seeding | 60-second scan, `incoming` default, single seed under the fixed lock key | Recorded via commits `f84fbd6`, `51a1074`, `a559a9c`; `suite:auto_ingest` (3 tests) listed as run on 2026-12-04 |
| V08 | ADR-0018-C11 | Partial run, rejection, review case and unwritable directory scenarios | Source kept in each case; unwritable directory reported as `consumeReason=job.source.permission` | Recorded via commits `f84fbd6`, `51a1074`, `a559a9c` and `design/STATUS.md` (2026-12-04) |

The source record lists these suites as run by the API gate on 2026-12-04 and
names the commits above; it does not state per-suite pass results, so this
reconstruction reports them as recorded evidence rather than as a fresh pass.

## 12. Related decisions and references

| Relationship | Reference | Explanation |
|---|---|---|
| Refines | [ADR-0009](0009-storage-and-ingestion.md) | Records how the accepted storage and ingestion decision is implemented |
| Refines | [ADR-0013](0013-quality-assessment.md) | Records the implemented admission path for MQS required facts |
| Related | [ADR-0004](0004-automatic-ingest.md) | Governs automatic ingestion discovery, enqueueing and consumption |
| Related | [ADR-0009](0009-storage-and-ingestion.md) | Governing accepted decision for this pipeline |
| Related | [ADR-0013](0013-quality-assessment.md) | Governing accepted decision for admission and quality selection |
| Related | [ADR-0008](0008-headless-services-and-storage-boundary.md) | Storage boundary and no-binary-database rule followed by publication |
| Evidence | `api/src/ingest/{mod,pipeline,source,cover}.rs` | Source named by the record |
| Evidence | `api/src/store/auto_ingest.rs` | Automatic-ingestion watcher and interval constant |
| Evidence | `crates/melodee-domain/src/quality/` | Admission, audio, metadata, policy and registry code |
| Evidence | Commits `0f8cf9c`, `5811eab`, `add7e2f`, `b8deec9`, `f84fbd6`, `51a1074`, `a559a9c` | Commits cited by the source record |
| Evidence | Test suites `suite:ingest` (37), `suite:media` (7), `suite:database` (87), `suite:auto_ingest` (3) | Suites listed as run by the API gate on 2026-12-04 |
| Evidence | `design/architecture/04-ingestion-and-metadata.md`, `design/STATUS.md` (2026-12-04) | Design and status evidence cited by the source record |
| Evidence | [migration-metadata.json](../evidence/adr-migration/migration-metadata.json) | Authoritative migration mapping and legacy exception record |

## 13. Decision authority and lifecycle history

| Date | Event | Authority | Reference / explanation |
|---|---|---|---|
| 2026-12-04 | Proposed as an as-built reconstruction | Repository authoring during the ingestion remediation work | Written to pin implemented behavior after the DATA-08/11/16 remediation and the auto-ingest feature; owner confirmation was pending at the time |
| 2026-12-05 | Migrated to the flat ADR repository | Repository migration under owner instruction of 2026-12-05 | [ADR-0006](0006-flat-adr-directory-governance.md); content normalized, Proposed status preserved at migration |
| 2026-12-05 | Accepted as an accurate as-built description | Project owner | Owner instruction to review non-accepted ADRs and approve low/no-risk records; source, tests and cited commits verified |

This record was Accepted on 2026-12-05 as an accurate as-built description after
the cited source, tests and commits were verified. Acceptance confirms the
description of implemented behavior; it does not confirm that inferred rationale was
the owner's original intent, does not authorize new architecture and does not
establish production qualification.

## 14. As-built reconstruction and outstanding decisions

This **is** an as-built reconstruction. Implementation evidence relied on:

- Source: `api/src/ingest/{mod,pipeline,source,cover}.rs`,
  `api/src/store/auto_ingest.rs`, `crates/melodee-domain/src/quality/`.
- Tests: `suite:ingest` (37), `suite:media` (7), `suite:database` (87),
  `suite:auto_ingest` (3), listed as run by the API gate on 2026-12-04.
- Design: `design/architecture/04-ingestion-and-metadata.md`, ADR 0003/0007 (now
  [ADR-0009](0009-storage-and-ingestion.md) and
  [ADR-0013](0013-quality-assessment.md)), root
  [ADR-0004](0004-automatic-ingest.md), `design/STATUS.md`.
- Commits: `0f8cf9c`, `5811eab`, `add7e2f`, `b8deec9`, `f84fbd6`, `51a1074`,
  `a559a9c`.

Inferred rationale is labelled as inferred in sections 4 and 5; the specific
source bound values are recorded as implementation bounds, not owner choices.
The description is accepted; the following remain future-change questions, not
blockers to this description:

- Changing the recorded stage order, fencing semantics, effect identity, source
  bounds, accepted audio extensions, scan interval or consumption rules requires a
  new or amended Accepted ADR.
- The automatic preferred-audio deferral remains governed by ADR-0013 and the V23
  calibration policy; this record does not change it.
- The recorded bounds are implementation bounds, not owner-selected permanent
  limits; changing them requires a reviewed decision.

Conflicts with approved requirements or Accepted ADRs discovered later must be
reported as discrepancies against [ADR-0009](0009-storage-and-ingestion.md) and
[ADR-0013](0013-quality-assessment.md), not resolved by editing this
reconstruction or by treating implemented behavior as approval.
