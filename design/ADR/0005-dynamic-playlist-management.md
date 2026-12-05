---
id: ADR-0005
title: "Integrated dynamic playlist management"
status: Proposed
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
summary: "Proposes complete Admin UI management of dynamic playlists backed by the API, including definition views, lifecycle controls, import/export and privacy boundaries."
date_recorded: "2026-12-05"
date_proposed: "2026-12-05"
date_accepted: null
date_rejected: null
date_superseded: null
decision_authority: null
decision_reference: null
status_authority: null
status_reference: null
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
qualification: "Proposed, not accepted. It depends on proposed API ADRs 0020-0023. The implementation plan is design/prompts/DYNAMIC-PLAYLIST-IMPLEMENTATION.md; documenting or accepting this ADR would not implement the feature."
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

This is a proposal. If accepted, the decision would be:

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

## 5. Rationale

The owner wants installation-wide and personal playlist management through the
browser. A dedicated UI over server-owned operations satisfies that need without
granting administrators access to private personal state or creating a second
query engine. The phase plan is the execution and evidence ledger.

## 6. Binding architectural constraints and invariants

These constraints are proposed, not binding until the owner accepts the record.
They would require:

| Constraint ID | Required or prohibited behavior | Verification reference |
|---|---|---|
| ADR-0005-C01 | Playlist management MUST be API-backed; the UI MUST NOT mutate storage or become an MQL parser. | V01 |
| ADR-0005-C02 | Private personal definitions MUST NOT be visible through the administrative view; catalog management requires effective catalog authority. | V02 |
| ADR-0005-C03 | No navigation, draft preview or protected request may render before session and capability authorization. | V03 |
| ADR-0005-C04 | Unsaved MQL and uploaded documents MUST NOT be placed in URLs, persistent browser storage or telemetry. | V04 |
| ADR-0005-C05 | The feature MUST NOT introduce an all-in-one runtime, broker, database, workspace manager or shared package. | V05 |
| ADR-0005-C06 | Administration MUST NOT consent to community rating sharing on another listener's behalf. | V02 |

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
DP-00 to DP-09. The schema changes are additive; existing definitions without a
result policy keep their legacy behavior. Recovery uses existing retirement and
revision semantics. No production import, release or migration of the owner's
library is authorized by this proposal.

## 11. Verification and architectural fitness

| Verification ID | Constraint(s) | Test/check or review method | Expected result | Evidence/status |
|---|---|---|---|---|
| V01 | ADR-0005-C01 | API contract, unit and database tests plus browser workflow | UI operations are API-backed; no direct storage mutation | Planned in the phase plan |
| V02 | ADR-0005-C02, C06 | Authorization tests for catalog, personal and consent paths | Private personal data is not exposed; consent is self-service only | Planned |
| V03 | ADR-0005-C03 | Browser tests for pre-authorization render | No protected read before authorization | Planned |
| V04 | ADR-0005-C04 | Storage/telemetry review and browser tests | Unsaved MQL is not persisted in URLs or browser storage | Planned |
| V05 | ADR-0005-C05 | Compose/runtime review | No new all-in-one runtime or shared package | Review |

## 12. Related decisions and references

| Relationship | Reference | Explanation |
|---|---|---|
| Refines | [ADR-0003](0003-single-repository-consolidation.md) | Uses the consolidated components; does not change the repository topology |
| Related (depends on) | [ADR-0020](0020-dynamic-playlist-definitions-and-authority.md) | Definition policy, lifecycle and management authority |
| Related (depends on) | [ADR-0021](0021-bounded-dynamic-playlist-evaluations.md) | Bounded persistent evaluations |
| Related (depends on) | [ADR-0022](0022-community-rating-membership.md) | Consent-based community rating membership |
| Related (depends on) | [ADR-0023](0023-dynamic-playlist-interchange.md) | Definition interchange and evaluated snapshots |
| Plan | `design/prompts/DYNAMIC-PLAYLIST-IMPLEMENTATION.md` | Phases, tests and status evidence |

## 13. Decision authority and lifecycle history

| Date | Event | Authority | Reference / explanation |
|---|---|---|---|
| 2026-12-05 | Proposed | Author / repository | Owner requested the management scope; owner acceptance of this record is outstanding |

## 14. As-built reconstruction and outstanding decisions

This is not an as-built reconstruction. Outstanding: the owner must accept,
reject or revise this proposal and the dependent proposed API records. Until then
the phases remain unimplemented and no acceptance or production claim is made.
