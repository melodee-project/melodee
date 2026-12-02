# Implementation specification — melodee-admin-ui

## Objective

Build the administration application using the approved Melodee Operations design. Reuse established project stack and contracts. Match all applicable screen/state references in both themes, with genuine typed server integration, accessible navigation, and safe operational controls. The offline previews are visual fixtures, not a production starter application. No fake data in released screens.

## Stack and architecture

Follow the established ecosystem: TypeScript, React, Vite, React Router v7, Mantine. Use the repository's locked versions and existing tooling. Do not introduce a parallel design framework, Carbon, another router, or ad hoc styling. Prefer existing utilities; propose dependencies only when justified, license-compatible, and tested. The separate `melodee-auth-ui` is the authentication/consent entry point; integrate its validated same-origin session/cookie/CSRF and safe continuation contracts. Do not create a second auth UI or persist bearer credentials in the browser. Scope authorization is enforced by the server; the UI renders capability-aware controls but must treat server results as authoritative.

Suggested feature decomposition (adapt names to repo conventions, not behavior):

```
src/
  app/              # boot, providers, router, shell, navigation, theme
  design-system/    # semantic tokens, Mantine theme bridge, shared components
  api/              # vendored schema, generated types, typed transport, errors
  features/
    overview/ search/ catalog/ corrections/ quality/ ingest/ jobs/
    storage/ reports/ access/ devices/ integrations/ notifications/
    legacy/ system/ settings/
  shared/           # formatters, dates, IDs, permissions, validation, state
  test/             # deterministic API fixtures, accessibility, visual tests
```

Keep durable design material in `design/` and user help in `docs/`. Record approved design version, actual API revision/hash, frontend dependencies, and decisions. Component names in DESIGN-SYSTEM.md describe behavior, not permission to duplicate logic. Implement route modules, reusable state boundaries, exact typed DTO adapters, safe domain formatting, and common forms. Use server query parameters and cursor pagination; do not load the complete library into the browser. Use bounded cache with authorization-aware keys and avoid N+1 enrichment. Limit detail enrichment to selected/visible rows if contract supports it; if a column cannot be obtained efficiently and accurately, show unavailable or remove it, with documented design reconciliation. Avoid client-side search indexes for the whole catalog. Use no binary blobs in database; do not assume browser direct filesystem access.

## Contract gate (mandatory before connecting live calls)

1. Inspect actual repository HEAD, status, design docs, open issues, and existing CI. Read current committed `openapi/v1/openapi.json` in upstream `melodee-api`; record commit, SHA-256 and `info.version`. Compare against `contracts/CONTRACT-BASELINE.md` and every operation ID in `screen-inventory.json`. The retrieved main artifact reported 1.0.0, while prior project work reported 1.6.2: these are not automatically equivalent. A higher version or committed work is not proof of compatible payloads.
2. Vendor the authoritative agreed upstream artifact; regenerate types and drift gate; compare actual served `/api/v1/openapi.json` in disposable integration environment. Validate generated types and response schema. Do not consume uncommitted sibling worktrees. Don't silently choose an older artifact just to pass tests.
3. Build machine-readable route-to-operation-to-permission matrix from actual OpenAPI plus authoritative backend policy and eight-scope registry, where applicable. Test browser session authorization intersection and CSRF. Show only server-permitted capabilities; distinguish credential scopes from account capabilities; no blanket admin grant. For unresolved operations keep action disabled with explanation and log blocker. If a previously omitted endpoint now exists, update design spec intentionally, not by inference.
4. For each operation verify method/path, query, required body, nullable and optional fields, enum values, pagination, error responses, idempotency/revision and authorization. No handwritten guess about `PATCH`, `DELETE`, bulk mutation, or `totalCount`. Validate server-returned data, do not coerce missing values. `contracts/operation-map.json` is a reference to the retrieved snapshot, not a replacement for the current OpenAPI artifact.

## Route and workflow boundaries

Use the canonical route patterns in SCREEN-SPEC.md; action/query-state examples are modal state or subroutes as appropriate. Route params use actual public IDs, never fixture IDs. A browser refresh/deep link must rehydrate context without accidentally repeating a mutation; credentials issued views cannot restore secrets. Route guards preserve safe continuation and distinguish auth, permission, not-found and service error. A single authentication boundary must wrap the whole application shell: render only a branded loading screen while session/authorization is pending, replace the document with the dedicated Auth UI for an anonymous or expired session, render a standalone Access Denied page for an authenticated non-administrator, and render a standalone retry page when the API is unavailable. No administration layout, navigation, quick action or page read may render before authorization, and the continuation must preserve only allowlisted administration paths plus functional query state (never tracking parameters). Keep search/filter/page state where appropriate in URL, but never token, secret, private filesystem path, or sensitive import content in URL. Cursor navigation maintains stack for Previous; reset cursor when filters change. Use explicit back action and browser back/forward behavior.

### Catalog and curation

Canonical list/search/detail, Track availability, Artist aliases, Release classification/virtual membership, metadata locks, preferred asset, Track genres, match decisions, quality/reassessment, artwork, review resolution, merge/split and correction transfer. Do not implement arbitrary CRUD, generic metadata patch, direct creation/deletion, arbitrary Track playback or unbounded catalog download without a verified contract. Compare identities, evidence, conflicting fields and affected references before merge. Require source/target IDs, exact confirmation, and review journal provenance. Split only with known merge journal. Treat correction export/import as portable corrections, not ingestion or merge replay. Match decision review is scoped; an accept decision does not automatically mutate unrelated catalog records. Keep source evidence distinct from canonical fields. Do not fake assessment scores. Do not invent supported genres; use canonical registry and current contract. Prefer Track terminology throughout UI.

### Ingest, jobs and storage

Select actual inbound storage volume and relative path; validate restrictions; enqueue returns job ID, not completed result. Normalize is separate and follows approved media policy; do not offer arbitrary encoding changes or a local filesystem upload. Inventory shows current state, stage, attempts, progress and eligibility only from server. Job actions use reason where required, preserve terminal history, refresh after server response. Job control updates require current revision/ETag if documented, use explicit unit controls, no undisclosed defaults. Schedules use actual kind, interval, next due, enabled and overlap policy; retire semantics must preserve history, verify against 1.6.x work. No blanket run-now on arbitrary schedule; run-due explicitly covers eligible schedules. Storage display separates volume state, assets, logical preferred identity, available bytes and retired bytes; actual free-space/capacity only when verified. Use durable verified move job, distinguish queue from move completion. Quarantine/release affects availability only as server reports. Do not implement file deletion or physical move from browser. No production collection/NAS access during development.

### Reports and system

Catalog, storage, provider, jobs, quality and ingestion reports map to their documented endpoints; snapshots capture supported report kinds only. Separate snapshot point-in-time data from live report. Format UTC timestamps, timezone display/selection where the API permits, and preserve `unknown` and coverage. CSV/JSON export uses documented format or client formatting of returned data where safe and labeled; no synthetic historical trends. Use bounded queries and date ranges; label days and units. Metrics/health capability is not an audit log, readiness guarantee or invented uptime. Notifications use documented delivery/inbox operations and Telegram core; webhooks backlog, no guessed setup/test payload or channel secrets. Legacy preview/reconcile remains read-only unless current verified contract explicitly authorizes separate changes; display bounded inputs, errors, matches, and no false commit button.

### Access and authentication

Account inventory, details, status and capability grant/revoke, account session revoke, current-user sessions, automation and compatibility credentials, device-consent handoff. Account scopes/capabilities are not interchangeable. Don't create a global all-pending-device requests list without verified endpoint and permissions; approval/denial belongs to Auth UI with exact user code, immutable snapshot, recent-auth step-up, expiry/denial/rate-limit handling. Do not duplicate magic link forms or token storage. Issue automation token only with supported scopes and purpose/expiration if required. One-time result never persisted; confirm revocation and refresh actual list. Notification preference and current-user inbox actions are separate from admin delivery controls. Admin UI is not listener playback, playlist editing, or server setup by assumption; deferred product features require explicit authorization and contract.

## Phases and implementation gates

| Phase | Scope | Exit condition |
|---|---|---|
| D0 — reconciliation | Repo baseline, pin contract, scope matrix, design mapping, CI | Current OpenAPI verified; blockers documented; deterministic fixture suite prepared |
| D1 — foundation | Theme, shell, nav, auth boundary, async states, common controls, global search, overview | Both themes render; responsive and keyboard checks; safe browser session integration |
| D2 — catalog | Track/Artist/Release browsing, detail, quality, review/locks, merge/split, artwork, transfer | Typed reads and guarded mutations verified with disposable data; no fake metadata/actions |
| D3 — operations | Inbound, ingest/normalize, jobs/SSE, controls/schedules, volumes/assets/move/quarantine | Real disposable stack, queue lifecycle, revision/conflict and cancellation semantics verified |
| D4 — admin/reporting | Reports, snapshots, providers, account/device/credential, notifications, legacy, system | Capability gates verified and secrets redacted; coverage and export semantics proven |
| D5 — qualification | All applicable routes, failure states, visual comparisons, accessibility, scale/performance, docs | Acceptance matrix passes or explicit external blockers; no production deploy/publish |

Finish each phase with evidence, tests, screenshots and update to readiness register. Integrate all applicable screens; never classify an unsupported endpoint as implemented by stubbing it. If design or contract requires product-owner decision, preserve mockup and document exact blocker, not a new unilateral API design. Do not alter upstream repository, production system or credentials without separate authorization. Do not commit, push, publish or deploy unless owner explicitly requests it.
