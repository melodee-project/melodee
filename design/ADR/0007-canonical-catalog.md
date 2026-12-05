---
id: ADR-0007
title: "Canonical Catalog and shared membership"
status: Accepted
record_kind: decision
scope: platform
components:
  - api
  - admin-ui
  - cli
categories:
  - catalog
  - identity
  - metadata
summary: "Canonical Artist, Release and Track identity with structured credits, shared Release membership and canonical listener state."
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
refines: []
related_adrs:
  - ADR-0013
legacy_ids:
  - "api/0001"
  - "design/adr/api/0001-canonical-catalog.md"
qualification: "Legacy record migrated into the flat ADR repository on 2026-12-05. The acceptance date is the baseline date reported by the pre-migration API ADR index; original approval authority and reference were not preserved. Tracked as exception LEGACY-APPROVAL-0007. Historical status is preserved; the record is not reapproved or automatically demoted."
---

# ADR 0007 — Canonical Catalog and shared membership

## 1. Context and problem statement

Commercial reissues and compilations repeatedly introduce equivalent audio under
different Releases. Compound Artist billing introduces fabricated Artist
identities. When listener state attaches to those copies, a favorite appears to
disappear when the listener finds another copy. The product's intended interaction
is finding and playing a Track by an Artist.

The problem is therefore not only matching: it is deciding what a listener's
favorite, rating or history belong to. A catalog keyed on source occurrences
makes equivalent audio compete for state; a catalog keyed on guessed
normalization makes genuinely distinct performances collapse. The decision is
necessary before ingestion, search, playlists and portability can share one
identity model. Without it, every downstream area would invent its own identity
rules.

This record is the baseline 0.1.0 direction (decision register D02–D09) dated
2026-11-28. It is a legacy record migrated to the flat ADR repository; its
original approval authority was not preserved.

## 2. Requirements and decision drivers

| Requirement or constraint | Source/reference | Impact on this decision |
|---|---|---|
| The product interaction is finding and playing a Track by an Artist | Recorded context in this ADR | Identity must be Artist/Track centred, not source-file centred |
| Listener state must survive finding another copy of the same audio | Recorded context in this ADR | Favorites and history attach to canonical identities |
| Every published Release has exactly one main Artist | Recorded decision in this ADR; [ACCEPTANCE](../../api/design/ACCEPTANCE.md) A06 | Requires the reserved Various Artists identity for collections |
| Compound billing must not fabricate Artists | Recorded context in this ADR; [ACCEPTANCE](../../api/design/ACCEPTANCE.md) A02 | Requires structured credits and a resolution path for uncertainty |
| Materially distinct live, remix, cover and alternate Tracks remain distinct | Recorded decision in this ADR; A07 | Similarity evidence cannot authorize collapse by itself |
| Native domain terminology Artist, Release, Track | Recorded decision in this ADR; A01 | External protocol vocabulary stays at documented boundaries |
| Compatibility clients with a single-parent model must still resolve occurrences | Recorded consequences in this ADR | Adapters may carry external occurrence identifiers while canonical state stays unified |
| Independently validated quality selection after 0.2.0 | [ADR-0013](0013-quality-assessment.md) | Admission and metadata/audio selection are governed by MQS; CMA identity remains authoritative |

## 3. Alternatives considered

The original record states its decision directly and does not tabulate the
options. The alternatives below are the ones its recorded context and decision
text rule out; the disposition is attributed to the recorded decision, not to a
separately minuted debate.

| Alternative | Advantages | Disadvantages and risks | Disposition |
|---|---|---|---|
| Source- or copy-scoped identity (state attaches to the Release occurrence) | No merge or matching machinery | A favorite disappears when the listener finds another copy; playback state fragments across reissues | Rejected by the recorded decision |
| Canonical identity proven by normalized name alone | Simple, explainable | Creates false merges; real homonyms collapse and compound billing fabricates Artists | Rejected: normalization supplies evidence, never a universal identity proof |
| Collapse every similar title/duration into one Track | Fewer rows, simple playback | Loses deliberate live, remix, cover and alternate performances | Rejected: materially distinct Tracks remain distinct |
| Canonical Artists and Tracks with structured credits, shared Release membership and per-Release ordering | State follows the listener; reissues amalgamate; exclusive tracks stay addressable | Matching, correction and concurrent creation become core domain responsibilities | Selected |

## 4. Decision

The recorded decision is:

1. Use canonical Artist and Track identities with structured credits.
2. A canonical Release can amalgamate accepted equivalent originals and eligible
   studio additions from later sources.
3. Virtual Releases have their own metadata and order while referencing shared
   Tracks, including exclusive Tracks.
4. Every published Release has exactly one main Artist, using the reserved
   Various Artists identity where appropriate.
5. Track, Release Membership, Playlist Entry and Media Asset are distinct
   concepts.
6. Favorites and history attach to canonical identities.
7. Deliberate, materially distinct live, remix, cover and alternate Tracks remain
   distinct.
8. Native terminology is Artist, Release and Track.

A Release membership is not the Track. Playing a Track through any membership is
the same canonical Track, while the membership carries per-Release position and
presentation. External protocol adapters may need occurrence identifiers for
clients whose model assumes a single parent Release; that is an adapter concern
and does not create a second canonical identity.

The 0.2.0 amendment by [ADR-0013](0013-quality-assessment.md) governs independent
mandatory validation and metadata and audio quality selection. CMA identity
remains authoritative. What is explicitly unchanged is the identity model itself:
no later amendment in this record transfers identity authority away from CMA.

## 5. Rationale

Recorded rationale, taken from the context and decision text: the intended product
interaction is finding and playing a Track by an Artist, and listener state that
vanishes across reissues breaks that interaction. Structured credits are the
mechanism that lets compound billing resolve to real Artists without fabricating
composites, and a single main Release Artist keeps collection Releases
addressable through the reserved Various Artists identity.

Inferred from the recorded decision text: keeping Track, membership, playlist
entry and media asset separate lets byte reuse, canonical identity and Release
membership be decided independently, which is what makes amalgamation and
per-Release ordering compatible. The record deliberately accepts weaker promises
in exchange: normalization and fingerprints remain evidence, and history is
recoverable through recorded merge/split provenance rather than perfectly
reversible.

## 6. Binding architectural constraints and invariants

| Constraint ID | Required or prohibited behavior | Verification reference |
|---|---|---|
| ADR-0007-C01 | Canonical Artist and Track identities MUST be the identity that listener state references; favorites and history MUST NOT attach to a Release occurrence or source file. | V01 |
| ADR-0007-C02 | Track, Release Membership, Playlist Entry and Media Asset MUST remain distinct concepts with distinct persistence and lifecycle. | V02 |
| ADR-0007-C03 | A canonical Release MAY amalgamate accepted equivalent originals and eligible studio additions; a Virtual Release MUST keep its own metadata and order while referencing shared Tracks, including exclusive Tracks. | V03 |
| ADR-0007-C04 | Every published Release MUST have exactly one main Artist, using the reserved Various Artists identity where a confirmed collection requires it and never as a silent fallback for unresolved attribution. | V03 |
| ADR-0007-C05 | Materially distinct live, remix, cover and alternate Tracks MUST remain distinct; a shared title, duration or composition MUST NOT by itself authorize collapse. | V04 |
| ADR-0007-C06 | Compound billing MUST NOT create fabricated composite Artists; uncertain attribution MUST remain reviewable instead of being guessed. | V04 |
| ADR-0007-C07 | Normalized names and fingerprints MUST remain evidence only; they MUST NOT become a universal unique constraint or automatic merge proof. | V04 |
| ADR-0007-C08 | Merge and split MUST record provenance; the system MUST NOT claim unlimited perfect historical reversal. | V05 |
| ADR-0007-C09 | Domain-facing vocabulary MUST be Artist, Release and Track; external protocol and source terms MUST appear only at documented boundaries. | V06 |
| ADR-0007-C10 | Quality-driven admission and metadata/audio selection MUST follow [ADR-0013](0013-quality-assessment.md); CMA identity remains authoritative. | V07 |

## 7. Consequences and trade-offs

### Positive consequences

- Listener state follows the Track, so finding another copy no longer loses a
  favorite or history entry.
- Reissues and compilations can grow one canonical Release with recorded
  membership instead of multiplying identities.
- Structured credits make compound billing representable without fabricated
  Artists.
- Separate Track, membership, playlist-entry and asset concepts let ingestion
  reuse bytes and re-decide membership without changing canonical identity.
- Adapters can serve single-parent protocol models from unified canonical state.

### Negative consequences and risks

- Matching, correction and concurrent creation become core domain
  responsibilities rather than ingestion-time conveniences.
- Merge and split require provenance and review tooling; unlimited perfect
  historical reversal is explicitly not promised.
- An incorrect merge is destructive to listener state until the recorded
  provenance is used to reverse it; the record does not authorize destructive
  cleanup on uncertain evidence.
- Adapters may need external occurrence identifiers, adding per-client mapping
  work.

### Compatibility and product behavior

The record establishes the identity model consumed by query, playlists,
portability, statistics and every client. It authorizes no protocol change by
itself; compatibility clients with a single-parent model are served through
adapter mappings. The 0.2.0 amendment adds MQS admission and quality selection
without changing canonical identity authority.

## 8. Security, privacy and data integrity

The decision is an integrity decision rather than an access-control decision.
The binding risks are identity corruption and destructive cleanup: a false merge
or split alters favorites, history and statistics for real listeners. The
record therefore requires recorded merge/split provenance, reviewable uncertain
attribution and no automatic collapse based on normalized names or fingerprints.
Listener state remains attached to the owning account under the query and session
boundaries defined by [ADR-0011](0011-query-and-user-state.md),
[ADR-0010](0010-native-authentication.md) and
[ADR-0015](0015-browser-session-boundary.md). No credentials or protected objects
are involved in catalog identity.

## 9. Performance, memory and operational implications

No performance target or measurement is recorded in the original record. The
decision has predictable operational effects: identity resolution and concurrent
creation become hot paths, and merge/split history must be retained. The record
makes no claim about index or projection design; structured catalog metadata is
reasoned about separately in [ADR-0008](0008-headless-services-and-storage-boundary.md),
which requires derived projections and indexes to be justified by measured access
patterns. Verification of scale behavior is tracked through the open validation
register rather than asserted here.

## 10. Implementation, migration and recovery

The detailed contract is
[api/design/architecture/01-catalog.md](../../api/design/architecture/01-catalog.md).
Implementation must provide canonical Artist, Release and Track persistence,
Release membership with ordering, structured credits, the reserved Various
Artists identity, merge/split provenance and review routing for unresolved
attribution. Migration of existing collections is a separate activity: historical
media is initially read-only under [ADR-0009](0009-storage-and-ingestion.md), and
any later cleanup is separate from ordinary inbound policy.

Recovery is by recorded merge/split provenance and re-resolution, not by claiming
perfect reversal. This record was migrated on 2026-12-05 with its substance
unchanged; recovery of the pre-migration document is a Git operation on the
migration commit.

## 11. Verification and architectural fitness

| Verification ID | Constraint(s) | Test/check or review method | Expected result | Evidence/status |
|---|---|---|---|---|
| V01 | ADR-0007-C01 | Import a Release, then find an equivalent copy elsewhere; check favorite and history references | Both copies resolve to one canonical Track and the state does not move | Planned; acceptance A04/A05 and validation V02–V03 are open in the register |
| V02 | ADR-0007-C02 | Schema and domain review of Track, membership, playlist entry and asset | No concept is collapsed into another; occurrences keep their own identity | Planned |
| V03 | ADR-0007-C03, C04 | Amalgamated-Release and Virtual-Release scenarios, including Various Artists collections | One canonical Release with recorded membership; exactly one main Artist; exclusives retained | Planned; acceptance A04–A06 |
| V04 | ADR-0007-C05, C06, C07 | Live/remix/cover and homonym fixtures; compound-billing fixtures | Distinct performances stay distinct; no fabricated Artists; no automatic merge | Planned; acceptance A02, A03, A07 |
| V05 | ADR-0007-C08 | Merge then split with listener state attached | State and references are restored from provenance, with documented limits | Planned; acceptance A09; validation V03 |
| V06 | ADR-0007-C09 | Contract, label, CLI help, log and domain-code inspection | Artist, Release and Track are consistent; external terms only at boundaries | Planned; acceptance A01 |
| V07 | ADR-0007-C10 | MQS admission and quality-selection tests | Quality selection follows ADR-0013 while CMA decides identity | Planned; see [ADR-0013](0013-quality-assessment.md) V01–V06 |

The original record cites validation V01–V03 and V07 and acceptance A01–A11 and
A47. The validation register states that every item is open at baseline 0.2.0;
accordingly no check is reported as passed here. Acceptance A47 is a cross-cutting
scenario and is verified with the query and state records that consume this
identity model.

## 12. Related decisions and references

| Relationship | Reference | Explanation |
|---|---|---|
| Amended by | [ADR-0013](0013-quality-assessment.md) | The 0.2.0 amendment: mandatory validation and metadata/audio quality selection; CMA identity stays authoritative |
| Related | [ADR-0013](0013-quality-assessment.md) | Admission and quality rules that act on this identity model |
| Related | [ADR-0009](0009-storage-and-ingestion.md) | Physical storage, byte reuse and recoverable ingestion operate on these canonical identities |
| Requirement | [api/design/architecture/01-catalog.md](../../api/design/architecture/01-catalog.md) | Detailed catalog contract referenced by the original record |
| Evidence | [api/design/VALIDATION.md](../../api/design/VALIDATION.md) | Validation items V01–V03 and V07 cited by the original record |
| Evidence | [api/design/ACCEPTANCE.md](../../api/design/ACCEPTANCE.md) | Acceptance scenarios A01–A11 and A47 cited by the original record |
| Evidence | [migration-metadata.json](../evidence/adr-migration/migration-metadata.json) | Authoritative migration mapping and legacy exception record |

## 13. Decision authority and lifecycle history

| Date | Event | Authority | Reference / explanation |
|---|---|---|---|
| Not recorded | Proposed | Not recorded | Baseline 0.1.0 direction, decision register D02–D09 |
| 2026-11-28 | Accepted | Not preserved | The pre-migration API ADR index reported this baseline date; the original approving authority and reference were not preserved and are tracked as exception LEGACY-APPROVAL-0007 |
| 2026-11-29 | Amended by ADR-0013 (0.2.0) | Not preserved | [ADR-0013](0013-quality-assessment.md) adds MQS admission and quality selection |
| 2026-12-05 | Migrated to the flat ADR repository | Repository migration under owner instruction of 2026-12-05 | [ADR-0006](0006-flat-adr-directory-governance.md); content normalized, historical status preserved |

The record remains Accepted. The migration did not reapprove it and did not
demote it. The outstanding approval-provenance gap requires a separate owner
confirmation or durable approval artifact; the migration itself is not evidence
of the original approval.

## 14. As-built reconstruction and outstanding decisions

This is not an as-built reconstruction; it records an owner-era architectural
direction from the pre-migration baseline, not behavior discovered from code.
Outstanding items:

- The original approval authority, reference and evidence are not preserved
  (exception LEGACY-APPROVAL-0007); resolution requires the owner.
- Merge/split reversal limits and tombstone policy remain open in validation V03.
- Adapter behavior for single-parent compatibility clients remains part of the
  open validation work.
- Acceptance A01–A11 and A47 have no recorded execution evidence in this record.
