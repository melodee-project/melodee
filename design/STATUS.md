# Status — remediation branch and 1.0.0 baseline

**Outcome: local, disposable qualification of the remediation branch. Nothing is
published or production-qualified.** The distribution lock remains `starter` and
every image pin in `versions.lock.json` is still `null`.

No image was pushed to a registry, tagged as a release or qualified for a clean
end-user host. No owner media, NAS, credentials or production data was accessed:
the evidence below uses synthetic media in unique disposable Compose projects,
networks, volumes and ports. The consolidated 1.0.0 baseline sections further
down remain historical and describe source-only checks; they are not release
qualification.

## Remediation branch qualification (2026-12-02)

**Identified assembled candidate:** `audit-final-3`, built with
`python3 scripts/qualification.py prepare --run audit-final-3 --require-clean`
from source revision `32d28aefc1ed19adde7a2203cddb92e34e79aa26`. All four
component snapshots are `dirty=false`; image IDs are api
`sha256:c93ccd22f6e3b3a696c9f2fc0c380c76a928152038367a1e1d28727df58c0114`,
admin-ui `sha256:e70f5c033c0da825bd13cd472310e99e6a988fe44d8ce0b3d2cd93c38cf3df35`,
auth-ui `sha256:0da9ec04bf5dc566193f2266861304440dbf8bec61ad95a0a78eb3803a5f7b47`,
cli `sha256:74fd9b3f9f3a3c53563635d0f56d8bfa8d01a76baa24a52f9ea140f145bf3a91`.
The images are local only (`releaseCandidate=true`, `published=false`).
First-run/product verification passed 39/39, the real-browser auth boundary
100/100, browser boundaries 27/27 and the accessibility audit 27/27 on this
candidate. It remains running at `https://audit-final-3.localhost:18445`
(Mailpit `http://127.0.0.1:18027`, CA `dev/qualification/audit-final-3/secrets/ca/dev-ca.crt`)
for owner inspection; stop/remove it with
`python3 scripts/qualification.py teardown --run audit-final-3`.


Branch `work/audit-remediation-102`; the first candidate was built from
`d3feca6` and the remaining fixes were verified on rebuilt development images of
the same disposable stack. The four first-party images were built from immutable
copied source snapshots, recorded by image ID, source revision/dirty flag and
snapshot SHA-256, and deployed by image ID. Full literal results, commands,
sizes and limits: [`evidence/qualification/`](evidence/qualification/README.md).

| Capability | State | Evidence / limit |
| --- | --- | --- |
| Immutable local candidate build and identity verification | **Verified locally** (4/4 image IDs and labels match; `candidate.py verify` PASS) | Dirty-source local candidate (`releaseCandidate=false`); not published, not a release candidate. Reproduce clean with `--require-clean`. |
| First-run storage registration, permissions and first-admin setup | **Verified locally on the disposable dev topology; production-topology install blocked by unpublished images** | Empty PostgreSQL 17 + empty storage → migrate → idempotent `storage init` → readiness → bootstrap → browser. `install` runs a non-root container-identity write probe, registers `/media/library`, restarts and waits for `/readyz`; mismatched marker is refused. Production `compose.yaml` renders and its `melodee_app` role applied the full schema, but a full production-topology install from published digests was not run (D-01). |
| Supported provider configuration reaches the API | **Verified locally** | Artwork allowlist and browser return URL observed in the running API container; malformed/forbidden values fail closed in tests. Telegram/SMTP delivery is configured but not qualified against real providers. |
| Whole-system backup + restore into a fresh environment | **Verified locally on the final candidate; off-host transfer external** | 21-artifact complete recovery point (DB, API identity volume, library/artwork/protected objects, marker, config/TLS, checksums); restore into a new project/containers/volumes/PG instance on `audit-final-3`; 3 Artists/2 Releases/6 Tracks, favorite, rating, playlist entry, listening event, storage marker, media/artwork hashes and ranged playback matched; corrupt/incomplete points refused before target creation. Small synthetic library; independent copy was same-host, so off-host retrievability remains operator qualification. |
| Qualified upgrade and schema-aware recovery | **Verified locally with a stated limitation** | `migrate --check` rejects a newer applied version and an edited migration; an interrupted index migration (SIGKILL at a forced lock wait, 1.16 s) rolled back with no ledger row/partial index and resumed cleanly. No published prior candidate exists, so the pending-migration path re-applied embedded `0057`; not a previous-to-next release upgrade. |
| Large-table migration locking/interruption | **Verified locally at a stated synthetic size** | 200,002 `listening_event` rows; index migration 2.58 s; DB 120 MB → 140 MB; forced lock wait and interruption recovery observed on disposable PostgreSQL 17.6. Not a production-scale estimate. |
| Performance and resource efficiency | **Measured at 40K/150K/550K synthetic scale** | Random song selection 550K p95 9,984 ms → 148 ms; native search p95 309 ms → 1.9 ms; ingestion-report repeat reads 2.4 s → 33 ms with source-change invalidation; chart/export/auth-overhead budgets recorded; 300-cycle mixed load + restart with 0 errors. Real-media library, NAS, cgroup/swap and 24-hour endurance remain unqualified. See [`performance remediation evidence`](../api/design/evidence/implementation/performance-remediation-2026-12-02.md). |
| PostgreSQL extension privileges | **Verified locally** | Only `pg_trgm` is required; PostgreSQL 17 trusts it, and a non-superuser database owner applied the full schema. A role without schema CREATE fails closed before tables are created. External/managed PostgreSQL is unsupported. |
| Browser product journeys | **Verified locally on the disposable stack** | `dev_verify.py` 39/39 (bootstrap, magic link, passkey, Admin UI, CLI, ingest, catalog, artwork, ranged streaming, restart persistence); `dev_auth_boundary.mjs` 100/100 real-browser boundary checks; `dev_browser_boundaries.mjs` 27/27 (anonymous account/device routes, constrained-network login, cold Artist/Track/Release/asset/merge/artwork links, inbound browsing and enqueue, recipient share playback, cross-tab logout/Back, storage-failure diagnostics). |
| Accessibility of protected workflows | **Automated pass verified locally; human AT session remains external** | `scripts/a11y_audit.mjs`: 27/27 checks, zero serious/critical axe results across anonymous login and authenticated Admin routes, visible focus on every sampled tab stop, protected-dialog focus entry/Escape/restore, 320 CSS px and 200% zoom reflow, both themes. A real screen-reader session (Orca) and high-contrast OS settings were not run because no isolated AT/speech desktop harness is available. |
| Private security-reporting route | **Blocked on owner action** | GitHub Private Vulnerability Reporting is disabled (`{"enabled":false}`); enabling it is a GitHub settings change this branch must not make. `SECURITY.md` states the disabled state and the exact enable/verify command. |
| Documentation/runbooks reconciled with the corrected deployment | **Done for root docs** | Inbound mount, non-root/read-only containers, storage commands, backup/restore, upgrade/recovery, TLS/SMTP/ingest diagnostics, dev-vs-release separation, candidate/qualification commands; README fence fixed. Website/component imports may still need a rebuild. |

### Still not qualified

- Published, digest-pinned multi-architecture images and a clean-host install
  from release artifacts only (D-01/D-02/D-04/D-11).
- Contract compatibility of published images; only source/snapshot integration
  was exercised (D-03/D-07).
- Owner NAS/real library, root-squash/ownership variants, scale and recovery
  time (D-05/D-09).
- A completed authenticated boundary sweep, assistive-technology/screen-reader
  verification and WCAG claims (PROD-10/PROD-36 remain open, with findings).
- A verified private vulnerability reporting channel until the owner enables and
  re-runs `scripts/security-route.py check`.
- Any claim that restarting an older container undoes a migration. Migration
  recovery is a full recovery-point restore (see `docs/upgrades.md`).

## Consolidation (2026-12-01)

The four component repositories (`melodee-api`, `melodee-admin-ui`,
`melodee-auth-ui`, `melodee-cli`) were consolidated into this repository under
`api/`, `admin-ui/`, `auth-ui/` and `cli/`, and the Git history was reset to a
single initial commit tagged `v1.0.0`. Component versions, wire behaviour and the
authoritative OpenAPI artifact are unchanged (`1.0.1`, SHA-256 `9241a9ab…`).
Development tooling, Compose build contexts, CI workflows and website imports now
use repository-local sources. The tag is an engineering baseline: it publishes
nothing and does not close any blocker below. The independent-review remediation
backlog (95 findings / 102 consolidated actions) remains open and is tracked
privately. The historical entries below describe the preceding, now superseded,
multi-repository layout; paths such as `../melodee-admin-ui/` in their evidence
references are repository-relative today.


## Implemented in this revision

- Lifecycle commands split from the qualification gate: `status`, `stop`, `smoke`
  and `db-backup` read only local configuration, so a broken lock, missing TLS
  material or unreadable storage cannot prevent diagnosis or shutdown.
- `install --resume` and label-based project detection. Existing containers,
  volumes or networks are never adopted silently; a database volume owned by a
  different Compose project produces an explicit warning instead of a silent
  empty install.
- Repeatable edge verification: `scripts/do-static-extras.py` checks Markdown
  links and renders both nginx templates through a real `nginx -t`, and
  `tests/test_edge_routing.py` runs the candidate edge against synthetic
  upstreams (route precedence, redirects, 404 catch-all, host rejection,
  forwarded client address, public-share rate limit).
- CI now lints (ruff and shellcheck), installs nginx, and runs the gate on Python
  3.11 and 3.13 with a required Compose render.
- Edge hardening: buffering is disabled only on streaming/SSE routes through a
  separate include; Auth UI security headers are vendored in this repository
  instead of being loaded from an unverified image path; the API gets a
  provisional 16 MiB request bound while other routes keep 1 MiB; gzip for
  static assets; `init: true` on long-running services.
- `schema-check` no longer receives library/inbound media mounts or the front network; the API
  healthcheck accepts either `curl` or `wget` (still must be verified against
  the published image).
- New tests cover lock rejection, storage-path safety, provider-file allowlist,
  `.env`/Compose drift, install resume, label-based stop and the route table.
- The documentation website under `website/` was independently gated: npm audit
  0/0/0/0 with documented transitive overrides, clean `npm ci`, local/Pages-preview
  builds, link/anchor and Chromium browser checks. At that revision canonical
  cutover remained blocked by the then-unreviewed legacy archive; the next bullet
  records the reviewed archive and canonical local qualification. See
  `design/evidence/website/remediation.md`.

- Website publication preparation (independently executable scope): the reviewed
  static archive of `melodee-net` (`82f2d53…`, 126 files) now lives under
  `/legacy/`, with 128 reviewed URL decisions, 62 historical HTML redirects, 66
  copied assets/files, 7 documented exceptions and per-file provenance. Six
  component documentation sets (41 pages) are deterministically imported with
  exact revisions and source/output hashes; internal design/evidence is excluded.
  The pinned API OpenAPI artifact (`melodee-api` `0267c458…`, SHA-256
  `9241a9ab…`) renders a 183-operation static reference. Official favicons and
  social metadata are verified. Local, project-preview and canonical builds,
  archive links, redirects and Chromium checks pass. Component compatibility is
  explicitly unqualified (API 1.0.1 vs CLI/Admin/Auth 1.0.0 declarations). The
  actual GitHub Actions website workflow (run 46673293925) passed all 18 checks
  and deployed the **noindex project preview** at
  `https://melodee-project.github.io/melodee/`; live read-only verification
  passed. No canonical/DNS/custom-domain change, component image or distribution
  release was made. Distribution prechecks run 46673293638 exposed an nginx test
  harness permission bug; the harness is fixed and validated as a non-root
  Ubuntu 24.04/nginx 1.24 user, but needs a new CI run. See
  `evidence/website/`.

- Local development installation (2026-12-01): a first-class dev topology
  (`compose.dev.yaml`, project `melodee-dev`) builds API, Admin UI, Auth UI and
  CLI from this repository's component directories behind a loopback-only HTTPS edge with a
  private CA, digest-pinned PostgreSQL/nginx/Mailpit and persistent volumes.
  `./scripts/dev` provides doctor/configure/build/up/status/logs/rebuild/
  stop/start/bootstrap/fixtures/verify/cli/reset, and `./scripts/dev verify`
  passes **39/39** end-to-end checks on real services (bootstrap, passkey, mail,
  admin, CLI, ingestion, catalog, search, artwork, range streaming, duplicates,
  restart persistence). Upstream defects were fixed in the authoritative
  repositories: API operator Storage Volume registration and an explicit
  Mailpit SMTP opt-in, CLI private-CA trust, Admin UI container packaging plus a
  production-bundle chunk-order crash and CSP-violating inline script, CLI
  container packaging, API 1.0.1 adoption in all three consumers, and
  post-sign-in continuation to `/admin/`. Evidence:
  `evidence/local-dev/qualification-2026-12-01.md`; guide:
  `docs/development-local.md`.

- Authentication entry corrected (2026-12-01): the Admin UI now has one
  application-level boundary above the entire layout. Anonymous visitors are
  replaced by the dedicated Auth UI with a validated same-origin `/admin/…`
  continuation; the shell, navigation and protected reads never render first.
  Authenticated non-administrators get a standalone Access Denied page; API
  failure gets a standalone retry page; pending installations go to setup. The
  Auth UI was rebranded with the official badge/palette, presents only enabled
  methods and preserves the intended destination through magic-link and passkey
  sign-in. A real-browser run against `melodee-dev` passed **100/100** checks:
  all 54 protected route patterns anonymously, no shell/protected read before
  authorization, magic-link and passkey return, revoked session redirect,
  logout/Back, API outage and retry, invalid continuations, non-admin denial,
  pending-setup handoff and light/dark captures. Evidence:
  `admin-ui/design/evidence/auth-boundary/`,
  `auth-ui/design/evidence/auth-boundary/` and
  `dev/evidence/auth-boundary-report.json`. This is local-installation
  qualification, not published-image or production qualification.

- Production cutover completed (2026-12-01): `https://melodee.org` and
  `https://www.melodee.org` now serve the Docusaurus website from this repository,
  deployed automatically from `main` (deployment `8203325509` at `4cceec8`).
  The organization verified `melodee.org`, the custom domain moved from
  `melodee-net` to `melodee`, the certificate is approved for both hostnames and
  HTTPS is enforced. The first attempt failed verification through edge lag and
  rolled back automatically; the hardened run (edge readiness wait, verification
  retry, legacy Pages healing, preview redeploy on rollback) passed 46/46
  canonical checks with 128/128 historical URLs and zero console errors.
  `melodee-net` keeps its Jekyll site, releases and packages but no longer owns
  the domain and no longer carries `docs/CNAME`. DNS was not modified. Repo
  homepage is `https://melodee.org`. Remaining: social preview upload, archive
  acceptance, component version reconciliation. See
  `evidence/website/cutover-completion-2026-12-01.md`.

## What the gates actually prove

The root gate proves source-level behavior: validation, Compose interpolation,
nginx configuration syntax, unit tests and routing between synthetic upstreams.
It does **not** prove that any published image has the expected entrypoint,
ports, assets, health tooling, UID/GID, migration behavior or security headers.
The disposable qualification above does prove local first-run, restore,
migration and browser behaviour on source-snapshot images, but neither proves a
published release or multi-architecture support.

## What can be done without published images

Static validation, edge routing, lock/pin validation, lifecycle tooling, tests,
documentation and contract bookkeeping. Do not invent component image references,
digests, ports or runtime contracts to make a gate pass. D1 publication and the
real-stack half of D2 remain external blockers.

## Baseline verification — pre-existing failures (not migration-induced)

These failures reproduce identically on the pre-consolidation component sources at
the captured HEAD. They are recorded, not fixed, and no finding in the private
independent-review backlog is closed by this baseline.

| Check | Result | Evidence |
| --- | --- | --- |
| API `cargo fmt --all -- --check` | FAIL: `api/src/storage_cli.rs:278` formatting diff | Same diff in the pre-consolidation `melodee-api` working tree at `df1ff9a`. |
| API clippy (`-D warnings`) | RESOLVED (remediation branch) | The three baseline lints were fixed (Debug now includes every field without exposing the SMTP secret; storage CLI uses `clone_into` and a let-chain), and the full API gate now passes 35/35. |
| Website `npm run prechecks` | RESOLVED (2026-12-01): newly published advisories produced 1 critical and 19 high results through `webpack-dev-server` -> `sockjs` -> `websocket-driver` | Every high result was a transitive consequence of the one critical package. The reviewed `websocket-driver@0.8.3` override in `website/package.json` (documented in `website/DEPENDENCY-SECURITY.md`, regression test `website/scripts/websocket-driver.test.mjs`) restored a clean audit. No audit suppression, exclusion or forced upgrade; `@docusaurus/core` remains on its latest published `3.10.2`. |
| Edge routing tests | SKIP locally (NOT RUN) | `nginx` is not installed on the baseline host and `sudo` is unavailable; the tests and the nginx `-t` checks run in the distribution CI workflow. |

Everything else in the component gates passed: API unit/integration/contract/
storage/auth/jobs/media plus the disposable PostgreSQL, ingest, secured API,
security and soak suites; Admin UI format, lint (8 pre-existing warnings),
typecheck, unit and build; Auth UI format/lint/typecheck/contract/secrets/deps/
unit/build; CLI 17/17 checks; distribution unit and static checks.

## Open release blockers

| ID | Blocker | Acceptance |
| --- | --- | --- |
| D-01 | Component image publication/visibility, immutable pins and architecture | All six references verified; source labels, digests, licenses, platform inventory and healthcheck tool (`curl`/`wget`) recorded. |
| D-02 | Admin UI container contract | Actual image serves `/admin/` + assets, expected headers and version metadata on internal HTTP port. |
| D-03 | Auth UI adapter, browser origin and handoff | Real-browser local-installation handoff, magic link, passkey, non-admin denial, revoked session, logout/Back, API outage and continuation security verified 100/100. The vendored security-header include removes the image-path dependency; the published image's template/static behavior and external handoff remain unverified (D-01). |
| D-04 | CLI container credential model, trust and file I/O | Bundled CLI on both architectures; secure interactive store or explicitly approved supported model; scoped automation, TLS, import/export. |
| D-05 | Fresh Storage Volume registration and NAS identity | Documented supported initial registration/protected objects; wrong/missing mount fails closed; no raw SQL. |
| D-06 | Routing, resource limits and security | Full API/client route inventory (including `/emby/` and other client top-level routes); trusted-proxy/client-IP contract; exact upload bounds (current edge caps: 1 MiB default, 16 MiB provisional on `/api/`); range/SSE, secrets/logs, browser headers, network isolation and independent security review. |
| D-07 | Cross-component contract/version compatibility | Runtime contract hashes and supported API versions reconciled; actual API 1.0.1 remediation changes qualified with all clients. |
| D-08 | Upgrade and recovery | Interrupted fresh install, previous-to-next migration and full isolated restore with coherent media/DB verified. `install --resume` exists but its interrupted-install semantics are unqualified. |
| D-09 | Real media/client and platform qualification | Synthetic then owner-approved library/NAS, providers/DecentDB, actual Android/AA and desktop/compatibility clients, resource/soak checks on target platforms. |
| D-10 | Legacy transition and product identity | Old links/GHCR packages preserved, website/migration messaging coordinated, approved logo assets with recorded provenance/license. Assets are committed; provenance/license are still open. |
| D-11 | Release distribution and automation | Versioned downloadable bundle, checksums, release pipeline and required evidence, explicit owner approval. |

No blocker is closed merely by adding a document, unit test, candidate template
or setting a lock status. The gate distinguishes static checks from unavailable
runtime tests. See
[`evidence/2026-12-01-hardening.md`](evidence/2026-12-01-hardening.md) and the
historical [`evidence/STARTER-VERIFICATION.md`](evidence/STARTER-VERIFICATION.md).
