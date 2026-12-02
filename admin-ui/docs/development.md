# Development and testing

## Toolchain

- Node `>=22.23.1 <23`, npm `>=10.9.8 <11`.
- The lockfile is committed and the dependency gate rejects non-registry specs,
  duplicate React copies and install scripts in runtime dependencies.
- The browser matrix used for acceptance: Chromium via Playwright 1.65.1.

```bash
npm ci
npm run dev        # http://localhost:5173/admin/
```

`VITE_API_PROXY` (default `http://127.0.0.1:8080`) controls the development
proxy for `/api` and `/healthz`. The production bundle never contains a
cross-origin API URL.

## Deterministic fixture API

`tests/fixtures/mock-api.mjs` is a test-only server mirroring the pinned success
shapes. It is never bundled or deployed. It serves the vendored OpenAPI document,
so the System Status hash comparison can be exercised.

```bash
node tests/fixtures/mock-api.mjs       # 127.0.0.1:8080
```

Scenarios are set with test-only cookies:

```bash
curl -c /tmp/cookies 'http://127.0.0.1:8080/__test/scenario?name=empty&redirect=/admin/'
```

| Scenario            | Behaviour                                                     |
| ------------------- | ------------------------------------------------------------- |
| `ready`             | Normal deterministic data                                     |
| `empty`             | Empty lists and zeroed reports                                |
| `forbidden`         | 403 for administrative reads (catalog reads remain available) |
| `error`             | 500 for non-public reads                                      |
| `expired`           | 401 for protected reads; refresh also 401                     |
| `conflict`          | 409 for every mutation                                        |
| `slow`              | Delayed reads (loading-state visual check)                    |
| `mock_session=anon` | Unauthenticated caller (`/__test/session?state=anon`)         |

Mutations require the `X-CSRF-Token` header matching the fixture cookie, so the
real browser transport and CSRF path are exercised.

## Gates and commands

```bash
npm run format:check
npm run lint
npm run typecheck
npm run contract:check
npm run version:check
npm run secrets:check
npm run licenses:check
npm run deps:check
npm test
npm run build
npm run gate                # all of the above in order
```

For the complete pre-commit gate use:

```bash
python3 scripts/do-prechecks.py
```

It runs every command above, plus generated-evidence freshness
(`--check` modes of both generators), design-input and test-inventory
integrity, Markdown link checking, repository/binary hygiene, source-level
security rules, brand integrity, Python syntax, `npm audit` runtime advisories
and the Playwright suite. `--fast` is only a static iteration subset; `--json`
and `--report` produce machine-readable evidence. Optional `--with-integration`,
`--with-scale` and `--with-visual` runs are explicit because they need
disposable services or a running dev server. A skipped check is a coverage gap,
not a pass.

Install the optional pre-commit hook once with
`git config core.hooksPath .githooks`; the hook calls the gate in `--ci` mode.

`contract:check` verifies the artifact SHA-256/version/surface, all operations
referenced by `design/design-kit/design/screen-inventory.json`, the required
schemas, and that `src/api/schema.d.ts` is current. Regenerate after an
intentional upstream pin:

```bash
npm run contract:generate
node scripts/generate-response-validators.mjs
node scripts/generate-contract-matrix.mjs
```

Runtime validators come from
`scripts/generate-response-validators.mjs` plus
`contracts/supplemental-responses.json` (documented server-derived schemas).
Do not edit generated files by hand.

## Browser and visual checks

```bash
npx playwright install chromium
node tests/visual/sweep.mjs            # every route: runtime/console/HTTP state
node tests/visual/audit-responsive.mjs # 1440/1280/1024/768/390 + dark theme
```

These scripts expect the mock API and Vite dev server to be running. They are
development evidence helpers; the automated acceptance suite is
`npm run test:e2e`. Screenshots are captured into the evidence manifest for
release review.

## Unit/component tests

- Utilities: formatting, status mapping, return-path sanitization, contract
  validators, navigation matching.
- Components: real table semantics and keyboard selection, status text,
  async states, stale/error/forbidden states, KPI null behaviour, dialogs.
- Route tests use `src/test/render.tsx` with Mantine + MemoryRouter + Toast.

Add a deterministic test for every new formatter, state boundary or mutation
outcome. Do not snapshot screenshots as a substitute for accessibility or
behaviour assertions.

## Disposable real-stack integration

The browser acceptance suite can run against the actual `melodee-api` with a
disposable PostgreSQL cluster and a temporary storage volume. It must not use
production media, NAS, or real credentials. See
[`tests/integration/README.md`](../tests/integration/README.md) for the exact
bootstrap, seeding, cookie-session and teardown procedure and the recorded
qualification result.

An integration failure is not fixed by weakening the UI gate. Record the exact
operation and payload, keep the affected action disabled, and route the contract
fix upstream.

## Dependency discipline

The application uses React, React Router, Mantine, Tabler icons and Zod only.
Do not introduce a second router, styling framework, charting library or
state-management framework without a reviewed need. Prefer semantic HTML,
existing design-system components and generated API types.
