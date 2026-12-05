---
id: ADR-0011
title: "MQL and portable canonical user state"
status: Accepted
record_kind: decision
scope: platform
components:
  - api
  - admin-ui
  - cli
categories:
  - query
  - playlists
  - portability
  - user-state
summary: "MQL as the typed bounded basis of dynamic playlists, with permanent import/export of playlists and canonical listener state."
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
  - ADR-0014
refines: []
related_adrs:
  - ADR-0014
  - ADR-0019
  - ADR-0020
  - ADR-0021
  - ADR-0022
  - ADR-0023
legacy_ids:
  - "api/0005"
  - "design/adr/api/0005-query-and-user-state.md"
qualification: "Legacy record migrated into the flat ADR repository on 2026-12-05. Original approval authority and reference were not preserved; tracked as exception LEGACY-APPROVAL-0011. The 0.2.0 amendment by ADR-0014 is recorded reciprocally."
---

# ADR 0011 — MQL and portable canonical user state

## 1. Context and problem statement

Listeners expect favorites to follow a Track across Releases. Concert playlists
require precise order, multiple Artists and intentional repetitions. The
historical source has already been exported, while its examples do not prescribe
the new schema. Genres mainly serve simple exclusions such as avoiding Christmas
content in automatic playback.

The problem is twofold. Query: a dynamic playlist needs a definition that is
validated, bounded and server-evaluated, not arbitrary SQL and not a stored
membership list that silently becomes the definition. Portability: listener state
and playlists already exist in a historical export and must move without losing
intentional repetitions, merging unlike state or double-counting history. Genres
matter less as a taxonomy than as a small, fixed set of exclusion categories for
automatic playback.

This record is the baseline 0.1.0 direction (decision register D21–D24) dated
2026-11-28, extended by a 0.2.0 amendment. It is a legacy record migrated to the
flat ADR repository; its original approval authority was not preserved.

## 2. Requirements and decision drivers

| Requirement or constraint | Source/reference | Impact on this decision |
|---|---|---|
| Favorites must follow a Track across Releases | Recorded context in this ADR; [ADR-0007](0007-canonical-catalog.md) | State and statistics use canonical identities |
| Concert playlists need precise order, multiple Artists and intentional repetitions | Recorded context in this ADR | Static playlist entries keep their own occurrence identity |
| The historical source has already been exported; its examples do not prescribe the new schema | Recorded context in this ADR | Import/export is designed from the data, with previews, conflict policy and pending resolution |
| Dynamic playlists require a server-validated definition | Recorded decision in this ADR; [ADR-0019](0019-mql-engine-as-built.md) | MQL is a typed, bounded server capability and the basis of every dynamic playlist |
| Private query fields belong to the requesting user | Recorded decision in this ADR | Evaluation uses the requester's state, never another account's |
| Genres mainly serve simple exclusions such as avoiding Christmas content | Recorded context and decision in this ADR | A fixed genre registry with an explicit Christmas category and per-user exclusions |
| Charts, native scrobbling and public sharing remain product scope | Recorded decision in this ADR | The decision does not narrow the production feature set |
| Listening and statistical facts must be captured at the source | [ADR-0014](0014-reporting-by-design.md) | 0.2.0 amendment: reporting governs capture, coverage and privacy |

## 3. Alternatives considered

The original record states the decision and consequences directly; it does not
tabulate options. The alternatives below are the ones its recorded context and
decision text exclude, with dispositions attributed to the recorded decision.

| Alternative | Advantages | Disadvantages and risks | Disposition |
|---|---|---|---|
| Store an evaluated membership list as the dynamic playlist definition | Fast reads; simple model | Membership freezes and silently becomes the definition; catalog changes never reach it | Rejected: dynamic membership remains server-validated MQL |
| Accept arbitrary SQL as the query language | Maximum expressiveness | Unbounded cost, injection surface and no typed field model | Rejected: MQL is typed, bounded and read-only over canonical state |
| Evaluate private fields from the definition creator's state | Answers the "public query" case literally | Exposes another listener's private state; breaks the privacy boundary | Rejected: private fields are evaluated for the requesting user |
| Deduplicate imported playlists by Track identity | Smaller imported state | Collapses intentional repetitions; a concert playlist loses its order and repeats | Rejected: static entries preserve occurrence identity |
| Typed, bounded MQL plus permanent namespaced import/export with preview and conflict policy | Validated definitions and faithful portability | Requires reconciliation of legacy cumulative counts and cross-instance identities | Selected |

## 4. Decision

The recorded decision is:

1. Make MQL a typed, bounded server capability and the basis of every Dynamic
   Playlist.
2. Static playlist entries preserve their own occurrence identity.
3. Provide permanent API/CLI import and export for playlists and listener state,
   with namespaced mappings, previews, conflict policy, repeatability and pending
   resolution.
4. Evaluate private query fields for the requesting user.
5. Use canonical identities for state and statistics.
6. Keep a fixed genre registry with an explicit Christmas category and per-user
   automatic-playback exclusions.
7. Retain charts, native scrobbling and public sharing in production scope.

The 0.2.0 amendment by [ADR-0014](0014-reporting-by-design.md) governs canonical
listening and statistical data capture and report coverage and privacy. It does
not change the query language or the portability contract.

Explicitly out of scope: import of account privileges and credentials. These are
outside ordinary listener-state import and must not be transferred by a playlist
or state document.

## 5. Rationale

Recorded rationale, taken from the context: favorites must follow a Track across
Releases, concert playlists require precise order, multiple Artists and
intentional repetitions, and the historical source has already been exported
while its examples do not prescribe the new schema. Genres mainly serve simple
exclusions such as avoiding Christmas content in automatic playback.

Inferred from the recorded decision text: a typed, bounded language gives the
server a validated definition it can evaluate safely and cheaply, while static
entries keep their own occurrence identity so intentional repetitions survive. A
permanent, namespaced import/export path with previews and conflict policy is the
only way to move already-exported state without guessing at schema assumptions
the examples do not establish. Evaluating private fields for the requesting user
keeps public query definitions from exposing personal state.

## 6. Binding architectural constraints and invariants

| Constraint ID | Required or prohibited behavior | Verification reference |
|---|---|---|
| ADR-0011-C01 | Every Dynamic Playlist MUST be defined by typed, bounded, server-validated MQL; a stored membership list MUST NOT become the definition. | V01 |
| ADR-0011-C02 | Static playlist entries MUST preserve their own occurrence identity, including intentional repetitions and order. | V02 |
| ADR-0011-C03 | Permanent API and CLI import/export MUST exist for playlists and listener state, using namespaced mappings, previews, conflict policy, repeatability and pending resolution. | V03 |
| ADR-0011-C04 | Private query fields MUST be evaluated for the requesting user; a public query definition MUST NOT expose another account's personal state. | V04 |
| ADR-0011-C05 | Listener state and statistics MUST reference canonical identities, never source occurrences. | V04 |
| ADR-0011-C06 | The genre registry MUST be fixed and MUST include an explicit Christmas category usable for per-user automatic-playback exclusions. | V05 |
| ADR-0011-C07 | Charts, native scrobbling and public sharing MUST remain in production scope; the decision MUST NOT be used to defer them. | V06 |
| ADR-0011-C08 | Import MUST NOT collapse intentional playlist repetitions, resurrect a newer unlike, or double-count history. | V07 |
| ADR-0011-C09 | Imported account privileges and credentials MUST remain outside ordinary listener-state import. | V08 |
| ADR-0011-C10 | Listening and statistical facts MUST follow [ADR-0014](0014-reporting-by-design.md) for capture, coverage and privacy. | V09 |

## 7. Consequences and trade-offs

### Positive consequences

- Dynamic playlists are validated definitions evaluated against current catalog
  state rather than frozen membership lists.
- Intentional repetitions, ordering and multiple Artists survive import and
  export.
- One canonical state model serves favorites, ratings, history, playlists and
  charts across installations.
- A small fixed genre registry gives automatic playback a predictable exclusion
  mechanism without a general taxonomy project.
- Portability is a permanent capability rather than a one-time migration script.

### Negative consequences and risks

- Public query definitions do not imply public personal state; callers must not
  interpret a shared definition as shared results.
- Legacy cumulative counts and detailed events require overlap reconciliation
  before they can be trusted.
- Cross-instance IDs need evidence mappings; naive UUID matching is unsafe.
- A merge must not collapse intentional repetitions, resurrect a newer unlike or
  double-count history, which makes reconciliation policy load-bearing.
- The fixed genre registry constrains expressive genre queries in exchange for
  predictable exclusions.

### Compatibility and product behavior

The decision changes how playlists are defined (MQL rather than stored
membership) and adds permanent import/export surface. Existing listeners keep
charts, native scrobbling and public sharing, so no product capability is
removed. Import preserves account boundaries: privileges and credentials are not
transferred. Later proposals extend the model without replacing it:
[ADR-0020](0020-dynamic-playlist-definitions-and-authority.md) adds lifecycle and
management scope, [ADR-0021](0021-bounded-dynamic-playlist-evaluations.md) adds
bounded evaluation sessions, [ADR-0022](0022-community-rating-membership.md) adds
consent-based community membership and
[ADR-0023](0023-dynamic-playlist-interchange.md) adds definition interchange.
They are Proposed and do not alter this Accepted decision until accepted.

## 8. Security, privacy and data integrity

The privacy boundary is explicit: private query fields are evaluated for the
requesting user, and a public definition never carries another account's state.
The language is read-only over canonical state and is not arbitrary aggregation
SQL, which keeps evaluation bounded and prevents a query from becoming a data
exfiltration tool. Import integrity depends on occurrence-preserving merge rules:
intentional repetitions survive, a newer unlike is not resurrected and history is
not double-counted. Credentials and privileges are excluded from listener-state
import, so a portability document cannot escalate access. Statistics and
listening facts follow [ADR-0014](0014-reporting-by-design.md) for privacy and
coverage. Evaluation mechanics and account injection are recorded as built in
[ADR-0019](0019-mql-engine-as-built.md).

## 9. Performance, memory and operational implications

No benchmark is recorded in the original record. The decision has architectural
performance consequences: bounded MQL keeps per-request parse and evaluation cost
predictable, and dynamic evaluation happens at read time rather than against a
stored snapshot. Legacy reconciliation is a bounded offline exercise, not a
runtime cost. The as-built MQL engine pins the concrete bounds, cursor contract
and pagination behavior in [ADR-0019](0019-mql-engine-as-built.md); that record is
Proposed and records observed limits rather than owner-set targets. Validation
items V08–V09 and V14–V15 track query, portability and scale evidence and are open
in the register; no measured result is claimed here.

## 10. Implementation, migration and recovery

Detailed contracts are
[api/design/architecture/02-query-and-playlists.md](../../api/design/architecture/02-query-and-playlists.md),
[api/design/architecture/07-api-and-clients.md](../../api/design/architecture/07-api-and-clients.md)
and
[api/design/architecture/08-migration.md](../../api/design/architecture/08-migration.md).
Implementation must provide MQL validation and evaluation, occurrence-preserving
static playlists, the permanent import/export path with previews and conflict
policy, requester-scoped private fields, the fixed genre registry and the
retained charts, scrobbling and sharing capability.

Migration must reconcile the already-exported historical source: cumulative
counts and detailed events overlap, cross-instance identifiers need evidence
mappings, and imported documents must not carry credentials or privileges.
Recovery is the pending-resolution path: unresolved items stay visible rather
than being silently dropped or guessed. This record was migrated on 2026-12-05
with its substance unchanged; recovery of the pre-migration document is a Git
operation on the migration commit.

## 11. Verification and architectural fitness

| Verification ID | Constraint(s) | Test/check or review method | Expected result | Evidence/status |
|---|---|---|---|---|
| V01 | ADR-0011-C01 | Create a dynamic playlist, change catalog state, then re-read the playlist | Definition is re-evaluated; no frozen membership list acts as the definition | Planned; acceptance A13–A15 and validation V08 |
| V02 | ADR-0011-C02 | Concert-playlist fixture with repeated Tracks and explicit order | Every occurrence and the order survive round-trip and merge | Planned; acceptance A14, A21 |
| V03 | ADR-0011-C03 | Export then import playlists and listener state through API and CLI, including conflict and repeat runs | Repeatable import with previews, namespaced mappings and pending resolution | Planned; validation V14–V15 |
| V04 | ADR-0011-C04, C05 | Two accounts; share a public definition and evaluate it as each | Each result uses the requester's state; state references canonical identities | Planned; acceptance A17, A47 |
| V05 | ADR-0011-C06 | Automatic-playback exclusion with the Christmas category | Christmas content is excluded per user without a general taxonomy | Planned; acceptance A20 |
| V06 | ADR-0011-C07 | Feature-scope review against charts, native scrobbling and public sharing | All three remain present in production scope | Review; planned |
| V07 | ADR-0011-C08 | Merge newer unlike, repeated entries and overlapping legacy history | Repetitions survive; newer unlike wins; history is not double-counted | Planned; validation V14 and acceptance A22 |
| V08 | ADR-0011-C09 | Import a document containing credential or privilege-like fields | Those fields are rejected or ignored; no access is transferred | Planned; validation V18 |
| V09 | ADR-0011-C10 | Reporting capture and coverage checks per ADR-0014 | Listening facts follow the reporting record's capture and privacy rules | Planned; see [ADR-0014](0014-reporting-by-design.md) |

The original record cites validation V08–V09, V14–V15 and V18 and acceptance
A13–A23, A47–A49. Those items are open or partial in the migrated register; no
check is reported as passed here.

## 12. Related decisions and references

| Relationship | Reference | Explanation |
|---|---|---|
| Amended by | [ADR-0014](0014-reporting-by-design.md) | 0.2.0 amendment: canonical listening/statistical data capture and report coverage and privacy |
| Related | [ADR-0014](0014-reporting-by-design.md) | Statistics consume the canonical state defined here |
| Related | [ADR-0019](0019-mql-engine-as-built.md) | As-built reconstruction of the MQL grammar, bounds, registry and cursor contract |
| Related | [ADR-0020](0020-dynamic-playlist-definitions-and-authority.md) | Proposed lifecycle, result policy and management authority for these definitions |
| Related | [ADR-0021](0021-bounded-dynamic-playlist-evaluations.md) | Proposed bounded evaluation sessions for definitions with a result policy |
| Related | [ADR-0022](0022-community-rating-membership.md) | Proposed consent-based community rating field in MQL |
| Related | [ADR-0023](0023-dynamic-playlist-interchange.md) | Proposed definition interchange and evaluated snapshot formats |
| Related | [ADR-0007](0007-canonical-catalog.md) | Canonical identities that state and statistics reference |
| Requirement | [api/design/architecture/02-query-and-playlists.md](../../api/design/architecture/02-query-and-playlists.md) | Query and playlist contract |
| Requirement | [api/design/architecture/07-api-and-clients.md](../../api/design/architecture/07-api-and-clients.md) | API and client integration contract |
| Requirement | [api/design/architecture/08-migration.md](../../api/design/architecture/08-migration.md) | Migration contract for the historical export |
| Evidence | [api/design/VALIDATION.md](../../api/design/VALIDATION.md) | Validation items V08–V09, V14–V15 and V18 cited by the original record |
| Evidence | [api/design/ACCEPTANCE.md](../../api/design/ACCEPTANCE.md) | Acceptance scenarios A13–A23, A47–A49 cited by the original record |
| Evidence | [migration-metadata.json](../evidence/adr-migration/migration-metadata.json) | Authoritative migration mapping and legacy exception record |

## 13. Decision authority and lifecycle history

| Date | Event | Authority | Reference / explanation |
|---|---|---|---|
| Not recorded | Proposed | Not recorded | Baseline 0.1.0 direction, decision register D21–D24 |
| 2026-11-28 | Accepted | Not preserved | The pre-migration index reported this date; the original approving authority and reference were not preserved and are tracked as exception LEGACY-APPROVAL-0011 |
| 2026-11-29 | Amended by ADR-0014 (0.2.0) | Not preserved | Reporting capture, coverage and privacy apply to listening and statistical facts |
| 2026-12-05 | Migrated to the flat ADR repository | Repository migration under owner instruction of 2026-12-05 | [ADR-0006](0006-flat-adr-directory-governance.md); content normalized, historical status preserved |

The record remains Accepted. The migration did not reapprove it and did not
demote it. The missing original approval provenance requires a separate owner
confirmation or durable approval artifact.

## 14. As-built reconstruction and outstanding decisions

This is not an as-built reconstruction; it records the accepted direction. The
implemented MQL engine is reconstructed separately in
[ADR-0019](0019-mql-engine-as-built.md), which is Proposed and awaits owner
confirmation. Outstanding items:

- Original approval authority and reference are not preserved (exception
  LEGACY-APPROVAL-0011).
- Legacy cumulative-count and detailed-event overlap reconciliation is required
  but not resolved here.
- Cross-instance identifier evidence mappings remain open.
- The four dynamic-playlist proposals
  ([ADR-0020](0020-dynamic-playlist-definitions-and-authority.md),
  [ADR-0021](0021-bounded-dynamic-playlist-evaluations.md),
  [ADR-0022](0022-community-rating-membership.md) and
  [ADR-0023](0023-dynamic-playlist-interchange.md)) are Proposed and do not
  change this record until accepted.
- Validation V08–V09, V14–V15 and V18 and acceptance A13–A23, A47–A49 have no
  recorded execution evidence here.
