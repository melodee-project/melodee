# Website verification — 2026-12-01

Outcome: **COMPLETE. `https://melodee.org` and `https://www.melodee.org` serve
the Docusaurus website from this repository**, deployed automatically from
`main` by `.github/workflows/website.yml`. The domain was verified for the
organization, the custom domain moved from `melodee-net` to `melodee`, the
certificate is approved for both hostnames and HTTPS is enforced. The legacy
`.NET` documentation is preserved at `/legacy/archive/` and the old repository
remains published.

> **Current pin (historical run below).** The executed checks in this document
> were recorded on 2026-12-01 against the then-pinned 1.0.1 artifact (183
> operations). The current repository pin is native API **1.7.0** (234 paths,
> **287** operations, 126 administrative operations, 363 schemas, SHA-256
> `f7e61d55f9c4efb021c4e68dbed8ccf15d0de97b321698b8505b635c589156e8`); see
> `website/reference/api-pin.json` and `api/openapi/v1/openapi.json`. Counts in
> the historical rows are labelled accordingly.

## Production cutover — result

| Item | Result |
| --- | --- |
| Apex | `https://melodee.org/` → 200, Docusaurus 3.10.2 |
| `www` / HTTP | 301 → `https://melodee.org/` |
| Certificate | `approved`, SANs `melodee.org` + `www.melodee.org`, valid to 2027-01-02 |
| HTTPS enforced | yes |
| Pages | `cname: melodee.org`, `build_type: workflow`, `protected_domain_state: verified` |
| Variables | `MELODEE_WEBSITE_MODE=canonical`, `MELODEE_WEBSITE_DEPLOY=true` |
| Cutover run | [46702782916](https://github.com/melodee-project/melodee/actions/runs/46702782916) — `verify` and `deploy` succeeded |
| Deployment | `8203325509` at `4cceec8f2b8c2cfa16871262b9dc7e4cd3529ec7` |
| Canonical verification | **46/46** checks (`npm run cutover:verify`) |
| Historical URLs | **128/128** (62 redirects, 66 copies), 0 mismatches |
| Browser | 0 console errors, 0 same-origin 4xx/5xx, search 48 results, Mermaid SVG, mobile OK |
| Legacy `melodee-net` | custom domain released, `docs/CNAME` removed, Pages still `built` and published |
| DNS | not modified |

The cutover was rehearsed by a first attempt that failed verification through
edge lag and **rolled back automatically** (legacy site restored and verified
within seconds). The automation then gained an edge-readiness wait, a
verification retry, legacy Pages healing and a preview redeploy on rollback; the
second production attempt passed. Full record:
[`design/evidence/website/cutover-completion-2026-12-01.md`](../design/evidence/website/cutover-completion-2026-12-01.md)
and `hosted-canonical-2026-12-01.json`.

## Baseline and dependency remediation

| Item | Before | After |
| --- | --- | --- |
| Audit totals | 16 critical, 1 high, 6 moderate, 0 low (23 entries; 6 unique advisories) | **0 critical, 0 high, 0 moderate, 0 low** |
| Dependency counts | 1410 prod, 0 dev, 1432 total | 1433 total; 1 dev (Playwright) |
| `tinypool` | 1.1.1 (critical advisories) | 2.1.2 (reviewed override) |
| `serialize-javascript` | 6.0.2 (high/moderate/low) | 7.1.4 (reviewed override) |
| `uuid` | 8.3.2 (moderate; deprecated) | 11.1.1 (reviewed override) |
| Docusaurus / React / search theme | 3.10.2 / 19.2.0 / 0.55.3 | unchanged, version-aligned |

No npm dependency was added for the legacy archive, component import, API
reference or favicon work. Baseline evidence: [`design/evidence/website/baseline.md`](../design/evidence/website/baseline.md)
and `baseline-audit.json`. Policy: [DEPENDENCY-SECURITY.md](DEPENDENCY-SECURITY.md).

## Executed checks

| Check | Command | Result |
| --- | --- | --- |
| Clean install | `npm ci` (committed lock) | PASS |
| Full gate (local) | `npm run prechecks` (Node v22.23.1, npm 10.9.8) | **PASS: 18 mandatory checks in 176.7s** |
| Actual GitHub Actions website workflow | run [46673293925](https://github.com/melodee-project/melodee/actions/runs/46673293925) at `a0950dd…` | **PASS: 18 mandatory checks in 145.3s**, Playwright Chromium install, Pages upload |
| Live GitHub Pages preview | read-only Playwright against `https://melodee-project.github.io/melodee/` | **PASS (historical 1.0.1/183-operation pin)**: homepage/logo/metadata, 183 API operations, archive banner + install warning, `/about/` archive redirect, 48 search results, zero external requests, no same-origin 4xx |
| Actual Pages deployment | `deploy` job | **PASS**: deployment created for `a0950dd…`; Pages API reports `build_type: workflow`, URL above |
| Distribution prechecks workflow | runs [46673293638](https://github.com/melodee-project/melodee/actions/runs/46673293638), [46676798015](https://github.com/melodee-project/melodee/actions/runs/46676798015) | **FAIL**: nginx edge tests could not open `/var/log/nginx/error.log`. The first `-e`-only fix was insufficient; the final harness rewrites the server-level log path too and is verified as non-root Ubuntu 24.04. New run pending. |
| Audit | included | PASS: 0 critical/high/moderate/low across the full tree |
| Lockfile integrity | included | PASS: 1433 packages, reviewed `core-js`/`fsevents` install scripts, no non-registry sources |
| Licensing | included | PASS: 1433 packages, 5 notices, 4 reviewed metadata corrections, 3 vendored legacy assets recorded |
| Secret scanning | included | PASS: 99 tracked text files |
| Legacy archive/inventory gate | included | PASS: archive provenance, 128 reviewed URLs, 7 documented exceptions, 62 redirects |
| Component provenance | included | PASS: 6 components, 42 imported pages, source paths/revisions and hashes |
| Canonical missing-archive safeguard | included | PASS: canonical preparation refused an unreviewed/missing archive |
| Unit tests | included | PASS: 27 tests in 5 files |
| Local production build | included | PASS: 21 required routes, brand assets, favicons, social metadata |
| Local links/anchors | included | PASS: 9,562 targets across 188 HTML files (includes archive + redirects) |
| Local Chromium checks | included | PASS: theme, mobile, keyboard focus, search, Mermaid, archive banner, API operations |
| Pages preview build | included | PASS: base `/melodee/`, 21 routes, `noindex`, preview social URL |
| Preview links/anchors | included | PASS: 9,562 targets across 188 HTML files |
| Preview Chromium checks | included | PASS: base-path assets, search, Mermaid, archive |
| Canonical build | included | PASS: base `/`, canonical social URL, sitemap and robots |
| Canonical links/anchors | included | PASS: 9,562 targets across 188 HTML files |
| Canonical Chromium checks | included | PASS (historical 1.0.1/183-operation pin): no noindex, archive, search, Mermaid, 183 API operations |
| Rollback rehearsal | canonical build → preview build → links/browser | PASS (see `design/evidence/website/rollback-rehearsal.txt`) |
| Distribution static/unit gate | `python3 scripts/do-prechecks.py` | PASS: 29 tests (25 pass, 4 skipped for missing nginx/openssl), 44 Markdown files, Compose interpolation; not runtime qualification |

`npm run prechecks` is the single mandatory entry point. It fails if the reviewed
override set, lockfile, install scripts, licenses, secrets, component/API/legacy
provenance, links, browser output or canonical gate changes unexpectedly. CI runs
the committed lockfile and the same gate before any Pages artifact upload.

## Legacy .NET preservation and URL inventory

The original `melodee-net` Jekyll site was built from exact commit
`82f2d53eca65c60483bf9a59f77da137181d381d` and preserved at
`/legacy/archive/` (126 files, 11,251,337 bytes). The reviewed inventory records
128 URL decisions: 62 HTML redirects, 66 copied assets/files and 7 documented
exceptions. Every recorded sitemap URL has a decision.

- Historical implementation documentation redirects to `/legacy/archive/…`, not
  to new Rust documentation.
- Archived pages keep the original .NET branding and carry a visible archive
  banner; installation pages carry a second legacy-only warning so the old
  commands cannot be mistaken for the current installation.
- Obsolete `github.com/melodee-project/melodee` references were corrected to
  `melodee-net`; old GHCR packages remain historical and are not reused.
- Old `/assets/…` files are copied to their original paths where they do not
  collide with new content. Three CDN scripts and the Latin Open Sans faces are
  stored locally, with Open Sans embedded into the archived CSS, so archived pages
  make no third-party script or font requests. A Chromium request audit of the
  canonical archive root recorded **zero** external requests.
- Exceptions: `/`, `/search/`, `/404.html`, `/sitemap.xml`, `/robots.txt` and two
  favicon URLs that returned 404. Version-menu URLs that returned 404 are
  consolidated into `/legacy/archive/docs/historical-versions/`.
- Static hosting cannot preserve server-side 301s, slashless URL behavior or
  query strings exactly; the inventory documents this.

See [legacy/README.md](legacy/README.md), [`design/evidence/website/legacy-preservation.md`](../design/evidence/website/legacy-preservation.md)
and `design/evidence/website/legacy-archive/crawl-summary.json`.

## Component documentation and API reference

Six component documentation sets are imported deterministically. The four
bundled components (API 1.7.0, CLI 2026.12.2, Admin UI 2026.12.2 and
Auth UI 2026.12.0) are read from this repository's `api/`, `cli/`,
`admin-ui/` and `auth-ui/` directories, with no commit pin. The independent
Android (`cb66e26b…`, 0.1.0-starter) and MeloAmp (`0c3aed5f…`, 1.5.0 source)
copies remain pinned to their external revisions. The manifest records
source/output SHA-256; only user-facing `README.md`, `CHANGELOG.md` and `docs/`
files are imported, never `design/` or evidence. See
[`design/evidence/website/component-documentation.md`](../design/evidence/website/component-documentation.md).

The repository-local API artifact `api/openapi/v1/openapi.json` (SHA-256
`f7e61d55f9c4efb021c4e68dbed8ccf15d0de97b321698b8505b635c589156e8`, contract
1.7.0) is imported and rendered as a static 287-operation reference.
`/api-reference/` makes no live calls and requires no credentials. See
[`design/evidence/website/api-reference.md`](../design/evidence/website/api-reference.md).

Component compatibility against earlier contracts is explicitly **unqualified**:
CLI, Admin UI and Auth UI vendor the same native API 1.7.0 artifact, and
component images are pinned by digest in `versions.lock.json`. The website does
not claim a cross-version compatibility matrix.

## Publication qualification

Local checks prove the generated artifact and browser behavior for all three
base paths. The actual website workflow ran on GitHub Actions at `a0950dd…`:
`verify` passed all 18 mandatory checks (145.3s), installed Playwright Chromium,
uploaded the Pages artifact, and the `deploy` job created the Pages deployment.
The live preview was then checked read-only with Playwright:

- homepage, logo, title, `noindex` and preview `og:image`;
- `/docs/site/components/`, `/api-reference/` (287 operations), `/legacy/`,
  `/legacy/archive/` and `/legacy/archive/installing/` all returned 200;
- archive banner and `.NET`-only installation warning rendered;
- `/about/` meta-refresh reached `/legacy/archive/about/`;
- local search returned 48 results;
- zero external requests and no same-origin 4xx during the run.

The following remain **not** verified or not done:

- canonical DNS/certificate/custom-domain cutover — **completed** after this
  checklist was written (see Production cutover above); retained as history, not
  an open item;
- the distribution-prechecks workflow: run `46673293638` failed because nginx
  opened `/var/log/nginx/error.log` before applying the test config's `error_log`,
  and the rendered template's server-level `error_log` still pointed there. The
  harness now rewrites both paths into the disposable prefix and passes `-e`.
  The four edge tests and `do-prechecks.py --require-nginx` pass as a non-root
  Ubuntu 24.04 user; a new Actions run is still required.
  Evidence: `design/evidence/website/nginx-harness-ubuntu24.md` and
  `design/evidence/website/github-actions-failure-46673293638.md`;
- historical cross-version compatibility gap (API 1.0.1 vs component 1.0.0
  declarations) was superseded by the 1.7.0 re-pin; compatibility with earlier
  contracts remains unqualified;
- GHCR legacy tag inventory: the read-only token lacks `read:packages` and
  anonymous token exchange was refused. The namespace is preserved and untouched;
  no image was pulled or published. This is recorded in `legacy/source.json`;
- owner visual acceptance beyond automated layout/theme checks;
- Local Node 24/npm 11 execution on this workstation (the host used Node
  22.23.1/npm 10.9.8, both allowed by `engines`; the actual Actions run used the
  `.nvmrc` Node 24 and passed).

## Evidence and owner actions

- `design/evidence/website/cutover-completion-2026-12-01.md` and
  `cutover-completion-2026-12-01.json` — completed cutover record
- `design/evidence/website/hosted-canonical-2026-12-01.json` — 46/46 production checks
- `design/evidence/website/cutover-state-2026-12-01.json` — sanitized Pages,
  variable, DNS, run and deployment capture
- `design/evidence/website/cutover-domain-verification-blocker.md`
- `design/evidence/website/hosted-preview-0c624c3.json` and
  `hosted-preview-f563794.json` — 38/38 hosted checks against each deployment
- `design/evidence/website/prechecks.txt` and `prechecks-report.json`
- `design/evidence/website/github-actions-preview-46673293925.md`
- `design/evidence/website/github-actions-failure-46673293638.md`
- `design/evidence/website/nginx-harness-ubuntu24.md`
- `design/evidence/website/legacy-archive/`
- `design/evidence/website/legacy-preservation.md`
- `design/evidence/website/component-documentation.md`
- `design/evidence/website/api-reference.md`
- `design/evidence/website/rollback-rehearsal.txt`
- Screenshots: `website/.prechecks/screenshots/{local,preview,canonical}/` and
  reviewed copies under `design/evidence/website/screenshots/` (home light/dark/mobile,
  Mermaid, legacy archive, archived installation warning, API reference, components).

Reusable verification and recovery commands (in `website/`):

```sh
npm run prechecks                       # full local gate (18 checks, 3 base paths)
npm run verify:hosted -- --mode preview # verify the live project preview
npm run verify:hosted -- --mode canonical --url https://melodee.org
npm run cutover:preflight               # read-only production gate
npm run cutover -- --confirm            # transfer (blocked until domain is verified)
npm run cutover:rollback -- --confirm   # restore the captured legacy site
```

Owner actions remaining (see [CUTOVER.md](CUTOVER.md)): upload the social
preview (no supported public API), accept the reviewed legacy archive and its 7
documented URL exceptions, and review the unqualified cross-version compatibility
note (the former API 1.0.1 vs component 1.0.0 mismatch is historical after the
1.7.0 re-pin). The domain, cutover, certificate, HTTPS enforcement and
automatic canonical deployment from `main` are complete. DNS was not modified.

Production verification and recovery remain reproducible:

```sh
npm run cutover:verify                            # 46 canonical hosted checks
npm run verify:hosted -- --mode preview           # preview (expected only while paused)
npm run cutover:rollback -- --confirm             # restore the captured legacy site
```
