---
id: ADR-0013
title: "Deterministic quality assessment and independent reconciliation"
status: Accepted
record_kind: decision
scope: platform
components:
  - api
categories:
  - quality
  - mqs
  - identity
summary: "Melodee Quality Score with mandatory validation, independent metadata, audio and identity confidence, and deterministic versioned scoring."
date_recorded: "2026-11-29"
date_proposed: null
date_accepted: "2026-11-29"
date_rejected: null
date_superseded: null
decision_authority: null
decision_reference: null
status_authority: null
status_reference: null
supersedes: []
superseded_by: []
amends:
  - ADR-0007
  - ADR-0009
amended_by: []
refines: []
related_adrs:
  - ADR-0007
  - ADR-0009
  - ADR-0018
legacy_ids:
  - "api/0007"
  - "design/adr/api/0007-quality-assessment.md"
qualification: "Legacy record migrated into the flat ADR repository on 2026-12-05. Original approval authority and reference were not preserved; tracked as exception LEGACY-APPROVAL-0013. Historical status is preserved; it amends ADR-0007 and ADR-0009 as recorded."
---

# ADR 0013 — Deterministic quality assessment and independent reconciliation

## 1. Context and problem statement

The collector needs a reliable way to decide which equivalent inbound Track
contributes better audio or metadata. A single opaque ranking, a nominal bitrate,
or the number of metadata providers called cannot establish correctness. The
legacy Track schema is a useful field inventory but couples several
responsibilities. Efficient duplicate prevention and reporting require explicit
assessment data before publication.

The problem is that "quality" mixes several independent questions: is the audio
valid, is the metadata complete and justified, how good is the encoding, and how
confident is the identity match. Collapsing them into one opaque rank makes the
result unauditable and lets an accidental ordering of bits dominate the outcome.
Assessment facts must also exist before publication, or duplicate prevention and
reporting are reconstructed after the fact.

This record is the 0.2.0 direction (decision register D31–D34) dated 2026-11-29.
It amends the accepted 0.1.0 records for quality selection and required admission
facts. It is a legacy record migrated to the flat ADR repository; its original
approval authority was not preserved.

## 2. Requirements and decision drivers

| Requirement or constraint | Source/reference | Impact on this decision |
|---|---|---|
| Reliably decide which equivalent inbound Track contributes better audio or metadata | Recorded context in this ADR | Quality must be decomposed into independently verified assessment dimensions |
| A single opaque ranking, nominal bitrate or provider count cannot establish correctness | Recorded context in this ADR | No single opaque rank may be the basis of identity or deletion |
| Explicit assessment data before publication | Recorded context in this ADR | Assessments are persisted with the admission decision, not reconstructed later |
| Identity must not be decided by quality score | Recorded decision and rejected alternatives in this ADR; [ADR-0007](0007-canonical-catalog.md) | CMA establishes equivalence first; scores never decide identity |
| Mandatory facts must be present or resolved | Recorded decision in this ADR; [ACCEPTANCE](../../api/design/ACCEPTANCE.md) A55–A65 | Missing facts route to resolution or review; no invented placeholders |
| Operator and authorized editor visibility of significant decisions | Recorded consequences in this ADR | Scores, query fields and significant decisions are inspectable |
| No binary objects in the database | Recorded decision in this ADR; [ADR-0008](0008-headless-services-and-storage-boundary.md) | Audio and other binary evidence stay outside the database |
| Preferred audio must not change automatically without calibration | Recorded consequences in this ADR | Unattended quality replacement requires representative evidence first |

## 3. Alternatives considered

The original record lists its rejected alternatives explicitly. They are
preserved here with the recorded reasons.

| Alternative | Advantages | Disadvantages and risks | Disposition |
|---|---|---|---|
| Raw bitmask numerical ordering as the quality ranking | Simple comparison of stored integers | High bits accidentally dominate meaningful quality factors, so the ranking is arbitrary | Rejected |
| Whole-input winner: choose one input as the source of both metadata and audio | Simple selection rule | Throws away better metadata or audio from the losing input | Rejected |
| Score-based duplicate identity or deletion (including equal high scores) | Fewer manual decisions | Unsafe even when two candidates score equally high; a score cannot establish identity | Rejected |
| Re-encode existing MP3 to raise the nominal bitrate | Nominal bitrate increases | Does not recover fidelity and contradicts decision D17 | Rejected |
| Independent versioned facts, deterministic scoring and independent metadata/audio selection | Auditable, reproducible, preserves the better of each input | Requires explicit policy versions and calibration before automation | Selected |

## 4. Decision

The recorded decision is:

1. Introduce Melodee Quality Score (MQS), with mandatory validation, metadata
   quality, audio quality and independent CMA identity confidence.
2. Represent verified facts with versioned independent compact integer flags;
   compute scores deterministically under an explicit policy.
3. Require valid audio and resolved Track title, membership position, Release
   title/year, main Release Artist and appropriate Track Artist Credits.
4. Missing mandatory information goes through resolution or review rather than
   invented placeholders.
5. First establish Track equivalence with CMA.
6. Select the best justified metadata and preferred audio independently,
   preserving identity, locks, memberships and listener state.
7. The Melodee Catalog is a first-class metadata provider; validated applicable
   local facts receive highest automated trust without counting prior unverified
   claims as independent corroboration.
8. Retain compact source/encoding provenance.
9. No audio or other binary objects in the database.

This record amends [ADR-0007](0007-canonical-catalog.md) for quality selection and
[ADR-0009](0009-storage-and-ingestion.md) for the required admission facts. CMA
identity remains authoritative; the amendment adds assessment and selection, it
does not transfer identity authority to the score.

## 5. Rationale

Recorded rationale, taken from the context and decision text: the collector needs
a reliable way to decide which equivalent inbound Track contributes better audio
or metadata, and a single opaque ranking, a nominal bitrate or the number of
metadata providers called cannot establish correctness. The legacy Track schema
is a useful field inventory but couples several responsibilities, and efficient
duplicate prevention and reporting require explicit assessment data before
publication.

Inferred from the recorded decision text: independent, versioned facts make every
score reproducible and explainable, so an operator can see which dimension drove
a decision; separating metadata and audio selection preserves the best of each
input; and treating the Melodee Catalog as a first-class provider gives validated
local facts high automated trust without letting repeated unverified claims look
like independent corroboration.

## 6. Binding architectural constraints and invariants

| Constraint ID | Required or prohibited behavior | Verification reference |
|---|---|---|
| ADR-0013-C01 | MQS MUST cover mandatory validation, metadata quality, audio quality and independent CMA identity confidence as distinct dimensions. | V01 |
| ADR-0013-C02 | Verified facts MUST be represented as versioned independent compact integer flags, and scores MUST be deterministic under an explicit recorded policy version. | V02 |
| ADR-0013-C03 | A Track MUST NOT be admitted without valid audio and resolved Track title, membership position, Release title/year, main Release Artist and appropriate Track Artist Credits. | V03 |
| ADR-0013-C04 | Missing mandatory information MUST route to resolution or review; the system MUST NOT invent titles, years, Artists, credits or placeholders. | V03 |
| ADR-0013-C05 | Track equivalence MUST be established with CMA before any quality-based selection. | V04 |
| ADR-0013-C06 | Metadata selection and preferred-audio selection MUST be decided independently and MUST preserve identity, locks, memberships and listener state. | V05 |
| ADR-0013-C07 | The Melodee Catalog MUST be treated as a first-class metadata provider; validated applicable local facts receive highest automated trust and prior unverified claims MUST NOT count as independent corroboration. | V02 |
| ADR-0013-C08 | Compact source and encoding provenance MUST be retained for every assessment. | V06 |
| ADR-0013-C09 | No audio or other binary object MAY be stored in the database as quality or provenance evidence. | V06 |
| ADR-0013-C10 | An assessment MUST record scope, input revisions, provenance, flags, status and policy version; stale or unknown values MUST NOT be treated as zero. | V07 |
| ADR-0013-C11 | Scores, query fields and significant quality decisions MUST be visible to authorized editors and operators. | V08 |
| ADR-0013-C12 | Unattended quality replacement MUST NOT be enabled until field rules, scoring rubric and automatic-upgrade margin are validated with representative evidence; a policy change alone MUST NOT remove playable Tracks or inflate physical improvement statistics. | V09 |

## 7. Consequences and trade-offs

### Positive consequences

- Quality decisions become auditable and reproducible through versioned facts and
  an explicit policy.
- Better metadata and better audio can be taken from different inputs instead of
  discarding one input entirely.
- Duplicate prevention and storage reporting gain explicit assessment data at the
  point of publication.
- Validated local catalog facts reduce dependence on external metadata providers.
- Operators and authorized editors can inspect why the system preferred one
  candidate over another.

### Negative consequences and risks

- Assessments require scope, input revisions, provenance, flags, status and
  policy version, so storage and bookkeeping grow beyond a single score column.
- Stale or unknown values are not zero; mishandling them can make an old
  assessment look better than a current one.
- Automatic preferred-audio replacement remains unsafe until the rubric and
  upgrade margin are calibrated, so the system stays conservative by default.
- Policy changes can be mistaken for physical improvement; the record explicitly
  forbids inflating improvement statistics that way.
- No audio or binary evidence may be stored in the database, which constrains how
  quality evidence is inspected.

### Compatibility and product behavior

The amendment changes admission requirements and enables quality-based selection;
it does not change canonical identity, which remains with CMA. Existing playable
tracks are not removed by a policy change. Scores and significant decisions are
visible to authorized users, so the change is observable rather than silent. The
as-built ingestion pipeline records how admission currently behaves in
[ADR-0018](0018-ingestion-pipeline-as-built.md); that record is Accepted
(2026-12-05) and does not authorize changes.

## 8. Security, privacy and data integrity

Assessment integrity is the core concern: a false fact or a mistreated stale value
could replace better audio or admit an incomplete Track. Versioned facts,
recorded policy versions and status fields make stale and unknown values explicit.
Quality-based selection must preserve locks so an operator correction cannot be
overridden by an automated score. Selection must preserve listener state and
memberships, which prevents a quality upgrade from detaching favorites or
playlists. Access to scores and decisions is limited to authorized editors and
operators. No audio or binary evidence is stored in the database, consistent with
[ADR-0008](0008-headless-services-and-storage-boundary.md), so database backups
remain free of media payloads.

## 9. Performance, memory and operational implications

No benchmark is recorded in the original record. The decision has clear cost
implications: assessment requires decoding and inspection before publication, and
the field/rubric calibration is a prerequisite for automation. Storing compact
integer flags rather than unstructured blobs keeps assessments cheap to query.
Because unattended quality replacement is gated on representative evidence,
operational risk is traded for manual review effort until calibration exists.
Validation items V22–V24 (alongside V01, V04 and V12) track field rules, scoring
and calibration evidence; those items are open or partial in the register, so no
measured result is claimed here.

## 10. Implementation, migration and recovery

The detailed contract is
[api/design/architecture/09-mqs.md](../../api/design/architecture/09-mqs.md).
Implementation must provide the assessment record (scope, input revisions,
provenance, flags, status, policy version), deterministic scoring under an
explicit policy, mandatory-fact admission with review routing, independent
metadata and audio selection, the catalog-as-provider trust rule, compact
provenance, and operator visibility.

Migration must not reinterpret existing assessments under a new policy silently:
a policy version change is a recorded event, and stale or unknown values stay
distinguishable from zero. Recovery of an undesired replacement uses the retained
provenance and the previous preferred reference; automated reversal is not
promised by this record. This record was migrated on 2026-12-05 with its substance
unchanged; recovery of the pre-migration document is a Git operation on the
migration commit.

## 11. Verification and architectural fitness

| Verification ID | Constraint(s) | Test/check or review method | Expected result | Evidence/status |
|---|---|---|---|---|
| V01 | ADR-0013-C01 | Assessment fixture review across validation, metadata, audio and identity dimensions | Four distinct dimensions are recorded; no single opaque rank substitutes for them | Planned; validation V22 |
| V02 | ADR-0013-C02, C07 | Recompute scores from stored facts under a recorded policy version; repeat runs | Identical facts and policy yield identical scores; catalog facts are highest automated trust; prior claims do not corroborate themselves | Planned; validation V22 |
| V03 | ADR-0013-C03, C04 | Admit inputs missing each mandatory fact | Each routes to resolution or review; nothing is published with invented data | Planned; validation V22 and acceptance A55–A65 |
| V04 | ADR-0013-C05 | Ambiguous equivalent inputs | Equivalence is established with CMA before quality selection | Planned; acceptance A08 |
| V05 | ADR-0013-C06 | Input with better metadata than audio, and the reverse; locked and listener-state-bearing Track | Metadata and audio are selected independently; locks, memberships and state are preserved | Planned; acceptance A10 |
| V06 | ADR-0013-C08, C09 | Provenance inspection and database payload check | Compact source/encoding provenance exists; no audio or binary object is in the database | Planned; validation V04 |
| V07 | ADR-0013-C10 | Stale and unknown fact scenarios | Stale/unknown values are distinguishable and not scored as zero | Planned; validation V23 |
| V08 | ADR-0013-C11 | Authorized and unauthorized viewer checks | Authorized editors and operators can inspect scores and decisions; others cannot | Planned |
| V09 | ADR-0013-C12 | Calibration review before enabling unattended replacement; policy-change simulation | Automation is off until rubric and margin evidence exist; no playable Track is removed by a policy change alone | Planned; validation V24 |

The original record cites validation V22–V24 alongside V01, V04 and V12, and
acceptance A55–A65. Those items are open or partial in the migrated register; no
check is reported as passed here.

## 12. Related decisions and references

| Relationship | Reference | Explanation |
|---|---|---|
| Amends | [ADR-0007](0007-canonical-catalog.md) | Adds mandatory validation and metadata/audio quality selection; CMA identity remains authoritative |
| Amends | [ADR-0009](0009-storage-and-ingestion.md) | Adds MQS admission facts and quality rules to inbound ingestion |
| Related | [ADR-0007](0007-canonical-catalog.md) | Canonical identity model that MQS assesses without replacing |
| Related | [ADR-0009](0009-storage-and-ingestion.md) | Storage and ingestion workflow whose admission rules this record extends |
| Related | [ADR-0018](0018-ingestion-pipeline-as-built.md) | As-built reconstruction records the implemented MQS admission path |
| Requirement | [api/design/architecture/09-mqs.md](../../api/design/architecture/09-mqs.md) | Detailed MQS contract |
| Evidence | [api/design/VALIDATION.md](../../api/design/VALIDATION.md) | Validation items V22–V24 cited by the original record |
| Evidence | [api/design/ACCEPTANCE.md](../../api/design/ACCEPTANCE.md) | Acceptance scenarios A55–A65 cited by the original record |
| Evidence | [migration-metadata.json](../evidence/adr-migration/migration-metadata.json) | Authoritative migration mapping and legacy exception record |

## 13. Decision authority and lifecycle history

| Date | Event | Authority | Reference / explanation |
|---|---|---|---|
| Not recorded | Proposed | Not recorded | 0.2.0 direction, decision register D31–D34 |
| 2026-11-29 | Accepted | Not preserved | The pre-migration index reported this date; the original approving authority and reference were not preserved and are tracked as exception LEGACY-APPROVAL-0013 |
| 2026-12-05 | Migrated to the flat ADR repository | Repository migration under owner instruction of 2026-12-05 | [ADR-0006](0006-flat-adr-directory-governance.md); content normalized, historical status preserved |

The record remains Accepted. The migration did not reapprove it and did not
demote it. The amendments to [ADR-0007](0007-canonical-catalog.md) and
[ADR-0009](0009-storage-and-ingestion.md) are recorded reciprocally in those
records. The missing original approval provenance requires a separate owner
confirmation or durable approval artifact.

## 14. As-built reconstruction and outstanding decisions

This is not an as-built reconstruction; it records the accepted 0.2.0 direction.
The implemented admission path is documented separately in
[ADR-0018](0018-ingestion-pipeline-as-built.md). Outstanding items:

- Original approval authority and reference are not preserved (exception
  LEGACY-APPROVAL-0013).
- Field rules, scoring rubric and automatic-upgrade margin still require
  representative calibration evidence (V23–V24) before unattended quality
  replacement.
- Preferred-audio upgrade policy keeps the incumbent until that calibration
  exists, as recorded in the as-built ingestion record.
- Validation V22–V24 and acceptance A55–A65 have no recorded execution evidence
  here.
