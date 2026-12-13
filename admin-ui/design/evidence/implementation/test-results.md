# Test and verification results

> **Historical run (2026-11-30/12-01).** These literal outputs were recorded against
> the `1.0.0`/`1.0.1` era (`2026.11.0-rc.0`). The current pin is OpenAPI `1.7.0`
> and application `2026.12.2` (`initial-release`, `not-published`); the counts below
> are historical, not current gate results.

Recorded against the working tree on 2026-11-30/12-01 (America/Chicago), Node
22.23.1, pinned API 1.0.0 commit `f77dba9…`, frontend base revision
`83ff2d3` plus the implementation working tree (dirty; not committed by the agent).

## Repository gate

```bash
npm run gate
```

Passes: Prettier check, ESLint (0 errors; fast-refresh warnings only), strict
TypeScript, contract drift gate, version consistency, secret scan, licence
allowlist, dependency/lockfile hygiene, Vitest, and the production build.
Contract output:

```text
contract:check: OK (1.0.0, 98abbf13982c…, 183 operations, 102 inventory operations, 214 schemas)
version:check: OK (2026.11.0-rc.0, API 1.0.0, rc-not-production-qualified)
```

## Unit and component tests

```bash
npm test
```

32 tests across formatters, status mapping (including unknown/terminal/cancel
requested), safe return paths, generated response validation (valid, missing
required, wrong type, additional field, no schema, supplemental session schema),
navigation matching and shared components (real table selection/keyboard, status
text, KPI nulls, forbidden/empty/stale/rate-limited async states).

## Browser acceptance (deterministic fixture)

```bash
npx playwright test
```

24 tests passed:

- keyboard global search, persisted appearance in both themes;
- mobile drawer navigation and no document overflow at 390 px;
- dark-theme route sweep with no page errors;
- empty, read-failure, forbidden, expired-session, not-found, conflict,
  validation, rate-limit and offline/stale states;
- real row selection and selected-row detail;
- job cancel (reason, server state, no optimistic terminal state);
- account disable typed-phrase confirmation;
- automation issue one-time secret and non-restorability after reload;
- schedule retire confirmation;
- axe (WCAG 2.0/2.1/2.2 A+AA) with zero serious/critical violations on six
  routes plus the overview in dark mode;
- system theme following OS light/dark changes and 200% zoom-equivalent reflow.

## Full axe sweep (both themes)

```bash
node tests/visual/axe-all.mjs
```

`design/evidence/implementation/accessibility-audit.json` records **122
route/theme combinations** and **0 serious/critical violations**. No page errors
were observed. Dialogs, tables, charts, form fields, status text, menus and the
mobile drawer were included where applicable.

## Disposable real-stack integration

```bash
bash tests/integration/run.sh
```

16 tests passed against the pinned API binary, a throwaway PostgreSQL cluster,
two temporary volumes and a synthetic object file. Verified:

- bootstrap cookie session, real capabilities, served OpenAPI SHA/version match;
- seeded catalog reads, selected-row enrichment and genres;
- account disable/enable, capability grant/revoke, server-enforced 403 and
  restoration;
- normalize enqueue, durable job read, live SSE connection;
- schedule create (past next-run), global run-due, soft retire;
- asset read, quarantine/release and a **completed real cross-volume move**
  (target volume and changed relative path re-read from the API);
- Track lock create/release, merge journal and split from that journal;
- Release classification revision update and review rejection resolution;
- notification test queued-or-rejected (never assumed delivered);
- automation credential issue/one-time secret/exact revoke;
- snapshot capture and server-confirmed correction dry run with apply disabled;
- anonymous redirect to the Auth UI handoff.

## Synthetic scale

```bash
MELODEE_SCALE=1 bash tests/integration/run.sh --grep "bounded catalog|global search|seeded count"
```

3 tests passed with **500,000 additional synthetic Tracks** (500,002 reported):
first page 50 rows / 5,360 bytes / 861 ms including boot; cursor page 5,363
bytes; 51 DOM rows; ≈33 MB JS heap; no full-catalog download; global search
bounded; catalog report returned 500,002. Details in `scale-evidence.md`.

## Deterministic visual sweep and responsive audit

```text
node tests/visual/sweep.mjs            # 60 route/action states
node tests/visual/audit-responsive.mjs # 12 routes × 5 viewports + dark
```

Final results: sweep **0 failing routes of 60**; a full overflow/page-error sweep
of all 61 states at 1440×1080, 768×1024 and 390×844 reports **0 failures across
183 checks**; the representative responsive audit also reports 0 FAIL across 12
routes × 5 viewports (plus dark-theme captures). A 720×540 CSS-pixel viewport
(200% zoom equivalent on a 1440×1080 display) has no document overflow and keeps
the mobile drawer usable.

## Screenshots

```bash
node tests/visual/capture.mjs
```

148 screenshots: 62 light, 62 dark at 1440×1080 and 24 responsive captures; the
credential-issued one-time state is captured through a real fixture issue flow
(synthetic secret only). The manifest records route, theme, viewport, file,
fixture mode, frontend revision/dirty state and the pinned API commit/hash.

## Failed or skipped checks

- `npm run test:e2e` requires a local Chromium install; it is not part of
  `npm run gate` so the ordinary gate has no browser dependency.
- Scale tests skip unless `MELODEE_SCALE=1`; the seeded result above is the
  recorded run.
- No production deployment, publication, live provider, server restart, NAS or
  real-media qualification was attempted or authorized.
- Independent security review remains an external release gate.
