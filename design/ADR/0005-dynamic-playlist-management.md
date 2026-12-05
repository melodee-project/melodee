---
id: ADR-0005
title: "Integrated dynamic playlist management"
status: Accepted
record_kind: decision
scope: cross-component
components:
  - admin-ui
  - api
  - auth-ui
  - cli
categories:
  - playlists
  - ui
  - api-contract
summary: "Proposes complete Admin UI management of dynamic playlists backed by the API, with acceptance gates for the accepted definition, evaluation, consent and interchange decisions."
date_recorded: "2026-12-05"
date_proposed: "2026-12-05"
date_accepted: "2026-12-05"
date_rejected: null
date_superseded: null
decision_authority: "Project owner"
decision_reference: "Owner confirmation in session on 2026-12-05 of the revised ADR-0005."
status_authority: "Project owner"
status_reference: "Owner confirmation in session on 2026-12-05 of the revised ADR-0005."
supersedes: []
superseded_by: []
amends: []
amended_by: []
refines:
  - ADR-0003
related_adrs:
  - ADR-0020
  - ADR-0021
  - ADR-0022
  - ADR-0023
legacy_ids:
  - "design/adr/0005-dynamic-playlist-management.md"
qualification: "Accepted on 2026-12-05 after the owner confirmed the revised API-first UI decision. The UI acceptance matrix, Playwright/accessibility/privacy gates and feature-flag rollout condition are mandatory implementation work. Acceptance is not implementation, contract publication, release or production migration."
---

# ADR 0005 — Integrated dynamic playlist management

## 1. Context and problem statement

The owner has explicitly requested full Dynamic Playlist management in the
Admin UI: create, edit, delete, import, export and activate/deactivate, with a
phase-by-phase implementation specification. The existing Operations design
kit deferred playlist editing in the absence of product authorization. That
assumption no longer describes the requested scope.

The backend remains authoritative; browser applications and the CLI remain
independent API consumers. The C# and retained native clients are separate
repositories and are not changed by this plan.

## 2. Requirements and decision drivers

| Requirement or constraint | Source/reference | Impact on this decision |
|---|---|---|
| Full Admin UI playlist management with a phased specification | Owner request recorded in this proposal; `design/prompts/DYNAMIC-PLAYLIST-IMPLEMENTATION.md` | The UI needs create, edit, delete, import, export and active-state controls |
| API remains authoritative for authorization, evaluation and policy | [ADR-0011](0011-query-and-user-state.md), [ADR-0015](0015-browser-session-boundary.md) | The UI validates through the API; it never becomes a second MQL parser |
| Private personal state must not be exposed administratively | [ADR-0020](0020-dynamic-playlist-definitions-and-authority.md), [ADR-0022](0022-community-rating-membership.md) | Catalog and personal scopes have explicit management boundaries |
| No all-in-one runtime, broker, database or shared package | [ADR-0003](0003-single-repository-consolidation.md) | Existing API and UI components carry the feature |
| Accessibility, themes and responsive behavior are binding UI conventions | Pre-migration root AGENTS and Operations design kit | Implementation must cover both themes, keyboard and responsive layouts |

## 3. Alternatives considered

| Alternative | Advantages | Disadvantages and risks | Disposition |
|---|---|---|---|
| Full Admin UI management over API operations | Complete owner-requested workflow with server authority | Cross-component contract and UI work | Proposed |
| Keep playlist editing out of the UI and edit files on a volume | No UI work | Contradicts the owner request and creates unsafe direct storage edits | Rejected |
| Build a separate playlist service or broker | Isolates evaluation | New runtime, operational surface and shared-state risk | Rejected |
| Support catalog templates only | Smaller change | Does not satisfy personal management or listener consent requirements | Rejected |

## 4. Decision

The accepted decision is:

1. Add Dynamic Playlists under the existing Library navigation, mounted at
   /admin/library/playlists. Use existing Mantine controls, Melodee branding,
   Operations tokens and responsive/accessibility patterns. Extend the
   component design inventory, screen specification and acceptance matrix.
2. Provide catalog-template, current-user and shared-definition views.
   Catalog administrators manage catalog templates. Current users manage
   their own personal definitions; another account's public personal
   definition is read-only and can be copied. Private personal definitions
   never become visible through the administrative view.
3. Provide new/edit/detail routes, explicit validation and preview, active
   state controls, duplicate, revision-aware deletion, JSON upload/paste
   import with preview/apply, definition download, and evaluated snapshot
   download. Distinguish definitions from evaluated Tracks everywhere.
   A complete workflow must have real API-backed behavior.
4. Keep AuthBoundary around the complete application. No navigation, draft
   preview or protected request may render before session and capability
   authorization. Continue using the Auth UI and validated same-origin
   continuations. Add no credential or impersonation controls.
5. Use the registry for MQL field assistance, and server responses for all
   semantic validation, query evaluation, ownership and policy. An editor
   must not become a separate MQL parser. Keep unsaved MQL and uploaded
   documents out of URLs, persistent browser storage and telemetry.
6. Add a current-account rating-sharing control with explicit explanation,
   wired only to the self-service consent resource from API ADR 0022.
   Administrators cannot consent on another listener's behalf.
7. Deliver matching API and CLI workflows, and route OpenSubsonic and
   Jellyfin dynamic reads through the shared evaluation service. Do not
   add an all-in-one runtime, broker, database, workspace manager or shared
   package. Do not modify Android, MeloAmp or C# repositories.
8. Verify API/contract/unit/database/protocol behavior, real disposable
   browser workflows, both themes, keyboard/accessibility, responsive
   layouts and bounded scale. Record external device qualification
   separately; do not promote backend-only evidence to product parity.


### Revision 2026-12-05 — API-first acceptance gates

The owner-directed review recommends accepting the API decisions first and
freezing their contract before the UI is authorized. ADR-0020, ADR-0021,
ADR-0022 and ADR-0023 are now Accepted. This revision adds these conditions to
the proposal:

- The API OpenAPI artifact and every consumer copy MUST be updated, re-vendored
  and regenerated before UI implementation begins; the UI MUST consume only
  published operations.
- A UI acceptance matrix MUST cover the definition list, create/edit/detail,
  validation/preview, activation/deactivation, duplicate, revision-aware
  deletion, JSON import preview/apply, definition download and snapshot download,
  including empty, loading, error and permission-denied states.
- Real-browser Playwright workflows MUST exercise catalog and personal views,
  import/apply receipts, deletion and consent controls; both themes, keyboard
  navigation, focus handling and responsive layouts MUST be checked.
- Negative tests MUST prove that private personal definitions and community
  consent are not exposed through administrative views or audit payloads.
- A feature flag/rollout path MUST be recorded, and no production import,
  release, deployment or owner-library migration is authorized by this decision.


## 5. Rationale

The owner wants installation-wide and personal playlist management through the
browser. A dedicated UI over server-owned operations satisfies that need without
granting administrators access to private personal state or creating a second
query engine. The phase plan is the execution and evidence ledger.

## 6. Binding architectural constraints and invariants

These constraints are binding for the accepted decision; implementation and
qualification conditions remain mandatory.

| Constraint ID | Required or prohibited behavior | Verification reference |
|---|---|---|
| ADR-0005-C01 | Playlist management MUST be API-backed; the UI MUST NOT mutate storage or become an MQL parser. | V01 |
| ADR-0005-C02 | Private personal definitions MUST NOT be visible through the administrative view; catalog management requires effective catalog authority. | V02 |
| ADR-0005-C03 | No navigation, draft preview or protected request may render before session and capability authorization. | V03 |
| ADR-0005-C04 | Unsaved MQL and uploaded documents MUST NOT be placed in URLs, persistent browser storage or telemetry. | V04 |
| ADR-0005-C05 | The feature MUST NOT introduce an all-in-one runtime, broker, database, workspace manager or shared package. | V05 |
| ADR-0005-C06 | Administration MUST NOT consent to community rating sharing on another listener's behalf. | V02 |
| ADR-0005-C07 | The API OpenAPI artifact and every consumer copy MUST be updated and re-vendored before UI implementation; the UI MUST use only published operations. | V06 |
| ADR-0005-C08 | A UI acceptance matrix and real-browser Playwright workflows MUST cover the recorded routes and states, both themes, keyboard/focus and responsive layouts. | V07 |
| ADR-0005-C09 | Negative tests MUST prove that private personal definitions and community consent are not exposed through administrative views or audit payloads. | V02 |
| ADR-0005-C10 | Rollout MUST use a recorded feature flag/rollout path; no production import, release, deployment or owner-library migration is authorized by this record. | V08 |

## 7. Consequences and trade-offs

### Positive consequences

The owner can manage installation-wide definitions through the browser without
editing files on a mounted media volume. The
[phase plan](../prompts/DYNAMIC-PLAYLIST-IMPLEMENTATION.md) is the execution
specification and status ledger.

### Negative consequences and risks

The proposal requires API and client contract work, additional UI state and real
browser qualification. Its phases remain unimplemented until their stated evidence
exists; documenting or accepting this ADR is not completion of the feature or
permission to publish or deploy.

### Compatibility and product behavior

Definition editing and evaluated snapshots are new surface. Existing playlist
behavior must remain compatible; no all-in-one runtime or direct storage mutation
is introduced. The C# and native client repositories are not modified.

## 8. Security, privacy and data integrity

The proposal preserves the session and capability boundary, keeps private personal
state out of administrative views, requires explicit self-service consent for
community rating sharing and forbids credential or impersonation controls. MQL and
uploaded documents are not persisted in URLs or browser storage. Server-side
evaluation and policy remain authoritative.

## 9. Performance, memory and operational implications

Evaluation is bounded by the proposed API ADRs. The Admin UI must verify both
themes, keyboard/accessibility, responsive layouts and bounded scale. No new
runtime service is introduced, so operational overhead stays within the existing
components.

## 10. Implementation, migration and recovery

Implementation follows `design/prompts/DYNAMIC-PLAYLIST-IMPLEMENTATION.md` phases
DP-00 to DP-09, in API-first order: accept and implement the API decisions, update
and re-vendor the OpenAPI contract, then build the UI against only published
operations. The schema changes are additive; existing definitions without a result
policy keep their legacy behavior. Recovery uses existing retirement and revision
semantics. No production import, release, deployment or migration of the owner's
library is authorized by this decision.

## 11. Verification and architectural fitness

| Verification ID | Constraint(s) | Test/check or review method | Expected result | Evidence/status |
|---|---|---|---|---|
| V01 | ADR-0005-C01 | API contract, unit and database tests plus browser workflow | UI operations are API-backed; no direct storage mutation | Planned in the phase plan |
| V02 | ADR-0005-C02, C06 | Authorization tests for catalog, personal and consent paths | Private personal data is not exposed; consent is self-service only | Planned |
| V03 | ADR-0005-C03 | Browser tests for pre-authorization render | No protected read before authorization | Planned |
| V04 | ADR-0005-C04 | Storage/telemetry review and browser tests | Unsaved MQL is not persisted in URLs or browser storage | Planned |
| V05 | ADR-0005-C05 | Compose/runtime review | No new all-in-one runtime or shared package | Review |
| V06 | ADR-0005-C07 | Contract diff, re-vendor and generated-client checks | UI consumes only published operations and every consumer copy matches the authoritative artifact | Planned |
| V07 | ADR-0005-C08 | Playwright workflows for every matrix route/state, both themes, keyboard/focus and responsive viewports | All recorded UI states and accessibility checks pass in a disposable stack | Planned |
| V08 | ADR-0005-C09, C10 | Negative privacy tests and feature-flag/rollout review | No private personal/consent exposure; rollout path recorded; no production action implied | Planned |

## 12. Related decisions and references

| Relationship | Reference | Explanation |
|---|---|---|
| Refines | [ADR-0003](0003-single-repository-consolidation.md) | Uses the consolidated components; does not change the repository topology |
| Related (accepted dependency) | [ADR-0020](0020-dynamic-playlist-definitions-and-authority.md) | Accepted definition policy, lifecycle and management authority |
| Related (accepted dependency) | [ADR-0021](0021-bounded-dynamic-playlist-evaluations.md) | Accepted bounded persistent evaluations |
| Related (accepted dependency) | [ADR-0022](0022-community-rating-membership.md) | Accepted consent-based community rating membership |
| Related (accepted dependency) | [ADR-0023](0023-dynamic-playlist-interchange.md) | Accepted definition interchange and evaluated snapshots |
| Plan | `design/prompts/DYNAMIC-PLAYLIST-IMPLEMENTATION.md` | Phases, tests and status evidence |

## 13. Decision authority and lifecycle history

| Date | Event | Authority | Reference / explanation |
|---|---|---|---|
| 2026-12-05 | Proposed | Author / repository | Owner requested the management scope; owner acceptance of this record is outstanding |
| 2026-12-05 | Revised (Proposed at the time) | Owner-directed review | ADR-0020–ADR-0023 accepted; API-first sequencing, UI acceptance matrix, Playwright/accessibility/privacy gates and feature-flag rollout added |
| 2026-12-05 | Accepted | Project owner | Owner confirmed the revised UI decision; implementation and contract work remain separate |

## 14. As-built reconstruction and outstanding decisions

This is not an as-built reconstruction. ADR-0020–ADR-0023 and this UI decision are
accepted; the phases remain unimplemented until the API contract, UI acceptance
matrix, Playwright/accessibility/privacy gates and feature-flag rollout are
delivered. Acceptance authorizes implementation, not production import, release or
deployment.
