---
id: ADR-0109
title: "Curation administrative API, contracts and consumer surfaces"
status: Accepted
record_kind: decision
scope: cross-component
components:
  - api
  - admin-ui
  - cli
categories:
  - api
  - contract
  - authorization
  - ui
  - cli
summary: "Additive Curation admin operations, capability/scope enforcement, lockstep OpenAPI/CLI/Admin UI delivery and the approved curation/report experiences without a new listener surface."
date_recorded: "2026-12-24"
date_proposed: "2026-12-24"
date_accepted: "2026-12-24"
date_rejected: null
date_superseded: null
decision_authority: "Project owner"
decision_reference: "Direct owner instruction in the 2026-12-24 session authorizing Stage S1 of design/curations/AGENT-IMPLEMENTATION-PLAN.md after approving the ratified design/curations/ architecture at commit ab832af."
status_authority: "Project owner"
status_reference: "The same direct owner instruction in the 2026-12-24 session."
supersedes: []
superseded_by: []
amends: []
amended_by: []
refines:
  - ADR-0016
  - ADR-0031
  - ADR-0102
related_adrs:
  - ADR-0005
  - ADR-0024
  - ADR-0073
  - ADR-0100
  - ADR-0106
  - ADR-0107
  - ADR-0108
legacy_ids: []
qualification: "Accepted 2026-12-24. Implementation and verification are tracked by stages S5 through S9. This record authorizes no listener surface, no release and no version bump."
---

# ADR 0109 — Curation administrative API, contracts and consumer surfaces

## 1. Context and problem statement

Curation data is shared instance administration state. It must be available to
authorized administrative users and automation, not exposed as a new listener
capability. The feature spans list/detail/report APIs, asynchronous imports,
reference corrections, shared preferences, score explanations and a dense Admin
UI. The repository requires one authoritative OpenAPI artifact, generated client
bindings and a CLI that covers the declared operations without direct database
access.

The Admin UI already has seven top-level tabs and established navigation groups.
The approved Curation Detail must fit that shell without removing existing
functionality or degrading overflow behavior. It must render data from the API,
never package the design mockup as runtime UI, and must preserve focus and
filter state across interactions.

## 2. Requirements and decision drivers

| Requirement or constraint | Source/reference | Impact on this decision |
|---|---|---|
| Reads are allowed for `admin_reports` or `admin_catalog`; mutations require `admin_catalog` | [PRD](../../design/curations/PRD.md), [OPERATIONS](../../design/curations/OPERATIONS.md) | Server-side capability and scope checks on every route |
| Existing browser origin/CSRF and automation controls remain authoritative | ADR-0031, ADR-0102, [OPERATIONS](../../design/curations/OPERATIONS.md) | No new auth scheme or step-up exception |
| Contract additions must be additive and synchronized | ADR-0016, ADR-0031 | Slice-by-slice OpenAPI, re-vendor, generated bindings and CLI coverage |
| CLI is API-only and streams complete exports | ADR-0024, [API-CLI](../../design/curations/API-CLI.md) | No direct DB or partial-page export |
| Admin UI uses the running shell and approved design language | [UI](../../design/curations/UI.md) | Preserve seven tabs; use generated data and Operations components |
| Curation artwork uses the existing artwork boundary | ADR-0100, [SPEC](../../design/curations/SPEC.md) | Add a `curation` owner kind; no binary columns |
| Reports and exports must be stable and safe | [REPORTS](../../design/curations/REPORTS.md), [OPERATIONS](../../design/curations/OPERATIONS.md) | Snapshot-bound pages, exact CSV and formula neutralization |

## 3. Alternatives considered

| Alternative | Advantages | Disadvantages and risks | Disposition |
|---|---|---|---|
| Create a new listener-facing API and UI | Reusable for future discovery | Expands authorization product and compatibility surface before approval | Rejected |
| Add all OpenAPI routes as stubs in advance | Consumer generation early | Fails the operation-coverage and contract checks and advertises absent behavior | Prohibited |
| Return JSON only and let the UI calculate scores/ranks | Less server code | Duplicates calculations, risks drift and leaks unauthorized facets | Rejected |
| Add an eighth top-level tab unconditionally | Prominent entry point | Risks overflow and removal/displacement of existing tabs | Rejected; use Library group |
| Additive admin API with generated clients, CLI parity and reviewed UI | One contract and one server authority | More careful incremental delivery | Selected |

## 4. Decision

1. **Administrative surface.** Add focused operations under `/api/v1/admin` for
   sources, import runs/drafts, Curations and entries, editions and comparisons,
   references/preferences and split/merge, qualification policies, missing and
   Acclaim reports, Release/reference/Artist memberships, extended reports,
   saved views, acquisition planning and reconcile/recalculate jobs. Use typed
   payloads, explicit nullability, limits, expected revisions, idempotency keys for
   mutations, stable cursor/snapshot contracts and machine-readable errors.
   Operations are additive; no published `/api/v1` operation is removed, narrowed
   or redefined.
2. **Authorization.** Enforce the intersection of the authenticated account's
   capability and the automation credential's scope before resolving resources,
   counts, caches or links. Entry/card/reference reads permit `admin_reports` or
   `admin_catalog` with `catalog.admin.read` or `reporting.read`. Reports and
   exports permit the same interactive capabilities with `reporting.read`.
   Mutations require `admin_catalog` and `catalog.admin.write`, with existing
   origin/CSRF protection and ADR-0102's no-new-step-up rule. Trigger/cancel jobs
   permit `admin_catalog` or `admin_jobs` with `operations.write` or
   `catalog.admin.write`. Authorization is rechecked at apply and scheduled
   execution. Global network configuration remains environment-only.
3. **Exact contracts.** Scores and weights cross the wire as lossless decimal or
   micro-point strings, never binary floating point. The server computes totals,
   ranks, scope and completion. Exports use the same snapshot and filters as the
   visible report. Server-issued cursors bind caller, query, sort and generation;
   expired or conflicting cursors are explicit errors. A mutation is keyed to
   actor, operation, target, revision and content fingerprint, so replay cannot
   create a second activation and conflicting reuse is rejected.
4. **Lockstep delivery.** Every slice adds its real handlers, OpenAPI operations,
   re-vendored copies, generated Admin UI bindings/validators/matrix and matching
   CLI coverage together. `make contracts`, consumer codegen and
   `make contracts-check` must pass in the same change. Do not land unimplemented
   stub operations. The CLI remains API-only, streams all pages for exports,
   writes machine data to stdout and progress to stderr, requires explicit
   confirmation for reviewed mutations, handles safe file replacement and never
   blindly replays an ambiguous timeout.
5. **Admin UI navigation and artwork.** Keep all seven existing top tabs,
   including `API`, and mount the Curation group under Library. Verify responsive
   overflow and 200% zoom. Curator artwork uses the existing artwork owner-kind
   mechanism with a `curation` owner; otherwise use a deterministic four-cover
   collage from distinct linked Releases in source order with neutral artwork
   fallback. Never package the supplied mockup raster as runtime UI.
6. **Approved Curation Detail and reports.** Curation Detail shows the active
   edition, source order and published ranks, full-edition actual/adjusted
   completion, pre-tab predicate recounting, search/rank/tier/filter controls,
   grid/table state, editable reviewed drafts, edition history/diff/restore and
   export. Medals apply only to true published ranks 1–3. Display Acclaim to two
   decimal places, preserve source ranks after sorting/filtering, show historical
   membership separately and require confirmation for Ignored reversal. Release
   detail exposes one card per active Curation, initially nine and then an exact
   remainder without duplication or focus loss, plus unscored/unranked and
   historical distinctions. Acclaim reports separate “score using these Curations”
   from “filter these results” and expose explanations.
7. **Reports and exports.** The consolidated Missing report has one row per
   distinct resolved reference, counts distinct qualifying Curations, preserves
   unknown years as null, and exposes expanded, artist-only and JSON/CSV/TSV
   forms. The required compact CSV has exactly `Artist,Release,Year,CurationCount`
   in that order and one header. Spreadsheet-safe text cells neutralize formula
   prefixes; structured JSON retains lossless input. Reports, charts and exports
   identify their scope, generation and as-of snapshot. Saved views and grouping
   never carry credentials or public-link secrets.
8. **Accessibility and state.** Use the Operations Light/Dark design system,
   semantic tables and labelled controls, keyboard sorting, accessible focus
   return, explicit loading/empty/no-match/error/stale/denied states and recovery
   that preserves review edits. Long Unicode titles wrap, controls reflow and
   narrow layouts avoid page-level horizontal scrolling. Do not present the design
   raster as application content.

## 5. Rationale

The native API already owns authorization, data and calculations, so extending
its administrative surface avoids a second product boundary and keeps the CLI and
UI consistent. Generating consumers from a sliced authoritative contract prevents
drift and prevents advertising routes that do not exist. Mounting Curation under
Library preserves the established shell and reduces navigation regression risk.
Exact snapshot, revision and export contracts are necessary because the reports
combine multiple Curations and must remain explainable while inputs change.

## 6. Binding architectural constraints and invariants

| Constraint ID | Required or prohibited behavior | Verification reference |
|---|---|---|
| ADR-0109-C01 | Curation operations MUST be additive administrative `/api/v1` operations with no new listener capability and no removal/redefinition of published operations. | V01 |
| ADR-0109-C02 | Every read, write, job, export and direct link MUST enforce the documented capability/scope intersection before resolving protected data or effects. | V02 |
| ADR-0109-C03 | Mutations MUST use revision checks, actor auditing, idempotency and browser protections; stale/unauthorized requests MUST have no partial effect. | V03 |
| ADR-0109-C04 | OpenAPI, vendored copies, generated consumers and CLI operation coverage MUST land and pass contract checks in the same change; no stub routes. | V04 |
| ADR-0109-C05 | Exact scores/weights and snapshot-bound cursors/exports MUST avoid lossy client calculations, mixed generations and partial-page exports. | V05 |
| ADR-0109-C06 | The Admin UI MUST preserve the existing seven top tabs and established shell, render API data, use curated artwork fallback and pass overflow/accessibility checks. | V06 |
| ADR-0109-C07 | The required compact missing CSV MUST have exactly the four columns and safe spreadsheet behavior; structured output remains lossless. | V07 |
| ADR-0109-C08 | Release cards MUST be one per active Curation, initial nine and complete remainder retrieval, with correct historical/unscored/tie presentation and focus restoration. | V08 |
| ADR-0109-C09 | The CLI MUST be API-only, cover declared operations, stream complete exports and perform safe confirmations and ambiguous-timeout handling. | V09 |

## 7. Consequences and trade-offs

### Positive consequences

- Curation administration and reporting are available through one authorized,
  versioned contract across UI, API and CLI.
- Generated bindings and operation coverage reduce contract drift.
- The existing navigation and artwork boundaries remain intact.

### Negative consequences and risks

- The API, CLI and UI must change together for each slice, increasing sequencing
  discipline.
- Dense Curation detail and release-card grids require careful responsive, focus
  and query-state work.
- The administrative capability is broader than a listener feature; authorization
  mistakes would be consequential.

### Compatibility and product behavior

The changes are additive under `/api/v1`, with product and component versions
unchanged until the release process (ADR-0016). CLI commands and Admin UI views
are new; existing tabs, commands and routes are preserved. There is no public
sharing, listener discovery or personal Curation visibility in this scope. The
feature does not publish a release, change production data or qualify a real
publisher.

## 8. Security, privacy and data integrity

Authorization occurs before resource resolution and before counts, facets, caches
or downloadable exports. Imports cannot grant access, trust or scoring authority.
Browser mutations retain same-origin and CSRF rules; automation credentials are
intersected with current account capabilities, so revocation takes effect
immediately. Job execution rechecks authority. Cursor and idempotency state is
caller-bound and expiring. Logs and audit records avoid secrets, signed query
strings and high-cardinality raw evidence. Cross-site scriptable source text is
escaped and external links use safe handling. No HTML/JS from a source is
executed and no raster design asset becomes runtime content.

## 9. Performance, memory and operational implications

Long reports use server filtering/sorting, stable cursors and bounded page sizes;
exports stream or use bounded asynchronous work with memory independent of total
result size. UI pages avoid per-row requests and preserve prior results while
refreshing. Route/query plans, report latency, export volume, queue lag and stale
generation age are observable. The scale and selected-scope targets in
[OPERATIONS](../../design/curations/OPERATIONS.md) are measured by T20 and may not
be claimed as achieved by this decision. Admin UI responsive and accessibility
checks include 390px, 768px, 1440px and 200% zoom in both themes.

## 10. Implementation, migration and recovery

Implementation is sliced: first sources/imports/Curations/entries/references and
missing export, then Acclaim/membership cards/extended reports/planner, then the
two Admin UI portions. Each slice updates authoritative OpenAPI and generated
consumers together, adds CLI coverage and tests authorization. Additive database
changes use the manual migration runner and no binary columns. Existing
navigation, routes and API behavior are preserved unless a verified additive
change is required. Failed jobs, stale previews and canceled builds leave the
previous active edition/generation and review edits intact. A safe retry creates a
new attempt; an ambiguous mutation reply is resolved by querying state, not by
automatic replay.

## 11. Verification and architectural fitness

| Verification ID | Constraint(s) | Test/check or review method | Expected result | Evidence/status |
|---|---|---|---|---|
| V01 | ADR-0109-C01 | Contract diff, route tests and generated-client compatibility | Only additive admin operations; existing operations untouched | Planned |
| V02 | ADR-0109-C02 | Anonymous/listener/read-only/scoped/admin/deep-link authorization tests | Correct allow/deny before protected data and no denied side effects | Planned |
| V03 | ADR-0109-C03 | Revision, idempotency, CSRF/origin, concurrent-write and replay tests | One effect; conflicts and stale decisions fail atomically | Planned |
| V04 | ADR-0109-C04 | `make contracts`, codegen, `make contracts-check` and CLI prechecks | No drift, no unmatched operation and no stub route | Planned |
| V05 | ADR-0109-C05 | Snapshot, cursor, page-boundary and exact-number tests | Stable complete exports and no mixed generations/floats | Planned |
| V06 | ADR-0109-C06 | Shell/overflow/axe/responsive Playwright checks | Seven tabs preserved; Curation group fits; approved detail renders API data | Planned |
| V07 | ADR-0109-C07 | Exact fixture comparison and unsafe-cell tests | Exact four-column CSV and safe spreadsheet behavior | Planned |
| V08 | ADR-0109-C08 | 0/1/9/10/37-card and focus/deep-link tests | Correct active cards, remainder and focus; historical/unscored correct | Planned |
| V09 | ADR-0109-C09 | CLI contract, export-stream, confirmation and timeout tests | Complete streaming, stderr/stdout discipline and safe mutation semantics | Planned |

Implementation and the full acceptance ledger are tracked by stages S5 through
S9. This record does not assert those checks have passed.

## 12. Related decisions and references

| Relationship | Reference | Explanation |
|---|---|---|
| Refines | [ADR-0016](0016-ecosystem-versioning.md) | Additive `/api/v1` compatibility and unreleased version discipline |
| Refines | [ADR-0031](0031-generated-operation-catalog.md) | Requires CLI operation coverage in lockstep |
| Refines | [ADR-0102](0102-catalog-curation-without-recent-auth-step-up.md) | Applies the established catalog-curation authentication rule |
| Related | [ADR-0005](0005-dynamic-playlist-management.md) | Admin UI acceptance and feature-surface precedent |
| Related | [ADR-0024](0024-api-only.md) | CLI remains API-only |
| Related | [ADR-0073](0073-read-only-configuration-and-doctor.md) | Read-only configuration projection |
| Related | [ADR-0100](0100-artwork-discovery-and-replacement.md) | `curation` artwork owner kind uses the artwork boundary |
| Related | [ADR-0106](0106-curation-reference-and-collection-model.md), [ADR-0107](0107-curation-import-and-url-fetch-policy.md), [ADR-0108](0108-acclaim-scoring-and-generations.md) | Data, import and scoring decisions surfaced by these operations |
| Requirement | [API-CLI](../../design/curations/API-CLI.md), [UI](../../design/curations/UI.md), [REPORTS](../../design/curations/REPORTS.md) | Consumer and presentation requirements |

## 13. Decision authority and lifecycle history

| Date | Event | Authority | Reference / explanation |
|---|---|---|---|
| 2026-12-24 | Proposed and accepted | Project owner | Direct owner instruction authorizing Stage S1 for the architecture ratified at `ab832af`; additive record |

## 14. As-built reconstruction and outstanding decisions

This is not an as-built reconstruction. It records the owner-authorized consumer
surface and contract policy. Exact operation IDs, response schema field names,
component names and page copy remain implementation choices as long as they
satisfy the accepted contract, authorization, compatibility and accessibility
constraints. No additional listener, sharing or public-discovery surface is
authorized by this record.
