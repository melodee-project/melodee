---
id: ADR-0023
title: "Dynamic playlist definition interchange and evaluated snapshots"
status: Accepted
record_kind: decision
scope: cross-component
components:
  - api
  - cli
categories:
  - playlists
  - interchange
  - import-export
  - contract
summary: "Defines versioned dynamic playlist definition and evaluated snapshot formats, server-owned preview/apply import and no raw SQL execution."
date_recorded: "2026-12-05"
date_proposed: "2026-12-05"
date_accepted: "2026-12-05"
date_rejected: null
date_superseded: null
decision_authority: "Project owner"
decision_reference: "Owner instruction in session on 2026-12-05: proceed to make the recommended changes on the ADRs needing approval and approve the ones recommended for approval."
status_authority: "Project owner"
status_reference: "Owner instruction in session on 2026-12-05: proceed to make the recommended changes on the ADRs needing approval and approve the ones recommended for approval."
supersedes: []
superseded_by: []
amends: []
amended_by: []
refines:
  - ADR-0011
  - ADR-0016
related_adrs:
  - ADR-0005
  - ADR-0011
  - ADR-0016
  - ADR-0020
  - ADR-0021
  - ADR-0022
legacy_ids:
  - "api/0017"
  - "design/adr/api/0017-dynamic-playlist-interchange.md"
qualification: "Accepted on 2026-12-05 under the owner instruction. Implementation, exact formats/operations, contract re-vendoring and tests remain separate and must still be completed; no uploaded SQL is authorized for execution and no production import or release is authorized."
---

# ADR 0023 — Dynamic playlist definition interchange and evaluated snapshots

## 1. Context and problem statement

Dedicated playlist import rejects all dynamic definitions. Dynamic export contains
a query and no evaluated entries, while the CLI snapshot alias calls that same
operation. The separate user-state importer supports dynamic MQL, but does not
directly accept the supplied C# files. Native and historical formats must not
silently discard ordering, enabled state or source identity.

The problem is that "export" currently conflates two different things: the
definition (a query and its policy) and the evaluated result (a concrete ordered
list of Tracks). A client that wants an evaluated snapshot gets a query, and a
client that wants to move a definition gets a query without visibility, active
state or policy. The supplied C# files are a third form that must be converted
explicitly rather than interpreted as native input.

## 2. Requirements and decision drivers

| Requirement or constraint | Source/reference | Impact on this decision |
|---|---|---|
| Dynamic definitions must be importable and exportable | Recorded context in this ADR | Adds a versioned `melodee-dynamic-playlist/1` format |
| Definition and evaluated snapshot exports must be distinct | Recorded context in this ADR; [ADR-0021](0021-bounded-dynamic-playlist-evaluations.md) | Adds separately named definition and snapshot operations |
| Existing exports must not break | Recorded decision in this ADR | `melodee-playlist/1` export and the default operation stay unchanged |
| Ordering, enabled state and source identity must not be lost | Recorded context in this ADR | Definition format carries visibility, active state and policy; snapshots carry ordered occurrences |
| Cross-instance import must not treat foreign UUIDs as local identity | Recorded decision in this ADR; [ADR-0011](0011-query-and-user-state.md) | Namespaced references and reconciliation; never match by title alone |
| Import must be reviewable before it changes state | Recorded decision in this ADR | Server-owned preview then explicit apply, with exact changes and warnings |
| Uploaded SQL must never be executed | Recorded decision in this ADR; [ADR-0019](0019-mql-engine-as-built.md) | A narrow conversion adapter recognizes only documented predicates |
| Native title and description must be preserved | Recorded decision in this ADR | No arbitrary prose rewriting |
| Contract changes must be additive and re-vendored together | Recorded decision in this ADR; [ADR-0016](0016-ecosystem-versioning.md) | v1 operations and optional DTO extensions; all consumers re-vendored |

## 3. Alternatives considered

| Alternative | Advantages | Disadvantages and risks | Disposition |
|---|---|---|---|
| Keep the single "dynamic export contains a query" behavior | No new formats | A snapshot alias returns a query, and definitions lose visibility, active state and policy | Rejected |
| Add evaluated entries to the definition format | One document for both purposes | Conflates definition with result; importing would imply stale evaluated membership | Rejected: definition and snapshot are separate formats |
| Execute supplied SQL directly as a conversion | Perfect legacy fidelity | Executes untrusted SQL and creates an injection and disclosure surface | Rejected explicitly |
| Match imported Tracks by title alone | No reconciliation needed | Wrong matches across editions and homonyms; violates the identity model | Rejected |
| Convert C# files through a narrow, documented adapter with preview errors | Safe conversion of the supported predicates | Unsupported clauses fail rather than being translated generally | Selected (accepted 2026-12-05) |
| Versioned definition and snapshot formats with server-owned preview/apply | Distinct artifacts, lossless ordering, reviewable import | Requires new operations, DTO extensions and consumer re-vendoring | Selected (accepted 2026-12-05) |

## 4. Decision

The accepted decision is:

1. Introduce `melodee-dynamic-playlist/1` as a versioned JSON definition format,
   containing source identity, title, description, visibility, active state,
   `mqlVersion`, `mqlQuery` and bounded `resultPolicy`. It contains no evaluated
   entries, owner credentials, grants, consent or destination authority. The
   importing route determines personal versus catalog scope.
2. Keep existing `melodee-playlist/1` exports and the existing default export
   operation unchanged. Add explicitly named definition export and
   evaluation-snapshot operations. Make CLI snapshot call the new snapshot
   operation; leave CLI export's existing default behavior compatible.
3. A snapshot is `melodee-playlist-snapshot/1` with `kind=static`, evaluation
   identity/time/mode, ordered occurrence IDs and namespaced canonical Track
   references with bounded descriptive evidence. Snapshot import creates a static
   playlist and never re-executes its source MQL. Reuse user-state reconciliation
   and unresolved-item persistence for cross-instance import; never match foreign
   UUIDs as local identity or resolve Tracks from a title alone.
4. Import is server-owned preview then explicit apply. Normalize one bounded
   document into a durable plan, validate MQL and policy, resolve source mappings,
   return exact changes/warnings, and require revision guards for replacement.
   Store normalized semantic metadata, not the raw uploaded file. Applying a plan
   is transactional and idempotent.
5. Scope source mappings by destination personal account or catalog, source
   namespace, instance and source playlist ID. The source UUID is provenance,
   never a new native UUID or an ownership grant. A retired source mapping is a
   tombstone; import cannot reactivate it.
6. Support create, replace and copy import modes. Replace is explicit,
   target-bound and revision-guarded. Copy creates a new identity without taking
   over a source mapping. Identical retries do not create duplicates.
7. Accept the supplied legacy SQL and draft `schemaVersion=2` files only through a
   narrow conversion adapter. Recognize the three documented favorite/rating
   predicates, the random order form and supported limit bounds. Never execute
   uploaded SQL or attempt a general SQL translator. Unsupported clauses or
   user-targeting scopes are actionable preview errors, not an empty query or
   silently widened visibility.
8. Preserve native title/description exactly. Translate obsolete vocabulary in the
   three supplied example fixtures and show that normalization in preview; do not
   rewrite arbitrary user prose. Never import rating-sharing consent or change
   source files on the NAS.
9. Use additive v1 operations and optional DTO extensions. Keep `mql/1` for the
   existing predicate grammar; the new Boolean field is discoverable through its
   registry. Re-vendor and regenerate all contract consumers together. Any
   discovered incompatible change needs a separate versioning decision, not a
   silent reinterpretation.

## 5. Rationale

Recorded rationale, from the context: dedicated playlist import rejects all
dynamic definitions; dynamic export contains a query and no evaluated entries
while the CLI snapshot alias calls that same operation; the separate user-state
importer supports dynamic MQL but does not directly accept the supplied C# files;
and native and historical formats must not silently discard ordering, enabled
state or source identity.

Inferred from the recorded decision text: separating the definition from the
snapshot is what lets each carry exactly what it needs — the definition carries
intent (query, visibility, active state, policy) and the snapshot carries an
observed result (order and references) with no re-execution. A preview/apply split
with a durable plan is what makes an import reviewable and repeatable, and a
narrow conversion adapter is the only way to accept legacy input without executing
it or inventing a general translator.

## 6. Binding architectural constraints and invariants

These constraints are binding for the accepted decision; implementation and qualification conditions remain mandatory.

| Constraint ID | Required or prohibited behavior | Verification reference |
|---|---|---|
| ADR-0023-C01 | `melodee-dynamic-playlist/1` MUST contain exactly the recorded definition fields and MUST NOT contain evaluated entries, credentials, grants, consent or destination authority. | V01 |
| ADR-0023-C02 | The importing route, not the document, MUST determine personal versus catalog scope. | V02 |
| ADR-0023-C03 | Existing `melodee-playlist/1` exports and the default export operation MUST remain unchanged; definition export and snapshot export MUST be separately named operations, and the CLI snapshot command MUST call the snapshot operation. | V03 |
| ADR-0023-C04 | A snapshot MUST be `melodee-playlist-snapshot/1` with `kind=static`, evaluation identity/time/mode, ordered occurrence IDs and namespaced canonical references with bounded evidence; import MUST create a static playlist and MUST NOT re-execute source MQL. | V04 |
| ADR-0023-C05 | Cross-instance import MUST reuse user-state reconciliation and unresolved-item persistence and MUST NOT match foreign UUIDs as local identity or resolve a Track from a title alone. | V04 |
| ADR-0023-C06 | Import MUST be server-owned preview followed by explicit apply, with a durable normalized plan, exact changes and warnings, and revision guards for replacement; the raw uploaded file MUST NOT be stored. | V05 |
| ADR-0023-C07 | Applying a plan MUST be transactional and idempotent; identical retries MUST NOT create duplicates. | V05 |
| ADR-0023-C08 | Source mappings MUST be scoped by destination account or catalog, source namespace, instance and source playlist ID; the source UUID MUST remain provenance and MUST NOT become a native UUID or ownership grant; a retired mapping MUST remain a tombstone. | V06 |
| ADR-0023-C09 | Create, replace and copy modes MUST behave as recorded; replace MUST be explicit, target-bound and revision-guarded, and copy MUST create a new identity without taking over a source mapping. | V06 |
| ADR-0023-C10 | Legacy SQL and draft `schemaVersion=2` files MUST be accepted only through the documented narrow adapter; uploaded SQL MUST NOT be executed and a general SQL translator MUST NOT be attempted. | V07 |
| ADR-0023-C11 | Unsupported clauses or user-targeting scopes MUST produce actionable preview errors and MUST NOT become an empty query or widened visibility. | V07 |
| ADR-0023-C12 | Native title and description MUST be preserved exactly; only the three supplied example fixtures may have obsolete vocabulary normalized, and the normalization MUST be shown in preview. | V08 |
| ADR-0023-C13 | Rating-sharing consent MUST NOT be imported and NAS source files MUST NOT be modified. | V09 |
| ADR-0023-C14 | Changes MUST use additive v1 operations and optional DTO extensions, keep `mql/1`, and re-vendor and regenerate all contract consumers together; an incompatible change requires a separate versioning decision. | V10 |

## 7. Consequences and trade-offs

### Positive consequences

- Definitions round-trip independently of current membership.
- Snapshots preserve evaluated order and can become static playlists on another
  installation.
- Importing does not require media access, credentials or an external provider.
- Preview/apply with exact warnings makes a legacy conversion reviewable instead
  of implicit.
- Existing exports and the default operation keep working, so current clients are
  not broken.

### Negative consequences and risks

- New formats, operations and DTO extensions mean coordinated API and CLI contract
  work and re-vendoring.
- Two similar-looking exports (definition and snapshot) must be explained to users
  or they will be confused again.
- Legacy conversion intentionally supports only documented predicates; other
  legacy definitions fail with a preview error and must be handled manually.
- Cross-instance import cannot guarantee Track matches; unresolved items remain
  visible, which is honest but incomplete.
- A snapshot is a point-in-time result and must not be mistaken for a live
  definition.

### Compatibility and product behavior

New shapes and rejection codes are fixed in the
[implementation plan](../prompts/DYNAMIC-PLAYLIST-IMPLEMENTATION.md), with A21 and
A77 acceptance coverage. Existing `melodee-playlist/1` exports and the CLI export
default stay compatible; the CLI snapshot command changes to call the new snapshot
operation. The definition format carries the lifecycle and policy accepted in
[ADR-0020](0020-dynamic-playlist-definitions-and-authority.md) and the community
field from [ADR-0022](0022-community-rating-membership.md), so importing a legacy
definition requires the acknowledgement that contributors are now opt-in.

## 8. Security, privacy and data integrity

Import is the main attack surface, and the record handles it explicitly: no
uploaded SQL is executed, no general SQL translator is attempted, and unsupported
clauses or user-targeting scopes are actionable errors rather than widened
visibility. Import is server-owned preview then apply, with a durable normalized
plan and revision guards, so a caller cannot silently overwrite a definition.
Documents carry no credentials, grants, consent or destination authority, and the
importing route decides scope, so a document cannot grant access or opt an account
in. Stored plans and snapshots hold normalized metadata, not the raw uploaded
file, and no binary payload is stored. Source mappings keep provenance separate
from identity, and a retired mapping is a tombstone that cannot be reactivated.
NAS source files are never modified.

## 9. Performance, memory and operational implications

The decision bounds documents rather than accepting arbitrary size: one bounded
document is normalized into a durable plan, and snapshots carry bounded descriptive
evidence. Preview and apply are separate, so an expensive or invalid document does
not commit partially. The stored plan is normalized semantic metadata, which keeps
storage proportional to definitions rather than to uploads. Cross-instance
reconciliation reuses the existing user-state path, so no new service is required.
No measurement is recorded; the implementation plan defines the performance and
scale checks.

## 10. Implementation, migration and recovery

The [implementation plan](../prompts/DYNAMIC-PLAYLIST-IMPLEMENTATION.md) fixes the
new shapes, operations, rejection codes and tests, with A21 and A77 acceptance
coverage. Implementation must provide both formats, the separately named
operations, the preview/apply flow with a durable plan, source mappings with
tombstones, create/replace/copy modes, the narrow legacy adapter, and coordinated
re-vendoring.

Migration of legacy definitions is preview-first: the adapter recognizes the three
documented predicates, the random order form and supported limit bounds, shows the
normalization, warns about opt-in contributors, and requires acknowledgement before
apply. Recovery: a failed apply rolls back transactionally; an identical retry is
idempotent; an unsupported document produces a preview error rather than a
partial import; a tombstoned source mapping cannot be reactivated. No production
import or release is authorized by this decision.

## 11. Verification and architectural fitness

| Verification ID | Constraint(s) | Test/check or review method | Expected result | Evidence/status |
|---|---|---|---|---|
| V01 | ADR-0023-C01 | Inspect a produced definition document | Exactly the recorded fields are present; no evaluated entries, credentials, grants, consent or destination authority | Planned; acceptance A21 |
| V02 | ADR-0023-C02 | Import the same document through a personal and a catalog route | Scope is determined by the route, not the document | Planned; acceptance A77 |
| V03 | ADR-0023-C03 | Export matrix across default, definition and snapshot operations, including CLI | Existing export and default behavior unchanged; definition and snapshot are distinct; CLI snapshot calls the snapshot operation | Planned; acceptance A21 |
| V04 | ADR-0023-C04, C05 | Snapshot round-trip to another installation, then import | Static playlist with preserved order; source MQL never re-executed; foreign UUIDs not matched as local identity | Planned; acceptance A21 |
| V05 | ADR-0023-C06, C07 | Preview without apply; apply twice; inspect stored data | No state change on preview; apply is transactional and idempotent; raw file is not stored | Planned; acceptance A21, A77 |
| V06 | ADR-0023-C08, C09 | Create, replace and copy imports with stale revisions and retired mappings | Modes behave as recorded; replace is revision-guarded; tombstones cannot be reactivated | Planned |
| V07 | ADR-0023-C10, C11 | Convert the three legacy examples and an unsupported SQL/user-targeting case | Supported predicates convert; unsupported clauses produce actionable preview errors, not empty or widened queries | Planned; acceptance A21 |
| V08 | ADR-0023-C12 | Compare imported title/description with the source; inspect example normalization | Prose is preserved exactly; only example fixtures show normalization, visible in preview | Planned |
| V09 | ADR-0023-C13 | Attempt to import rating-sharing consent; inspect NAS source files | Consent is never imported; source files are unchanged | Planned; acceptance A77 |
| V10 | ADR-0023-C14 | Contract diff and re-vendor check across API and CLI | Changes are additive v1; `mql/1` is kept; all consumers are re-vendored together | Planned; contract checks under ADR-0016 |

Acceptance criteria recorded for this decision are A21 and A77. No test has been
executed for this decision; all checks are Planned.

## 12. Related decisions and references

| Relationship | Reference | Explanation |
|---|---|---|
| Refines | [ADR-0011](0011-query-and-user-state.md) | Adds versioned definition and snapshot interchange to the portability model |
| Refines | [ADR-0016](0016-ecosystem-versioning.md) | Adds additive v1 operations and requires coordinated re-vendoring |
| Related | [ADR-0005](0005-dynamic-playlist-management.md) | Admin UI decision (still Proposed) that exposes import, definition download and snapshot download |
| Related | [ADR-0011](0011-query-and-user-state.md) | Portability and reconciliation rules reused for cross-instance import |
| Related | [ADR-0016](0016-ecosystem-versioning.md) | Contract versioning and consumer re-vendoring rules |
| Related | [ADR-0020](0020-dynamic-playlist-definitions-and-authority.md) | Lifecycle, visibility and result policy carried by the definition format |
| Related | [ADR-0021](0021-bounded-dynamic-playlist-evaluations.md) | Evaluation sessions that produce ordered snapshot occurrences |
| Related | [ADR-0022](0022-community-rating-membership.md) | Community field and consent that must not be imported |
| Requirement | [design/prompts/DYNAMIC-PLAYLIST-IMPLEMENTATION.md](../prompts/DYNAMIC-PLAYLIST-IMPLEMENTATION.md) | Shapes, rejection codes, conversion rules and tests |
| Evidence | [api/design/ACCEPTANCE.md](../../api/design/ACCEPTANCE.md) | Acceptance scenarios A21 and A77 |
| Evidence | [migration-metadata.json](../evidence/adr-migration/migration-metadata.json) | Authoritative migration mapping and legacy exception record |

## 13. Decision authority and lifecycle history

| Date | Event | Authority | Reference / explanation |
|---|---|---|---|
| 2026-12-05 | Proposed | Repository authoring in response to the owner's request for a complete phased implementation plan | Owner acceptance was outstanding at proposal time; the record authorized no runtime behavior at that point |
| 2026-12-05 | Migrated to the flat ADR repository | Repository migration under owner instruction of 2026-12-05 | [ADR-0006](0006-flat-adr-directory-governance.md); content normalized, Proposed status preserved |
| 2026-12-05 | Accepted | Project owner | Owner instruction in session on 2026-12-05; decision substance reviewed and approved |

The decision was accepted on 2026-12-05. It authorizes the versioned interchange and snapshot model; exact shapes, operations, contract changes and tests remain separate work.

## 14. As-built reconstruction and outstanding decisions

This is an accepted decision record, not an as-built reconstruction. It depends on
the accepted [ADR-0020](0020-dynamic-playlist-definitions-and-authority.md),
[ADR-0021](0021-bounded-dynamic-playlist-evaluations.md) and
[ADR-0022](0022-community-rating-membership.md).

Outstanding items:

- Exact shapes, rejection codes, conversion rules and tests remain in the
  implementation plan rather than in this record.
- Cross-instance reconciliation can leave unresolved items; that outcome is
  visible rather than silently resolved.
- Any incompatible contract change discovered during implementation requires a
  separate versioning decision under [ADR-0016](0016-ecosystem-versioning.md).
- No production import, release or migration of the owner's library is authorized,
  and NAS source files must not be modified.
