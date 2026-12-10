# Website dependency remediation — 2026-12-01

> **Historical record (pre-consolidation).** This evidence describes the
> multi-repository layout that was replaced on 2026-12-01 by the consolidated
> `melodee-project/melodee` repository. Paths such as `../melodee-api/` now map to
> `api/`, `admin-ui/`, `auth-ui/` and `cli/` in this repository. It is retained as
> engineering evidence, not as current instructions.


> **Later update (2026-12-01):** the legacy archive and URL map that this record
> correctly described as pending have since been built, reviewed and gated. See
> [`legacy-preservation.md`](legacy-preservation.md) and the current
> [`VERIFICATION.md`](../../../website/VERIFICATION.md). The dependency remediation
> results below remain the baseline for the zero-vulnerability policy.

Scope: the Docusaurus site under `website/` in the committed distribution
repository (`b6b1444` baseline). No commit, push, deployment, Pages setting,
domain change or sibling repository was modified. No real credentials, private
media or production data was used.

## Before and after

| Measure | Baseline | After |
| --- | --- | --- |
| `npm audit` critical | 16 | **0** |
| `npm audit` high | 1 | **0** |
| `npm audit` moderate | 6 | **0** |
| `npm audit` low | 0 | **0** |
| Unique advisories | 6 | **0** |
| Production/dev/optional packages | 1410 / 0 / 22 | 1409 / 2 / 22 |
| Total dependency entries | 1432 | 1433 |
| `package.json` SHA-256 | `803d0126adb5…0df17a785` | `b4fd5039793e…2841241f0391db` |
| `package-lock.json` SHA-256 | `97ab0fae5e1b…e7c2278e02946c` (from baseline) | `7be6a7ba794e…e8c4be7d` |

The baseline raw audit and chains are in [`baseline-audit.json`](baseline-audit.json)
and [`baseline-npm-ls.txt`](baseline-npm-ls.txt) with the analysis in
[`baseline.md`](baseline.md). The after audit and resolution tree are in
[`after-audit.json`](after-audit.json) and [`after-npm-ls.txt`](after-npm-ls.txt).

## Unique advisories and remediation

| Advisory | Severity | Chain | Resolution |
| --- | --- | --- | --- |
| GHSA-5gmw-xhrv-c9v3 | critical | `@docusaurus/core@3.10.2` -> `tinypool@1.1.1` | override `tinypool@2.1.2` |
| GHSA-85c8-ppgw-ccpr | critical | same | override `tinypool@2.1.2` |
| GHSA-5c6j-r48x-rmvq | high | `@docusaurus/bundler` -> `copy-webpack-plugin@11` / `css-minimizer-webpack-plugin@5` -> `serialize-javascript@6.0.2` | override `serialize-javascript@7.1.4` |
| GHSA-qj8w-gfj5-8c6v | moderate | same | override `serialize-javascript@7.1.4` |
| GHSA-m5mm-p8h7-m29v | low | same | override `serialize-javascript@7.1.4` |
| GHSA-w5hq-g745-h8pq | moderate | `@docusaurus/core` -> `webpack-dev-server@5.2.7` -> `sockjs@0.3.24` -> `uuid@8.3.2` | override `uuid@11.1.1` |

`@docusaurus/core@3.10.2` is the latest published Docusaurus release at this
time; the advisory ranges still include its declared transitive ranges. The
Docusaurus packages remain version-aligned and no major downgrade/upgrade or
`npm audit fix --force` was used. The three overrides are the minimum supported
fixed versions and are documented, tested and removable in
[`website/DEPENDENCY-SECURITY.md`](../../../website/DEPENDENCY-SECURITY.md).

## Compatibility testing for overrides

- `tinypool@2.1.2`: Docusaurus imports tinypool dynamically for SSG workers. A
  production build with `DOCUSAURUS_SSG_WORKER_THREADS=2` (forcing the worker
  pool) passed, plus the normal build.
- `serialize-javascript@7.1.4`: the production webpack client/server build
  (copy-webpack-plugin and css-minimizer) passed.
- `uuid@11.1.1`: `docusaurus start` with webpack-dev-server/sockjs started under
  Node 24 and served `/` and a docs route (both 200); browser checks passed.

## Reproducible install

`npm ci` from the committed lock completed under Node 24.23.0/npm 11.21.3 (the
`.nvmrc` toolchain) with 1415 packages and no lock change; the earlier Node
22.23.1/npm 10.9.8 run also passed. The only warning is the upstream
`whatwg-encoding@3.1.1` deprecation. Logs: [`clean-install-node24.txt`](clean-install-node24.txt)
and [`clean-install.txt`](clean-install.txt).

- No non-registry `resolved` sources exist; no Git/file dependencies.
- Only `core-js` (postinstall information) and `fsevents` (optional macOS) declare
  install scripts; both are reviewed and allowlisted in the prechecks.
- Node 24/npm 11 are primary (`.nvmrc`, `engines`); CI reads `.nvmrc`.
- `npm run prechecks` reruns a `npm ci --dry-run` integrity check and fails if
  `package.json`, the lock or the override policy drift.

## Quality gates

`npm run prechecks` passed all 14 mandatory checks in 127.8s under Node 24.23.0:

- audit 0/0/0/0; licensing 1433 packages, 5 notices, 4 metadata corrections;
- secret scan 73 tracked files; legacy canonical gate correctly refused;
- documentation preparation and 14 unit tests (9 existing + 5 new);
- local production build, 817 link/anchor targets across 24 HTML files;
- reciprocal browser checks for 25 search results, Mermaid SVG, light/dark,
  mobile overflow and keyboard focus;
- Pages-preview build at `/melodee/` with the same link/browser coverage;
- custom-domain canonical fixture build with a synthetic reviewed redirect/archive;
- no console errors and no same-origin HTTP responses >= 400 in the browser pages.

Raw gate output: [`prechecks.txt`](prechecks.txt). License inventory:
[`license-report.json`](license-report.json). Screenshots:
[`screenshots/`](screenshots) (local dark/light/mobile/Mermaid and preview dark/light).

The `whatwg-encoding@3.1.1` deprecation remains: it is transitive through
`@easyops-cn/docusaurus-search-local` -> `cheerio` -> `encoding-sniffer`, the
latest published version is 3.1.1, and it has no advisory. It cannot be removed
without dropping/replacing local search; removal condition is recorded in
`DEPENDENCY-SECURITY.md`. No security exception was taken.

## Remaining external blockers

- GitHub Actions and a real GitHub Pages preview deployment were not executed
  here; the workflow is committed with pinned Actions and `npm ci`/prechecks, but
  deployment requires owner settings (`MELODEE_WEBSITE_DEPLOY`, environment).
- The real canonical `melodee.org` archive/URL map is still unreviewed (W-05/W-07)
  and no domain cutover occurred. The disposable canonical fixture build verifies
  the custom-domain code path; it is not a production archive claim.
- The visual regression gate is deterministic computed layout/theme plus
  committed screenshots, not cross-platform pixel diffing; owner visual
  acceptance remains recommended.
- Node 24/npm 11 CI execution is not available locally; the host ran Node
  22.23.1/npm 10.9.8, both allowed by `engines`. CI uses `.nvmrc` (24).

No Melodee component/source image build or deployment was performed; the website's approved appearance,
branding, content, navigation and GitHub Pages strategy were preserved.

## Later advisory records

- 2026-12-02 zero-advisory recheck: [`audit-2026-12-02.md`](audit-2026-12-02.md)
- 2026-12-10 `css-what` remediation: [`audit-2026-12-10.md`](audit-2026-12-10.md)
