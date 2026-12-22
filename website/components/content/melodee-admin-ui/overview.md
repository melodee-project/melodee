---
title: "melodee-admin-ui"
sidebar_label: "Overview"
slug: "/melodee-admin-ui/overview/"
custom_edit_url: null
---

<div class="component-provenance" data-component="melodee-admin-ui" data-source-path="admin-ui">
<strong>Imported component documentation.</strong> Source: <a href="https://github.com/melodee-project/melodee/tree/main/admin-ui">melodee-project/melodee</a> under <code>admin-ui/</code>. No source commit is pinned; the exact imported content is recorded by SHA-256 in the component manifest. Version <code>2026.12.10</code>. License MIT. Status: release candidate 2026.12.10; container image published to GHCR with a pinned digest; not independently production-qualified or security-reviewed. This is the component's documentation, not proof of a distribution release or production qualification.
</div>

Melodee Operations administration application. It is a separately built and
deployed browser client for the authoritative `melodee-api`; interactive sign-in,
device consent and recent-auth step-up belong to the separately served
`melodee-auth-ui`.

**Release status:** initial release `2026.12.10`; the published image baseline
is the released **v1.16.0** contract (`a22bf649e500…`, 911,768 bytes). The current
unreleased artwork candidate vendored for this branch is `aeecdab2650a…`
(1,000,641 bytes; see Contract pin below). No independent application git
tag is published; the `2026.12.10` image is published to GHCR and pinned by
immutable digest in the distribution lock. Not
production qualified or
independently security-reviewed. Read
[Readiness](#readiness-and-known-blockers) before making availability claims.

Design authority: Melodee Operations design system **1.0.0**, a historical design
baseline retained unchanged under [`design/design-kit`](https://github.com/melodee-project/melodee/blob/main/admin-ui/design/design-kit). The
application ports the approved tokens and component family; it does not embed
preview screenshots or serve the preview gallery as product UI.

## Stack

- TypeScript 5.9, React 19, Vite 7, React Router v7 and Mantine 8.
- Generated OpenAPI types plus a generated runtime response validator derived
  from the pinned artifact. Unknown response fields are tolerated; missing
  required fields and wrong types fail closed.
- Same-origin API calls with the API-owned HttpOnly cookie and CSRF header. No
  bearer token is stored or exposed to JavaScript.
- Vitest/Testing Library for deterministic unit and component tests; Playwright
  for browser acceptance; a test-only mock API for visual/state coverage; a
  disposable real stack is used for integration qualification.

## Quick start

```bash
npm ci
npm run dev            # http://localhost:5173/admin/
```

The development server proxies `/api` and `/healthz` to
`VITE_API_PROXY` (default `http://127.0.0.1:8080`). Production is served under
`/admin/` on the same origin as the API and Auth UI by the reverse proxy.

For screenshots and state coverage without a live API:

```bash
# terminal 1: deterministic test-only fixture API
node tests/fixtures/mock-api.mjs        # 127.0.0.1:8080

# terminal 2
npm run dev
```

Test-only scenario cookies (set through `/__test/scenario?name=…`) are
`ready`, `empty`, `forbidden`, `error`, `expired`, `conflict` and `slow`.
`/__test/session?state=anon` simulates an expired browser session. These routes
exist only in the fixture server, never in the application.

## Commands

| Command                                         | Purpose                                                                                                 |
| ----------------------------------------------- | ------------------------------------------------------------------------------------------------------- |
| `npm run dev`                                   | Vite development server at `/admin/`                                                                    |
| `npm run build`                                 | Production build                                                                                        |
| `npm run typecheck`                             | Strict TypeScript (application and node configs)                                                        |
| `npm run lint`                                  | ESLint                                                                                                  |
| `npm run format` / `format:check`               | Prettier                                                                                                |
| `npm test`                                      | Vitest unit/component suite                                                                             |
| `npm run contract:generate`                     | Regenerate `src/api/schema.d.ts`                                                                        |
| `npm run contract:check`                        | Artifact SHA/version/surface, referenced operations, stale generated types                              |
| `node scripts/generate-response-validators.mjs` | Regenerate runtime validators                                                                           |
| `node scripts/generate-contract-matrix.mjs`     | Refresh route/operation/capability evidence                                                             |
| `npm run secrets:check`                         | Secret scan                                                                                             |
| `npm run licenses:check` / `deps:check`         | Runtime licence allowlist and lockfile hygiene                                                          |
| `npm run version:check`                         | Version/provenance consistency                                                                          |
| `npm run gate`                                  | Complete local gate (format, lint, typecheck, contract, version, secrets, licences, deps, tests, build) |
| `npm run prechecks`                             | **Pre-commit gate**: repository, design, hygiene, static, build, unit, audit and browser checks         |
| `npm run prechecks:fast`                        | Quick static iteration subset; not the pre-commit gate                                                  |
| `npm run test:e2e`                              | Playwright browser acceptance (after installing browsers)                                               |

## Repository layout

```
src/
  app/              boot, providers, router, shell, navigation, appearance
  api/              generated schema/types, typed transport, validators, endpoints
  design-system/    tokens bridge, shared components, async boundaries, dialogs
  features/         overview, search, catalog, corrections, quality, ingest, jobs,
                    storage, reports, access, devices, integrations, notifications,
                    legacy, system, settings, auth
  shared/           formatters, status semantics, hooks, safe continuation, downloads
  styles/           approved tokens.css and operations.css + additive app layer
  test/             test render helper and jsdom setup
contracts/          pinned OpenAPI artifact, provenance, supplemental response schemas
design/             design kit, implementation decisions and acceptance evidence
docs/               operator, authentication, security, development and deployment docs
scripts/            contract/validator/matrix generation and repository gates
tests/              deterministic fixture API, visual scripts, disposable integration
```

## Pre-commit quality gate

Run [`scripts/do-prechecks.py`](https://github.com/melodee-project/melodee/blob/main/admin-ui/scripts/do-prechecks.py) before every commit. It
runs the existing npm gates plus repository/design-input integrity, generated
evidence freshness, source-level security rules, brand integrity, Python syntax,
runtime dependency advisories and the Playwright suite, and reports one verdict.

```bash
npm run prechecks            # full gate (installs no tools, writes no tracked files)
npm run prechecks:fast       # quick static loop while editing
npm run prechecks:report     # JSON verdict at .prechecks-report.json
```

Optional qualification suites are explicit:

```bash
python3 scripts/do-prechecks.py --with-integration
python3 scripts/do-prechecks.py --with-scale
python3 scripts/do-prechecks.py --with-visual   # requires mock API + Vite running
```

To run it automatically on commit, opt in once:

```bash
git config core.hooksPath .githooks
```

The hook is `.githooks/pre-commit`. A skipped check is reported as a coverage gap
and never counted as a pass. `--fast` and `--only` verdicts are deliberately
labelled as non-completion runs. The gate needs Node per `package.json` engines,
Python 3.11+, and Chromium (`npx playwright install chromium`) for the browser
suite; `--allow-missing-tools` records a missing browser as a gap instead.

## Contract pin and drift gate

`contracts/openapi/v1/openapi.json` is vendored verbatim from the authoritative
API artifact at contract `1.16.0` (SHA-256
`aeecdab2650ab1672c5cc7f73f340b6e49ae7a06e6456e46db0b040d93b9440a`, 1,000,641
bytes; 267 paths, 328 operations, 444 schemas, 159 administrative operations).
`contracts/openapi/PROVENANCE.json` records the digest, size, version and
surface. Re-vendor with `cp ../api/openapi/v1/openapi.json
contracts/openapi/v1/openapi.json`, then regenerate types, validators and the
matrix. The gate fails on artifact drift, missing or changed inventory
operations, a stale generated type file, version mismatch or a claimed
publication/production state.

The design kit's recorded OpenAPI `1.0.0` (git blob
`83f7ea2bbf113a10ab1d6c9bba334416aaed7017`) is a historical baseline, not the
current contract. `1.6.2`/`1.8.0` were internal development revisions. The full
reconciliation is in
[`design/evidence/implementation/contract-gaps.md`](https://github.com/melodee-project/melodee/blob/main/admin-ui/design/evidence/implementation/contract-gaps.md).

## Security boundaries

- A single application-level boundary sits above the entire administration
  layout. Anonymous visitors are replaced by the dedicated Auth UI immediately;
  the shell, navigation and page data never render before session validation and
  administrative authorization.
- Browser authentication is an API-owned HttpOnly cookie with same-origin
  CSRF/origin enforcement. The application never stores a bearer token.
- `403` is a permission state, `401` a session expiry, `404` a missing record.
  A `403` does not trigger a login loop; an authenticated non-administrator sees
  a standalone Access restricted page.
- Post-sign-in continuation is a validated `/admin/…` path with functional query
  state only. Tracking parameters and non-allowlisted destinations are removed.
- One-time automation/compatibility secrets are shown once, held in component
  memory, removed from history state immediately and never written to storage,
  URLs, logs or analytics.
- Each request path is constrained to `/api/…` (and `/healthz`); fetched artwork
  derivatives are content-type checked.
- The API mount path is deliberately not displayed. Relative asset paths are
  displayed only as returned by the server.
- No filesystem access, binary database payload, arbitrary upload path, direct
  file delete or worker control is implemented. The bounded, read-only File
  Inspector upload is the only route that sends selected file content to the API
  (ADR-0099).
- Inbound review diagnostics are read-only and require both `admin_storage` and
  `admin_catalog`; no resolve/reject action is offered.

See [`docs/security.md`](https://github.com/melodee-project/melodee/blob/main/admin-ui/docs/security.md), [`docs/authentication.md`](/components/melodee-admin-ui/authentication/)
and [`docs/operations.md`](/components/melodee-admin-ui/operations/).

## Screens and evidence

The design kit contains **64 visual references**: 62 route/action-state views and
two design-only boards, retained as the historical `1.0.0` baseline plus the File
Inspector. The implementation inventory has **77 entries** (75 product/action views
plus the two design-only boards). The **14 post-baseline screens** are the five
DP-06/DP-07 Dynamic Playlist screens, Now Playing, the account profile, the Artist
merge action, Artist merges, the two missing-artwork reports, Doctor,
Configuration and the File Inspector. The File Inspector has component tests and
rendered mockups; the others retain their prior verification notes: dedicated
component tests cover the merge, diagnostics and missing-artwork screens, while
Now Playing and the account profile have no dedicated test. Visual capture for the
other 13 remains pending.
The implementation covers every applicable product route; design-only boards are
mapped to the shared components/state patterns rather than served as routes.
Coverage, contract constraints and disabled states are recorded in:

- [`design/evidence/implementation/route-operation-capability.md`](https://github.com/melodee-project/melodee/blob/main/admin-ui/design/evidence/implementation/route-operation-capability.md)
- [`design/evidence/implementation/operation-contracts.json`](https://github.com/melodee-project/melodee/blob/main/admin-ui/design/evidence/implementation/operation-contracts.json)
- [`design/evidence/implementation/screen-coverage.md`](https://github.com/melodee-project/melodee/blob/main/admin-ui/design/evidence/implementation/screen-coverage.md)
- [`design/evidence/implementation/readiness-audit.md`](https://github.com/melodee-project/melodee/blob/main/admin-ui/design/evidence/implementation/readiness-audit.md)

## Readiness and known blockers

Implemented and independently exercisable with the deterministic fixture and
test suite: shell/theme/responsive behaviour, catalog browse/detail, the Track
metadata/tag editor, editorial locks/merge/split with the saved Track merge
journal, the audited one-way Artist merge and merge history, corrections
review/bulk delete/transfer, ingest enqueue, inbound browse and read-only inbound
review diagnostics (dedicated component tests), jobs/SSE/controls/schedules,
storage volumes/assets/move/quarantine, reports
(including completeness, missing artwork and Now Playing) and snapshots,
accounts/capability grants/invitations/profile/avatar/sessions, automation and
compatibility credentials, provider circuits, notifications, legacy preview,
System Status, Doctor and read-only Configuration.

Externally blocked or intentionally gated (see the contract-gaps document for
exact evidence):

- A production deployment, publication and independent security review are not
  authorized/performed here.
- Real-corpus, NAS/NFS, live provider, SMTP/Telegram and physical-authenticator
  qualification remain outside the disposable synthetic scope.

Correction import apply, artwork prune/cache prune and bounded quality
reassessment are implemented against the 1.7.0 contract; they are no longer
disabled placeholders.

The Artist, asset, Track merge-journal, owner-artwork and account-invitation reads
and the `admin_providers` gating mismatch are resolved in 1.7.0; no current
blocker depends on them.

Outcome classification for the authorized scope:
**PARTIALLY COMPLETE — EXTERNAL BLOCKERS**.
