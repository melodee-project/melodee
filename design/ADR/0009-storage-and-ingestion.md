---
id: ADR-0009
title: "Physical storage and recoverable ingestion"
status: Accepted
record_kind: decision
scope: platform
components:
  - api
  - cli
categories:
  - storage
  - ingestion
  - recovery
summary: "One Catalog across registered physical Storage Volumes with identity before conversion and recoverable, idempotent publication."
date_recorded: "2026-11-28"
date_proposed: null
date_accepted: "2026-11-28"
date_rejected: null
date_superseded: null
decision_authority: null
decision_reference: null
status_authority: null
status_reference: null
supersedes: []
superseded_by: []
amends: []
amended_by:
  - ADR-0013
  - ADR-0014
refines: []
related_adrs:
  - ADR-0013
  - ADR-0014
  - ADR-0018
legacy_ids:
  - "api/0003"
  - "design/adr/api/0003-storage-and-ingestion.md"
qualification: "Legacy record migrated into the flat ADR repository on 2026-12-05. Original approval authority and reference were not preserved; tracked as exception LEGACY-APPROVAL-0009. Historical status is preserved; the 0.2.0 amendments by ADR-0013 and ADR-0014 are recorded reciprocally."
---

# ADR 0009 — Physical storage and recoverable ingestion

## 1. Context and problem statement

The collection spans local and network storage. Duplicate-heavy arrivals should
not waste conversion work or create more Catalog identities. Providers can be
unavailable or rate-limited, and separate scheduled promotion/insertion phases
delay playable content.

The problem is the interaction of physical location and identity. Storage can
move, disappear or be remounted; ingestion must know which volume it is writing
to before it writes. Duplicate-heavy arrivals must not multiply catalog
identities or repeat expensive conversion. A separate promotion phase after
insertion delays the moment a Track becomes playable. At-least-once processing is
unavoidable, so every step must tolerate repetition.

This record is the baseline 0.1.0 direction (decision register D16–D20) dated
2026-11-28, extended by 0.2.0 amendments. It is a legacy record migrated to the
flat ADR repository; its original approval authority was not preserved.

## 2. Requirements and decision drivers

| Requirement or constraint | Source/reference | Impact on this decision |
|---|---|---|
| The collection spans local and network storage | Recorded context in this ADR | A Catalog must span multiple registered physical Storage Volumes |
| Duplicate-heavy arrivals must not waste conversion or multiply identities | Recorded context in this ADR | Byte reuse, canonical identity and Release membership are resolved independently |
| Providers may be unavailable or rate-limited | Recorded context in this ADR | Optional enrichment and AI advisory work must be bounded and must not block playable publication |
| A separate scheduled promotion/insertion phase is unacceptable | Recorded context in this ADR | Ingestion publishes through one recoverable workflow instead of a delayed second phase |
| Mounts can change and writes must not target a substituted volume | Recorded decision in this ADR; [ACCEPTANCE](../../api/design/ACCEPTANCE.md) A24–A34 | Actual mount identity is validated before writes |
| Work is at least-once and may be retried | Recorded decision in this ADR | Effects must be idempotent |
| Historical media must be protected during adoption | Recorded consequences in this ADR | Existing historical media is initially read-only; later cleanup is separate |
| Quality admission and reporting apply after 0.2.0 | [ADR-0013](0013-quality-assessment.md), [ADR-0014](0014-reporting-by-design.md) | MQS admission and source outcome/timing capture extend this workflow |

## 3. Alternatives considered

The original record states its decision and consequences directly; it does not
tabulate alternatives. The alternatives below are the ones its recorded context
and decision text exclude, with dispositions attributed to the recorded decision.

| Alternative | Advantages | Disadvantages and risks | Disposition |
|---|---|---|---|
| One directory or volume per logical library, with identity inferred from location | Simple placement | Fragments the Catalog across volumes; moving files changes identity | Rejected: one Catalog spans registered Storage Volumes |
| Trust the configured mount path without verifying the live volume | Less ingestion bookkeeping | A substituted or remounted volume corrupts publication; recovery becomes guesswork | Rejected: actual mount identity is validated before writes |
| Convert every inbound file unconditionally | Predictable output | Wastes conversion work on duplicates and re-encodes existing MP3 without recovering fidelity | Rejected: normalize only needed content and preserve existing MP3 |
| Separate scheduled promotion/insertion phases after discovery | Batch-friendly | Delays playable content, as recorded in the context | Rejected: publish through a recoverable workflow |
| Optional provider and AI enrichment before publication | Richer metadata at first sight | Provider delay or rate limiting blocks playable publication and can bypass identity checks | Rejected: enrichment stays bounded and independent of resolved publication |

## 4. Decision

The recorded decision is:

1. Use one Catalog across registered physical Storage Volumes.
2. Validate actual mount identity before writes.
3. Discover ready input, resolve identity, normalize only needed content, and
   publish through a recoverable workflow.
4. Resolve byte reuse, canonical identity and Release membership independently.
5. At-least-once work must have idempotent effects.
6. Normalize non-MP3 audio to 320 kbps CBR MP3 at 48 kHz by default and preserve
   existing MP3.
7. Keep optional enrichment and AI advisory work bounded and independent of
   otherwise resolved playable publication.
8. General logs must explain stages, timing and disposition.

The 0.2.0 amendments extend the workflow: [ADR-0013](0013-quality-assessment.md)
adds MQS admission and quality rules, and
[ADR-0014](0014-reporting-by-design.md) requires source outcome and timing
capture. Neither amendment changes the storage model or the recoverable
publication contract.

Out of scope: the internal mechanics of the ingestion pipeline stages, job
fencing and source bounds are documented as built in
[ADR-0018](0018-ingestion-pipeline-as-built.md); this record governs the
architectural decision, not the current implementation detail.

## 5. Rationale

Recorded rationale, taken from the context: the collection spans local and
network storage, duplicate-heavy arrivals should not waste conversion work or
create more Catalog identities, providers can be unavailable or rate-limited, and
separate scheduled promotion/insertion phases delay playable content.

Inferred from the recorded decision text: verifying mount identity before writing
is the only way to make a multi-volume Catalog safe when a network mount can be
replaced; resolving byte reuse, identity and membership separately lets each be
decided on its own evidence instead of one decision forcing the others; keeping
enrichment independent means a slow or rate-limited provider cannot block a Track
that is otherwise ready to play; and idempotent effects are required because
at-least-once execution is assumed rather than eliminated.

## 6. Binding architectural constraints and invariants

| Constraint ID | Required or prohibited behavior | Verification reference |
|---|---|---|
| ADR-0009-C01 | One Catalog MUST span all registered physical Storage Volumes; a volume boundary MUST NOT create a second Catalog or a location-derived identity. | V01 |
| ADR-0009-C02 | Actual mount identity MUST be validated before every write; a write MUST NOT proceed against an unverified or substituted volume. | V02 |
| ADR-0009-C03 | Ingestion MUST discover ready input, resolve identity, normalize only needed content and publish through a recoverable workflow, without requiring a separate scheduled promotion phase. | V03 |
| ADR-0009-C04 | Byte reuse, canonical identity and Release membership MUST be resolved as independent decisions. | V04 |
| ADR-0009-C05 | Every at-least-once work unit MUST have idempotent effects; a retry MUST NOT duplicate published objects, counters or identities. | V05 |
| ADR-0009-C06 | Non-MP3 audio MUST be normalized to 320 kbps CBR MP3 at 48 kHz by default, and existing MP3 MUST be preserved rather than re-encoded. | V06 |
| ADR-0009-C07 | Optional enrichment and AI advisory work MUST be bounded and MUST NOT delay or block otherwise resolved playable publication. | V07 |
| ADR-0009-C08 | Provider and AI decisions MUST NOT bypass identity conflict checks or manual locks. | V07 |
| ADR-0009-C09 | General logs MUST explain the stage, timing and disposition of each ingestion attempt. | V08 |
| ADR-0009-C10 | Mount changes, interrupted publication, stale workers, stream pins, garbage collection, source custody and cross-volume moves MUST each have explicit recovery ownership. | V02 |
| ADR-0009-C11 | Existing historical media MUST be treated as read-only initially; later cleanup MUST remain separate from ordinary inbound policy. | V08 |

## 7. Consequences and trade-offs

### Positive consequences

- A Track becomes playable as soon as identity, audio and membership resolve,
  without a delayed promotion phase.
- Duplicate-heavy arrivals reuse verified bytes and avoid repeated conversion.
- The Catalog spans local and network volumes without fragmenting identity.
- Bounded, independent enrichment lets provider or AI failure degrade metadata
  quality instead of blocking playback.
- Idempotent effects make retries safe under at-least-once execution.

### Negative consequences and risks

- Filesystem/database atomicity is not assumed, so publication, recovery and
  backup need an explicit consistency contract.
- Mount changes, interrupted publication, stale workers, stream pins, garbage
  collection, source custody and cross-volume moves each need recovery
  ownership; missing ownership leaves orphaned or lost objects.
- Normalization commits to a 320 kbps CBR MP3 default, which is a quality and
  storage trade-off for non-MP3 sources.
- Existing historical media remains read-only, so cleanup is deferred to a
  separate decision rather than being resolved here.
- Provider or AI enrichment can lag, leaving metadata incomplete but playable.

### Compatibility and product behavior

The decision preserves existing MP3 files and does not rewrite historical media.
It changes when content becomes playable (no separate promotion phase) and how
duplicates are handled (byte reuse with independent identity and membership).
Clients see the same catalog contract; the visible effect is earlier availability
and fewer redundant conversions. MQS admission added by
[ADR-0013](0013-quality-assessment.md) applies to inbound quality decisions, and
[ADR-0014](0014-reporting-by-design.md) requires source outcomes to be reportable
without changing this workflow.

## 8. Security, privacy and data integrity

The critical integrity controls are mount identity verification, idempotent
effects and explicit recovery ownership. Writing to a substituted volume can
destroy data, so mount verification precedes writes. Publication and deletion
must be fenced so a stale worker cannot commit after a newer attempt. Stream pins
protect in-use objects from reclamation. Source custody keeps inbound material
until it is deliberately consumed. Provider and AI integrations are optional and
must not bypass identity conflict checks or manual locks, so an external service
cannot override an operator correction. No credential material is stored in the
media path; protected objects follow the same no-binary-database boundary as
[ADR-0008](0008-headless-services-and-storage-boundary.md).

## 9. Performance, memory and operational implications

No benchmark is recorded in the original record. Recorded operational properties
are: conversion is limited to content that needs it, duplicate arrivals avoid
re-inspection and re-conversion through byte reuse, and enrichment no longer sits
in the critical path to playback. Network volume availability and mount
verification add latency to the start of an ingestion attempt. Recovery
behavior is a first-class operational requirement: interrupted publication,
stale workers and cross-volume moves must be detectable and repairable.
Validation items V10–V13 in the register track throughput, mount semantics and
recovery evidence; this record does not claim a measured result. The as-built
pipeline documents current bounds and scan limits separately in
[ADR-0018](0018-ingestion-pipeline-as-built.md).

## 10. Implementation, migration and recovery

Detailed contracts are
[api/design/architecture/03-storage-and-media.md](../../api/design/architecture/03-storage-and-media.md),
[api/design/architecture/04-ingestion-and-metadata.md](../../api/design/architecture/04-ingestion-and-metadata.md)
and
[api/design/architecture/08-migration.md](../../api/design/architecture/08-migration.md).
Implementation must provide registered Storage Volumes, mount identity
verification, a recoverable publication workflow, independent byte/identity/
membership resolution, idempotent effects, the normalization default, bounded
enrichment and stage/timing/disposition logging.

Migration must treat existing historical media as read-only and must keep later
cleanup separate from ordinary inbound policy. Recovery sequences for each named
failure mode (mount change, interrupted publication, stale worker, stream pin,
garbage collection, source custody, cross-volume move) must be defined before
conformance is claimed. This record was migrated on 2026-12-05 with its substance
unchanged; recovery of the pre-migration document is a Git operation on the
migration commit.

## 11. Verification and architectural fitness

| Verification ID | Constraint(s) | Test/check or review method | Expected result | Evidence/status |
|---|---|---|---|---|
| V01 | ADR-0009-C01 | Import across two registered volumes, then query the Catalog | One Catalog with location references; no second identity per volume | Planned; validation V01/V11 and acceptance A24–A34 |
| V02 | ADR-0009-C02, C10 | Mount substitution and remount scenarios, interrupted publication and stale-worker injection | Writes abort on unverified mount identity; each failure has a defined recovery outcome | Planned; validation V11 |
| V03 | ADR-0009-C03 | End-to-end import with providers offline | Track is published and playable without a separate promotion phase | Planned; acceptance A12 |
| V04 | ADR-0009-C04 | Byte-identical, differently encoded and fingerprint-similar fixtures | Byte reuse, identity and membership are decided separately | Planned; acceptance A08 |
| V05 | ADR-0009-C05 | Retry and duplicate-delivery of the same work unit | One published object and one set of counters; no duplicate identities | Planned; validation V03 and acceptance A11 |
| V06 | ADR-0009-C06 | Non-MP3 and existing-MP3 fixtures through normalization | Non-MP3 becomes 320 kbps CBR MP3 at 48 kHz; existing MP3 is preserved | Planned; validation V10 |
| V07 | ADR-0009-C07, C08 | Enrichment provider outage, rate limiting and conflicting provider data | Playable publication proceeds; conflicts and locks are respected | Planned; validation V10 |
| V08 | ADR-0009-C09, C11 | Log review and historical-media read-only check | Stage, timing and disposition are visible; historical media is unmodified | Planned; validation V16 and acceptance A24–A34 |

The original record cites validation V01, V03–V04, V10–V13 and V16 and acceptance
A24–A34. Those items are open or partial in the migrated register; no check is
reported as passed here.

## 12. Related decisions and references

| Relationship | Reference | Explanation |
|---|---|---|
| Amended by | [ADR-0013](0013-quality-assessment.md) | 0.2.0 amendment: MQS admission and quality rules applied to inbound material |
| Amended by | [ADR-0014](0014-reporting-by-design.md) | 0.2.0 amendment: source outcome and timing capture required |
| Related | [ADR-0013](0013-quality-assessment.md) | Quality assessment selects metadata and preferred audio for these volumes |
| Related | [ADR-0014](0014-reporting-by-design.md) | Ingestion outcomes become reportable business facts |
| Related | [ADR-0018](0018-ingestion-pipeline-as-built.md) | As-built reconstruction of the implemented pipeline stages, fencing and bounds |
| Related | [ADR-0008](0008-headless-services-and-storage-boundary.md) | No binary objects in the database; filesystem objects with metadata references |
| Requirement | [api/design/architecture/03-storage-and-media.md](../../api/design/architecture/03-storage-and-media.md) | Storage and media contract |
| Requirement | [api/design/architecture/04-ingestion-and-metadata.md](../../api/design/architecture/04-ingestion-and-metadata.md) | Ingestion and metadata contract |
| Requirement | [api/design/architecture/08-migration.md](../../api/design/architecture/08-migration.md) | Migration contract |
| Evidence | [api/design/VALIDATION.md](../../api/design/VALIDATION.md) | Validation items V01, V03–V04, V10–V13 and V16 cited by the original record |
| Evidence | [api/design/ACCEPTANCE.md](../../api/design/ACCEPTANCE.md) | Acceptance scenarios A24–A34 cited by the original record |
| Evidence | [migration-metadata.json](../evidence/adr-migration/migration-metadata.json) | Authoritative migration mapping and legacy exception record |

## 13. Decision authority and lifecycle history

| Date | Event | Authority | Reference / explanation |
|---|---|---|---|
| Not recorded | Proposed | Not recorded | Baseline 0.1.0 direction, decision register D16–D20 |
| 2026-11-28 | Accepted | Not preserved | The pre-migration index reported this date; the original approving authority and reference were not preserved and are tracked as exception LEGACY-APPROVAL-0009 |
| 2026-11-29 | Amended by ADR-0013 and ADR-0014 (0.2.0) | Not preserved | MQS admission/quality rules and source outcome/timing capture added |
| 2026-12-05 | Migrated to the flat ADR repository | Repository migration under owner instruction of 2026-12-05 | [ADR-0006](0006-flat-adr-directory-governance.md); content normalized, historical status preserved |

The record remains Accepted. The migration did not reapprove it and did not
demote it. The missing original approval provenance requires a separate owner
confirmation or durable approval artifact.

## 14. As-built reconstruction and outstanding decisions

This is not an as-built reconstruction; it records the accepted architectural
direction. The implemented pipeline is reconstructed separately in
[ADR-0018](0018-ingestion-pipeline-as-built.md), which is Proposed and awaits
owner confirmation. Outstanding items:

- Original approval authority and reference are not preserved (exception
  LEGACY-APPROVAL-0009).
- Recovery ownership for each named failure mode is required but the specific
  procedural definitions are not part of this record.
- Provider/AI dependency choices and licensing review remain outside this
  record.
- Validation V01, V03–V04, V10–V13 and V16 and acceptance A24–A34 have no
  recorded execution evidence here.
