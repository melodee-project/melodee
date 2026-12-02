# Local development installation — qualification 2026-12-01

> **Historical record (pre-consolidation).** This evidence describes the
> multi-repository layout that was replaced on 2026-12-01 by the consolidated
> `melodee-project/melodee` repository. Paths such as `../melodee-api/` now map to
> `api/`, `admin-ui/`, `auth-ui/` and `cli/` in this repository. It is retained as
> engineering evidence, not as current instructions.


A complete, persistent local Melodee installation built from the sibling source
repositories, exercised end to end against real PostgreSQL, the real API, nginx,
the Admin UI, the Auth UI, the bundled CLI, Mailpit and a filesystem Storage
Volume.

Outcome: **working**. `./scripts/dev verify` reports **39/39 checks passed**.
Nothing was committed, pushed, tagged or published.

## Environment and pinned identities

Captured by `dev/build-manifest.json` (copied here):

| Component | Repository revision | Version | OpenAPI SHA-256 |
| --- | --- | --- | --- |
| API | `melodee-api` `0267c4582070…` | 1.0.1 | `9241a9ab0606…` |
| Admin UI | `melodee-admin-ui` `e0ed63ec61a0…` | 2026.11.0-rc.0 | `9241a9ab0606…` |
| Auth UI | `melodee-auth-ui` `0bf9bd046976…` | 2026.11.0-rc.0 | `9241a9ab0606…` |
| CLI | `melodee-cli` `824e49fddb4d…` | 2026.11.0-rc.1 | `9241a9ab0606…` |

First-party image IDs: API `sha256:85aac01e…`, Admin UI `sha256:7e4ad12a…`,
Auth UI `sha256:8e4c594c…`, CLI `sha256:f35562bf…`.

Third-party images are pulled by immutable digest: PostgreSQL
`17.6-bookworm@sha256:f3bd19c6…`, nginx `1.29.2-alpine@sha256:61e01287…`, Mailpit
`v1.27.8@sha256:6abc8e63…`. No published Melodee image is used.

Local identities are recorded in `dev/build-manifest.json` and are deliberately
separate from `versions.lock.json`, which remains a release lock.

## Topology

`compose.dev.yaml`, project `melodee-dev`: PostgreSQL (internal), one-shot
migration service, API, Auth UI, Admin UI, Mailpit and an nginx edge bound to
`127.0.0.1:8443`. The edge is the single HTTPS origin; the UI and API speak HTTP
only on the internal `front`/`database` networks. The CLI runs on demand in host
network mode so it reaches the loopback-only edge.

TLS uses a private CA created by `./scripts/dev configure`; the CA is installed
in the user NSS store for Chromium and mounted into the CLI (`MELODEE_CA_FILE`).
Certificate validation is never disabled.

## Checks

`verification-output.txt` contains the full run. Summary:

| Area | Result |
| --- | --- |
| Edge, liveness, readiness (database + storage) | PASS |
| Served OpenAPI is 1.0.1 and byte-identical to the pinned artifact | PASS |
| Admin UI and Auth UI documents and hashed assets | PASS |
| Unauthenticated API access refused | PASS |
| Bootstrap challenge completed in Chromium | PASS |
| Contact added, verification mail delivered to Mailpit, link verified | PASS |
| Passkey enrolled with a virtual authenticator | PASS |
| Admin UI loads with the session and reaches the API | PASS |
| Admin UI mobile layout (390 px, no horizontal overflow) | PASS |
| Scoped automation token issued for the CLI | PASS |
| Disposable passkey removed through the Auth UI (not the last path) | PASS |
| Magic-link sign-in delivered through Mailpit and continued to `/admin/` | PASS |
| CLI authenticates, negotiates the contract, reads the volume | PASS |
| Two albums ingested; 6 tracks, 3 artists, 2 releases in the catalog | PASS |
| Catalog search | PASS |
| Artwork upload and derivative retrieval | PASS |
| Audio streaming with an HTTP byte range (`206`, 1024 bytes) | PASS |
| Repeat ingestion of byte-identical files adds no duplicates | PASS |
| CLI search reads the ingested catalog | PASS |
| Mailpit reachable | PASS |
| Ordinary `stop`/`start` restores readiness, catalog and streaming | PASS |
| No browser console errors, no same-origin 4xx/5xx | PASS |

Screenshots: `admin-dashboard.png`, `auth-passkeys.png`.

## Defects found and fixed in the authoritative repositories

These were real integration blockers, not distribution workarounds:

- **melodee-api** — there was no supported way to register the first Storage
  Volume (only ad-hoc SQL plus a marker file), so `/readyz` could never become
  ready and passkey enrollment could never work. Added
  `melodee-api storage init --name … --mount …` (`src/storage_cli.rs`), idempotent,
  marker-aware and refusing to invent a missing mount or a second identity.
- **melodee-api** — plaintext SMTP was restricted to loopback, so the documented
  Mailpit development relay was rejected at startup. Added an explicit,
  exact-match `MELODEE_SMTP_ALLOW_PLAINTEXT_HOST` opt-in with unit tests; the
  loopback default and TLS requirements are unchanged.
- **melodee-cli** — TLS trust was bundled Mozilla roots only, so no private CA
  could be used without disabling validation. Added `--ca-file` /
  `MELODEE_CA_FILE`, which adds roots and keeps verification on.
- **melodee-admin-ui** — no container packaging at all. Added a multi-stage
  Dockerfile plus nginx template for `/admin/` with SPA fallback, immutable
  hashed assets, `no-store` documents and a restrictive CSP.
- **melodee-admin-ui** — the production bundle crashed on first paint
  (`useLayoutEffect` of undefined) because hand-written `manualChunks` split
  React from its consumers. Removed the manual chunk graph.
- **melodee-admin-ui** — the inline theme-bootstrap script violated the
  documented `script-src 'self'` CSP. Moved it to `public/theme-init.js`.
- **melodee-cli** — no container packaging. Added a two-stage image with a
  non-root user and a workspace home for configuration.
- **melodee-admin-ui / melodee-auth-ui / melodee-cli** — adopted API contract
  1.0.1 (vendored artifact, provenance, generated types, pinned version/hash,
  `share` cursor type) so the same stack negotiates one exact contract.
- **melodee-auth-ui / melodee-admin-ui** — post-sign-in continuation to the Admin
  UI was unsupported. The Auth UI now accepts allowlisted same-origin `/admin/`
  paths and the Admin UI links back with the requested screen.

## Qualification gates run

| Repository | Command | Result |
| --- | --- | --- |
| melodee | `python3 scripts/do-prechecks.py --require-compose` | PASS |
| melodee-api | `cargo test --locked --lib` | PASS, 121 tests |
| melodee-admin-ui | `npm run gate` | PASS |
| melodee-auth-ui | `npm run gate` | PASS |
| melodee-cli | `cargo test --locked`, `check-openapi.py`, `clippy -D warnings`, `cargo fmt --check` | PASS |

## Limitations

Development topology only: single host, synthetic media, Mailpit, no
multi-architecture images, no production hardening, no upgrade/backup
qualification, no release publication. `dev/build-manifest.json` is not a
release lock. The operator still owns the first administrator account; the
verification contact `dev-verify@melodee.localhost` is a synthetic dev address
readable through Mailpit.
