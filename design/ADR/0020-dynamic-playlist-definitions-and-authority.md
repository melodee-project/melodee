---
id: ADR-0020
title: "Dynamic playlist definitions, lifecycle and management authority"
status: Accepted
record_kind: decision
scope: component
components:
  - api
categories:
  - playlists
  - authorization
  - lifecycle
summary: "Defines immutable personal or catalog management scope, active state, bounded result policy, revision guards and audit rules for dynamic playlists."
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
  - ADR-0015
related_adrs:
  - ADR-0005
  - ADR-0011
  - ADR-0015
  - ADR-0021
  - ADR-0023
legacy_ids:
  - "api/0014"
  - "design/adr/api/0014-dynamic-playlist-definitions-and-authority.md"
qualification: "Accepted on 2026-12-05 under the owner instruction. Implementation, contract publication, migration and tests remain separate and must still be completed; no production import, release or migration of the owner's library is authorized."
---

# ADR 0020 — Dynamic playlist definitions, lifecycle and management authority

## 1. Context and problem statement

The current backend saves validated MQL, but cannot save a result policy or an
inactive state. Mutations are owner-only. A catalog administrator therefore has no
explicit authority to maintain an installation-wide template created by another
administrator. Granting administrators access to every private personal playlist
would exceed that need. The owner has requested a complete phased implementation
plan including Admin UI management and C# example conversion.

This is an accepted decision, not a reconstruction or acceptance of previous behavior.
The
[implementation plan](../prompts/DYNAMIC-PLAYLIST-IMPLEMENTATION.md)
defines exact requests, defaults, tests and compatibility behavior.

The gap is authority and lifecycle, not query language. MQL already defines
membership ([ADR-0011](0011-query-and-user-state.md)), and the
[ADR-0019](0019-mql-engine-as-built.md) reconstruction records how the engine
evaluates it. What does not exist is a recorded rule for who may maintain a
catalog-wide definition, how a definition is deactivated without losing its
history, and how an order and size limit are expressed without turning MQL into a
SQL dialect.

## 2. Requirements and decision drivers

| Requirement or constraint | Source/reference | Impact on this decision |
|---|---|---|
| Catalog templates must be maintainable by administrators | Recorded context in this ADR | Adds immutable `managementScope` with catalog management endpoints |
| Administrators must not gain access to private personal playlists | Recorded context and decision in this ADR | Personal scope retains owner-only mutation |
| Existing playlists must keep working | Recorded decision and consequences in this ADR | Existing rows default to personal scope and keep current behavior |
| A definition needs an inactive state distinct from deletion | Recorded context in this ADR | Adds `isActive` with explicit set-active operations |
| A definition needs an order and size limit | Recorded decision in this ADR | Adds `resultPolicy`; MQL remains a predicate language |
| Definitions without a result policy must keep legacy evaluation | Recorded decision in this ADR; [ADR-0019](0019-mql-engine-as-built.md) | Persisted policy stays null and legacy detail evaluation retains title-ordered keyset behavior |
| Edits must not overwrite a concurrent change | Recorded decision in this ADR | Revision guards on edits, activation and retirement |
| No new administrative capability or automation scope | Recorded decision in this ADR | Uses existing catalog and listener scopes |
| Catalog changes must be auditable without leaking content | Recorded decision in this ADR | Audit records actor, target, revision and changed-field names |
| Complete phased delivery, including Admin UI and C# example conversion | Owner request recorded in this ADR; [ADR-0005](0005-dynamic-playlist-management.md) | The plan phases and the UI record carry the implementation scope |

## 3. Alternatives considered

| Alternative | Advantages | Disadvantages and risks | Disposition |
|---|---|---|---|
| Grant administrators access to every private personal playlist | Simple single authority model | Exceeds the stated need and exposes private listener state | Rejected |
| Keep owner-only mutation for all definitions | No authority model to design | No explicit authority to maintain an installation-wide template created by another administrator | Rejected as the status quo gap |
| Add SQL ordering and limit clauses to the MQL grammar | One language for definition and presentation | Turns a bounded predicate language into a SQL dialect and widens the injection surface | Rejected: `resultPolicy` carries order and `maxTracks` |
| Use toggle semantics for activation | One operation, fewer endpoints | Ambiguous under concurrent edits and retries; cannot express intent explicitly | Rejected: explicit set-active operations with revision guards |
| Allow `managementScope` to be edited on an existing definition | Avoids copy workflows | Changes authority semantics under existing identity and history | Rejected: copy into a different scope creates a new identity |
| Immutable personal-or-catalog scope with `isActive`, bounded `resultPolicy`, revision guards and audit | Explicit authority, reversible lifecycle, bounded results, existing scopes | Requires API and client contract work | Selected (accepted 2026-12-05) |

## 4. Decision

The accepted decision is:

1. Keep static, concert and dynamic playlists in the existing playlist model.
   Dynamic membership remains server-validated MQL; a stored membership list
   never becomes the definition.
2. Add immutable `managementScope`: personal or catalog. Existing rows are
   personal. Personal playlists retain owner-only mutation. Catalog templates are
   maintained through administrative endpoints by an effective `admin_catalog`
   capability; native owner routes cannot mutate catalog scope. The original
   `account_id` remains creation attribution, not exclusive catalog editing
   authority. No administrator gains access to another account's private personal
   playlist.
3. Add `isActive`, default true. Inactivation preserves identity, definition,
   artwork and revision history; deletion uses existing retirement semantics.
   Retired definitions cannot be reactivated. Ordinary listeners cannot discover
   inactive definitions. Owners and authorized catalog managers can inspect
   inactive metadata, but cannot start saved evaluations until active. Unsaved
   management previews are allowed and explicitly labeled.
4. Add `resultPolicy` with order and `maxTracks`. Orders are `title_asc`,
   `title_desc`, `random`, `play_count_desc`, `last_played_desc` and `rating_desc`.
   `maxTracks` is an integer from 1 through 1,000. New Admin UI definitions
   explicitly use `random` and 100; default to private and inactive until the user
   chooses activation. MQL text remains a predicate language: SQL ordering and
   limit clauses are not added to its grammar.
5. Preserve existing `/api/v1` behavior for definitions without `resultPolicy`.
   Their persisted policy is null and legacy detail evaluation retains its
   title-ordered keyset behavior. New evaluation-session operations require an
   explicit bounded policy; an old definition must be upgraded by an explicit
   revisioned save before using those operations. Do not silently truncate or
   randomize legacy definitions.
6. Public means visible to authenticated accounts; it does not create an anonymous
   share. Private catalog templates are visible only to effective catalog
   administrators. Personal public queries always use the requesting listener's
   private state, never their creator's state.
7. Require revision guards on edits, activation and retirement. Use explicit
   set-active operations, never toggle semantics. Scope cannot be edited; copying
   into a different scope creates a new identity.
8. Catalog management requires `catalog.admin.read`/`write` automation scopes and
   live `admin_catalog` authority. Personal operations use `listener.read`/`write`.
   Interactive browser writes retain the current cookie, origin and CSRF contract.
   No new administrative capability or automation scope is needed.
9. Record successful catalog mutations in the existing operations audit mechanism
   using actor, target, revision and changed-field names. Do not log raw MQL,
   imported documents, ratings or result Track IDs.

## 5. Rationale

Recorded rationale, from the context: the backend can save validated MQL but not a
result policy or an inactive state, mutations are owner-only, and a catalog
administrator has no explicit authority to maintain an installation-wide template
created by another administrator, while granting administrators access to every
private personal playlist would exceed the need.

Inferred from the recorded decision text: an immutable scope makes authority
explicit without transferring ownership of private state; adding `isActive`
separately from deletion preserves identity and history; a bounded `resultPolicy`
provides ordering and size limits without widening MQL; revision guards and
explicit set-active operations make concurrent administration safe; and auditing
field names rather than content records accountability without turning the audit
log into a copy of private query text.

## 6. Binding architectural constraints and invariants

These constraints are binding for the accepted decision; implementation and qualification conditions remain mandatory.

| Constraint ID | Required or prohibited behavior | Verification reference |
|---|---|---|
| ADR-0020-C01 | Dynamic membership MUST remain server-validated MQL; a stored membership list MUST NOT become the definition. | V01 |
| ADR-0020-C02 | `managementScope` MUST be immutable and either personal or catalog; an existing definition MUST NOT change scope, and copying into another scope MUST create a new identity. | V02 |
| ADR-0020-C03 | Personal playlists MUST retain owner-only mutation; no administrator may read or mutate another account's private personal playlist. | V03 |
| ADR-0020-C04 | Catalog templates MUST be maintained only through administrative endpoints under effective `admin_catalog` authority; native owner routes MUST NOT mutate catalog scope. | V03 |
| ADR-0020-C05 | `isActive` MUST default to true; inactivation MUST preserve identity, definition, artwork and revision history, and a retired definition MUST NOT be reactivated. | V04 |
| ADR-0020-C06 | Ordinary listeners MUST NOT discover inactive definitions; owners and authorized catalog managers may inspect inactive metadata but MUST NOT start saved evaluations until the definition is active. | V04 |
| ADR-0020-C07 | `resultPolicy` MUST accept only the six recorded orders and `maxTracks` 1–1,000; SQL ordering and limit clauses MUST NOT be added to MQL. | V05 |
| ADR-0020-C08 | Definitions without `resultPolicy` MUST retain null policy and legacy title-ordered keyset behavior; new evaluation-session operations MUST require an explicit bounded policy. | V06 |
| ADR-0020-C09 | Edit, activation and retirement MUST require revision guards and explicit set-active operations; toggle semantics MUST NOT be used. | V07 |
| ADR-0020-C10 | Catalog mutation authority MUST require `catalog.admin.read`/`write` automation scopes and live `admin_catalog` authority; personal operations MUST use `listener.read`/`write`; no new capability or scope may be introduced. | V08 |
| ADR-0020-C11 | Successful catalog mutations MUST be audited with actor, target, revision and changed-field names, and the audit MUST NOT contain raw MQL, imported documents, ratings or result Track IDs. | V09 |
| ADR-0020-C12 | Public visibility MUST mean authenticated visibility only; personal public queries MUST evaluate the requesting listener's state, never the creator's state. | V03 |

## 7. Consequences and trade-offs

### Positive consequences

- Installation-wide templates gain an explicit management boundary without
  exposing private personal playlists.
- Inactivation preserves identity, definition, artwork and history, so a template
  can be retired without destroying evidence.
- `resultPolicy` gives clients deterministic ordering and bounded result size
  without turning MQL into SQL.
- Revision guards and explicit set-active operations make concurrent
  administration predictable.
- The audit record captures accountability without copying private content.

### Negative consequences and risks

- The accepted decision requires API and client contract work, including Admin UI
  management.
- Existing definitions keep null policy until explicitly upgraded by a revisioned
  save, so two evaluation paths coexist during the transition.
- A catalog template's original creator is no longer its exclusive editor, which
  is an intentional authority change that must be explained to administrators.
- Retired definitions cannot be reactivated, so retirement is a serious action.
- New Admin UI definitions default to private and inactive, which may surprise
  users who expect a saved definition to be immediately shareable.

### Compatibility and product behavior

The schema change is additive. Existing private playlists stay private, existing
clients keep their behavior, and installation templates have an explicit
management boundary. The UI can offer create, edit, duplicate, activate,
deactivate and delete without impersonation or direct database access.

The accepted decision requires API and client contract work. It does not authorize a
release, production import, migration of the owner's library, or acceptance of
this ADR. Acceptance criteria include A15–A17, A21 and A77.

## 8. Security, privacy and data integrity

The authority model is the security core: personal scope stays owner-only and no
administrator gains access to another account's private personal playlist; catalog
scope requires effective `admin_catalog` authority plus the existing automation
scopes; interactive browser writes retain the cookie, origin and CSRF contract
from [ADR-0015](0015-browser-session-boundary.md). Personal public queries evaluate
the requesting listener's state, so publishing a definition cannot leak the
creator's listening data. The audit rule deliberately records actor, target,
revision and changed-field names while excluding raw MQL, imported documents,
ratings and result Track IDs, which keeps the audit log from becoming a privacy
liability. Revision guards prevent a stale write from silently overwriting another
administrator's change.

## 9. Performance, memory and operational implications

The accepted decision adds a small amount of definition metadata (`managementScope`,
`isActive`, `resultPolicy`) and revision checks, so its storage cost is additive.
Ordering and size limits are expressed in the policy, which keeps evaluation
bounds explicit instead of implicit. Evaluation session limits and time budgets
are defined separately in [ADR-0021](0021-bounded-dynamic-playlist-evaluations.md).
The audit record is bounded to metadata fields. No new runtime service or database
is introduced, and no performance measurement is claimed; the implementation plan
is the place where performance budgets and tests are specified.

## 10. Implementation, migration and recovery

The
[implementation plan](../prompts/DYNAMIC-PLAYLIST-IMPLEMENTATION.md)
defines exact requests, defaults, tests and compatibility behavior. The schema
change is additive: existing rows become `managementScope: personal`,
`isActive: true` and a null `resultPolicy`, preserving their current behavior.
Legacy definitions keep the title-ordered keyset evaluation path of
[ADR-0019](0019-mql-engine-as-built.md) until an explicit revisioned save upgrades
them.

Recovery uses the existing retirement semantics: inactivation preserves the
definition and its revision history, and retirement is not reversible by
reactivation. If acceptance is declined or deferred, no implementation may begin;
the current owner-only behavior remains authoritative.

## 11. Verification and architectural fitness

| Verification ID | Constraint(s) | Test/check or review method | Expected result | Evidence/status |
|---|---|---|---|---|
| V01 | ADR-0020-C01 | Create and edit a dynamic definition; inspect persisted definition | MQL is the definition; no membership list is treated as one | Planned; acceptance A15–A17 |
| V02 | ADR-0020-C02 | Attempt to edit scope; copy a definition into the other scope | Scope edit is rejected; copy produces a new identity | Planned |
| V03 | ADR-0020-C03, C04, C12 | Personal-to-personal, catalog-to-catalog and cross-scope authorization tests; two-account public query | Private playlists stay owner-only; catalog authority is required; public queries use requester state | Planned; acceptance A17, A21 |
| V04 | ADR-0020-C05, C06 | Deactivate, retire and inspect; attempt reactivation and evaluation as a listener | Definition and history preserved; reactivation rejected; listeners cannot discover inactive definitions; evaluation refused until active | Planned; acceptance A16 |
| V05 | ADR-0020-C07 | Policy validation matrix across all orders and the 1–1,000 bounds | Only recorded orders and bounds are accepted; MQL grammar unchanged | Planned; acceptance A21 |
| V06 | ADR-0020-C08 | Legacy definition with null policy through detail evaluation and a new session operation | Legacy behavior preserved; the new operation requires an explicit policy | Planned |
| V07 | ADR-0020-C09 | Concurrent edits with stale revision; activation via set-active | Stale writes are rejected; no toggle semantics exist | Planned |
| V08 | ADR-0020-C10 | Scope and capability matrix, including browser CSRF and origin checks | Only the recorded scopes and authority grant access; no new scope is needed | Planned; acceptance A77 |
| V09 | ADR-0020-C11 | Audit inspection after catalog mutations | Actor, target, revision and changed fields present; no raw MQL, documents, ratings or Track IDs | Planned; acceptance A77 |

Acceptance criteria recorded for this decision are A15–A17, A21 and A77. No test
has been executed for this decision; all checks are Planned.

## 12. Related decisions and references

| Relationship | Reference | Explanation |
|---|---|---|
| Refines | [ADR-0011](0011-query-and-user-state.md) | Adds lifecycle, result policy and management authority to dynamic definitions |
| Refines | [ADR-0015](0015-browser-session-boundary.md) | Browser writes keep the cookie, origin and CSRF contract |
| Related | [ADR-0005](0005-dynamic-playlist-management.md) | Admin UI management decision (still Proposed) that consumes these definition operations |
| Related | [ADR-0011](0011-query-and-user-state.md) | MQL and portable listener state that this decision extends |
| Related | [ADR-0015](0015-browser-session-boundary.md) | Session boundary for interactive browser writes |
| Related | [ADR-0021](0021-bounded-dynamic-playlist-evaluations.md) | Bounded evaluation sessions that require an explicit result policy |
| Related | [ADR-0023](0023-dynamic-playlist-interchange.md) | Definition interchange that carries visibility, active state and policy |
| Related | [ADR-0019](0019-mql-engine-as-built.md) | As-built engine whose legacy evaluation path is preserved for policy-less definitions |
| Requirement | [design/prompts/DYNAMIC-PLAYLIST-IMPLEMENTATION.md](../prompts/DYNAMIC-PLAYLIST-IMPLEMENTATION.md) | Phased implementation plan, requests, defaults, tests and compatibility behavior |
| Evidence | [api/design/ACCEPTANCE.md](../../api/design/ACCEPTANCE.md) | Acceptance scenarios A15–A17, A21 and A77 |
| Evidence | [migration-metadata.json](../evidence/adr-migration/migration-metadata.json) | Authoritative migration mapping and legacy exception record |

## 13. Decision authority and lifecycle history

| Date | Event | Authority | Reference / explanation |
|---|---|---|---|
| 2026-12-05 | Proposed | Repository authoring in response to the owner's request for a complete phased implementation plan | Owner acceptance was outstanding at proposal time; the record authorized no runtime behavior at that point |
| 2026-12-05 | Migrated to the flat ADR repository | Repository migration under owner instruction of 2026-12-05 | [ADR-0006](0006-flat-adr-directory-governance.md); content normalized, Proposed status preserved |
| 2026-12-05 | Accepted | Project owner | Owner instruction in session on 2026-12-05; decision substance reviewed and approved |

The decision was accepted on 2026-12-05. It authorizes the recorded definition, lifecycle and authority model; implementation and the exact API contract remain separate work.

## 14. As-built reconstruction and outstanding decisions

This is an accepted decision record, not an as-built reconstruction. It depends on
the accepted [ADR-0021](0021-bounded-dynamic-playlist-evaluations.md) and
[ADR-0023](0023-dynamic-playlist-interchange.md); the Admin UI scope is carried by
the still-Proposed [ADR-0005](0005-dynamic-playlist-management.md).

Outstanding items:

- Migration of the owner's library and any production import are explicitly not
  authorized.
- The exact request shapes, defaults, failure codes and tests remain in the
  implementation plan rather than in this record.
