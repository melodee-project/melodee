# Changelog

## Unreleased — independent-review remediation (branch `work/audit-remediation-102`)

- Address the consolidated 102-action audit (35 SEC, 29 DATA, 38 PROD; 138
  retained constituent records) on a dedicated branch. Nothing is merged,
  pushed, tagged, published or deployed.
- Authentication/authorization: purpose-bound one-time tokens, least-privilege
  automation delegation, independent authentication freshness, truthful session
  inventory, atomic last-administrator protection, anonymous admission budgets,
  device approval binding, JWKS caching, private artwork authorization, contact
  retirement, operator mail diagnostics, and a real-stack qualification of every
  supported sign-in method.
- Canonical domain: merge/split preserves all listener state, exact-byte reuse is
  separated from semantic Track identity, canonical editing honours editorial
  locks and revisions, and ingestion/job workers gain real scheduling, bounded
  concurrency, cancellation/fencing, subprocess containment and truthful
  attempt/effect reporting.
- Product: account invitation provisioning, canonical metadata editing, cold
  Artist/Track/Release detail, full-catalog filtering/sorting, search
  continuation, asset/merge/artwork inspection, share management and recipient
  playback, accessibility fixes, and real-browser boundary journeys.
- Operations: digest-pinned build inputs and provenance, hardened containers and
  edge headers, dependency advisory gates, first-run/storage setup, verified
  backup and restore into a fresh project, schema-aware upgrade/recovery,
  migration-lock measurements and reconciled runbooks.
- Performance: random selection 550K p95 9,984 ms → 148 ms; search p95 309 ms →
  1.9 ms; ingestion report repeat reads 2.4 s → 33 ms, with chart, export,
  authentication-overhead and sustained-mix measurements.
- Remaining limits are recorded honestly in the private execution register:
  published immutable images, off-host restore, production-topology/NAS
  qualification, prior-candidate upgrade, physical authenticators/live identity
  providers, accessibility AT session, and GitHub private vulnerability
  reporting (currently disabled at the repository level).


## 1.0.0 — consolidated repository baseline

- Consolidate the API, Admin UI, Auth UI and CLI sources into this repository
  under `api/`, `admin-ui/`, `auth-ui/` and `cli/`; reset Git history to one
  initial commit and tag `v1.0.0` as an engineering baseline only.
- Preserve component versions and wire behaviour: API `1.0.1`, Admin UI and Auth
  UI `2026.11.0-rc.0`, CLI `2026.11.0-rc.1`. Root `VERSION` is `1.0.0`.
- Make `api/openapi/v1/openapi.json` the single authoritative contract artifact;
  add `scripts/contracts.py` to re-vendor and drift-check the byte-identical
  consumer copies, and `scripts/versions.py` for product/component consistency.
- Build the development stack from repository-local component directories with a
  configurable project namespace, image prefix and ports; no sibling checkout.
- Replace the per-repository CI with root workflows (distribution, api, admin-ui,
  auth-ui, cli, website, release verification) and consolidate Dependabot.
- Namespace release tags: product `v<SemVer>`, components
  `<component>-v<version>`; a product tag verifies the baseline and publishes
  nothing.
- Import website component documentation and the OpenAPI artifact from this
  repository with content digests instead of external commits.
- Root `make check` / `make check-ci` run distribution checks and every component
  gate. The independent-review remediation backlog remains open.
- Website: add the reviewed `websocket-driver@0.8.3` override so newly published
  advisories in the `sockjs`/`webpack-dev-server` chain no longer fail the
  mandatory audit gate; document it in `website/DEPENDENCY-SECURITY.md` with a
  real WebSocket handshake regression test.

## Unreleased — website publication preparation

- Preserve the original C#/.NET `melodee-net` documentation as a reviewed static
  archive under `/legacy/`, with a 128-decision URL inventory, 62 HTML redirects,
  copied historical assets, 7 documented exceptions and per-file provenance.
- Import 41 user-facing component documentation pages from six exact component
  revisions with source/output hashes and a manifest-derived sidebar; exclude
  internal design/evidence material.
- Import the pinned OpenAPI 1.0.1 artifact and publish a rendered 183-operation
  reference generated from it.
- Add official favicon variants, social metadata checks, local/preview/canonical
  build qualification, canonical sitemap/robots checks and legacy archive browser
  coverage. Document component compatibility gaps instead of asserting support.
- The GitHub Actions website workflow passed all 18 prechecks and deployed the
  noindex project preview at `https://melodee-project.github.io/melodee/`;
  read-only live verification passed. No component image, distribution release,
  canonical DNS record, custom domain or legacy Pages setting was changed. The
  separate distribution-prechecks workflow exposed an nginx test-harness
  permission bug; the harness is fixed and validated as a non-root Ubuntu 24.04
  user, and awaits a new CI run.

## 0.1.0-dev.1 — distribution hardening

- Split lifecycle diagnostics from the qualification gate: `status`, `stop`,
  `smoke` and `db-backup` no longer require a qualified lock, pins, TLS files or
  readable storage.
- Add `install --resume`, label-based project resource detection and a warning
  when another Compose project owns a Melodee database volume.
- Add reproducible static checks (Markdown links, real `nginx -t` for both
  templates) and a real-nginx edge routing test with synthetic upstreams.
- Harden the edge: streaming-only buffering include, vendored Auth UI security
  headers, provisional 16 MiB `/api/` request bound, gzip, `init: true`, a
  `curl`/`wget` API healthcheck fallback and a least-privilege `schema-check`.
- Add safety, lock, drift, install, stop and route-table tests; add ruff and
  shellcheck configuration and a Python 3.11/3.13 CI matrix with nginx.
- Add licensing scope notice, logo in the README, graphics provenance notes and
  refreshed status/evidence records. No image was published or qualified.
- Website: remediate all npm advisories to zero with three documented transitive
  overrides, commit the Playwright browser gate, add `npm run prechecks`
  (audit, licensing, secrets, lock integrity, builds, links, browser/visual),
  harden the Pages workflow and add Dependabot grouping.

## 0.1.0-dev.0 — initial development starter

- Establish the official multi-component Melodee distribution repository.
- Add pinned-image lock scaffold, Compose topology, candidate TLS routing and
  bundled CLI launcher, private local configuration, installation/schema guard,
  database-only backup and smoke helpers.
- Add operator documentation, design records, release gates and starter checks.
- No container images published or system deployment qualified. See status.
