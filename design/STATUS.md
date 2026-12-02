# Status — owner-testing blockers corrective pass

**Outcome: an uncommitted corrective working tree on top of the reviewed
`04a0956` source. The two material owner-testing blockers identified by the second
independent acceptance review are corrected and locally verified. Nothing is
committed, published, released or production-qualified, and this pass is not an
independent re-acceptance.** The distribution lock remains `starter`; every image
pin in `versions.lock.json` is still `null`.

## Current source identity (2026-12-02)

- Branch: `work/audit-remediation-102` (unchanged)
- Reviewed base HEAD: `04a0956a6833a07be508c7db88e048b72da2ff79`
- Working tree: **dirty and uncommitted** on top of that commit. The exact changed
  file list, per-file SHA-256, diff digest, OpenAPI digest, lockfile hashes,
  toolchain and tested candidate identity are recorded in
  [`evidence/owner-testing-blockers/SOURCE-IDENTITY.json`](evidence/owner-testing-blockers/SOURCE-IDENTITY.json).
- Product version `1.0.0`; API version `1.1.0`; OpenAPI 1.1.0, SHA-256
  `f31cca80be3f71950c34aebee84e56a4e1c41da9fdbc6e78b87e300af58ba28d`.
- Migration set unchanged: 68 forward migrations through
  `0075_shared_media_identity.sql`.

## Second independent review and this corrective pass

The follow-up review
(`kimi-followup-20261202T185857Z`, base `04a0956`) accepted 82 of 102 original
actions, left 19 unaccepted and one externally blocked, and classified four fixes
as incorrect. It identified two material blockers for importing a copied music
collection:

1. **DATA-02 / DATA-11:** after an approved distinct Track shared verified bytes,
   a third equivalent import returned `ingest.identity_ambiguous` with zero reuse
   and zero membership.
2. **DATA-08 / KF-02:** a stale `MoveHandler` committed quarantine and audit state
   after its owner epoch was replaced, and a heartbeat/job-row lock self-deadlock
   stalled a full-gate ingestion test for over nine minutes.

This pass corrects those two areas only:

- **Identity:** the resolver selects the unique semantically compatible digest
  owner independently of unrelated owners, keeps conflict review when no
  compatible owner exists, and keeps ambiguity only for multiple compatible
  owners. Migration 0075 and the shared-object model are preserved. A resolved
  conflict review can now be applied by re-running the originating succeeded
  ingest job (the retry path also no longer collides with the original attempt
  number).
- **Worker safety:** a reusable attempt fence locks and verifies the job row inside
  the transaction that commits each protected effect (catalog, membership,
  quarantine + audit, move switch, committed effect, quality/genre/fingerprint/
  milestones, progress, audit, reports, import batches, normalize output).
  Lease renewal runs in a dedicated bounded task, so it cannot stop the handler
  from being polled; same-claim terminal completion is distinguished from a real
  retry. Grace-window success, cancellation, timeout, lease loss, recovery and
  shutdown are preserved.
- **Dependencies:** yanked `sha2 0.11.2` → `0.11.3` and
  `pin-project-lite 0.2.18` → `0.2.19`; advisories pass without disabling checks or
  adding exceptions.

## Verification executed on this working tree

| Check | Actual result |
|---|---|
| Full API quality gate on disposable PostgreSQL | **PASS**, 35/35 checks, 0 failed, 0 skipped, 0 warnings |
| `suite:ingest` | **36/36 passed** (includes the formerly deadlocked production handler) |
| `suite:database` | **86 passed, 1 skipped** (includes grace-window, retry and lease fencing) |
| Reviewer's DATA-02 harness on corrected source | **PASS**, `actualRequirementMet=true` |
| Reviewer's DATA-08 stale-worker harness | **PASS**, lifecycle `available`, 0 audit rows |
| Deterministic heartbeat/job-row lock regression | **PASS** |
| Composed disposable first run | **PASS**, 40/40 checks on the corrected images |
| Composed owner-testing rehearsal (`scripts/owner_testing_rehearsal.py`) | **PASS**, 79/79 checks |
| Dependency advisory check | **PASS**, no known advisories |

Evidence package:
[`evidence/owner-testing-blockers/`](evidence/owner-testing-blockers/README.md).

These are local deterministic gates and a disposable composed journey. They are
not independent acceptance, a real-corpus run, NAS qualification, provider
qualification, off-host recovery or sustained-scale evidence.

## Still not qualified

- **Independent re-acceptance** of this corrective pass (the evidence is the
  implementing agent's; the independent reviewer has not retested it).
- **SEC-07:** delayed/lost cross-app refresh can still force reauthentication; the
  replay/revocation defense is intact but product recovery is not fixed here.
- **PROD-07 / NEW-02:** `AutomationScope` values rejected by the real baseline Auth
  UI validator; the 1.1.0 compatibility claim remains unsupportable under the
  repository policy.
- **DATA-25:** large-state import remains capped (20,000 items) with per-item
  resolution; no segmented large-import workflow.
- **DATA-27/DATA-28/DATA-17:** representative real-media capacity, the nine
  independent mixed-probe statistics failures, 24-hour endurance and NAS/NFS
  profiles remain unqualified.
- **PROD-13/PROD-14/PROD-19:** published multi-architecture digests, clean-host
  artifact-only install, off-host protected recovery and representative RTO/RPO.
- **SEC-32/PROD-15/PROD-10:** live Google OIDC/physical WebAuthn, live provider
  smokes and human assistive-technology qualification.
- **SEC-03:** the conservative interactive-only account/storage/diagnostics policy
  still requires an explicit owner decision.
- **Platform:** ARM64 was not executed.

**Do not describe this branch as merge-ready or release-ready.** The milestone
that this pass supports is narrowly scoped, isolated local testing with a small
copied collection and disposable/synthetic fixtures first.

## Historical sections

The consolidation, 1.0.0 baseline, earlier candidate and development-era sections
below are retained as historical evidence. They describe earlier revisions and
must not be read as the current corrective candidate's status.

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
