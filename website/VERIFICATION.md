# Website verification — 2026-12-01

Outcome: **dependency remediation and the mandatory local/preview quality gate pass.
No publication, Pages deployment or domain cutover was performed.** The canonical
custom-domain build remains intentionally blocked until the reviewed legacy archive
and URL inventory exist.

## Baseline and remediation

| Item | Before | After |
| --- | --- | --- |
| Audit totals | 16 critical, 1 high, 6 moderate, 0 low (23 entries; 6 unique advisories) | **0 critical, 0 high, 0 moderate, 0 low** |
| Dependency counts | 1410 prod, 0 dev, 1432 total | 1409 prod, 2 dev, 1433 total |
| `tinypool` | 1.1.1 (critical advisories) | 2.1.2 (reviewed override) |
| `serialize-javascript` | 6.0.2 (high/moderate/low) | 7.1.4 (reviewed override) |
| `uuid` | 8.3.2 (moderate; deprecated) | 11.1.1 (reviewed override) |
| Playwright | absent | 1.64.1 dev dependency for browser checks |
| Docusaurus / React / search theme | 3.10.2 / 19.2.0 / 0.55.3 | unchanged, version-aligned |

Baseline evidence: [`design/evidence/website/baseline.md`](../design/evidence/website/baseline.md),
`baseline-audit.json` and `baseline-npm-ls.txt` there. After-remediation raw audit:
`after-audit.json`. Policy and override removal conditions:
[`DEPENDENCY-SECURITY.md`](DEPENDENCY-SECURITY.md).

The six unique advisories were GHSA-5gmw-xhrv-c9v3 and GHSA-85c8-ppgw-ccpr
(tinypool), GHSA-5c6j-r48x-rmvq / GHSA-qj8w-gfj5-8c6v / GHSA-m5mm-p8h7-m29v
(serialize-javascript) and GHSA-w5hq-g745-h8pq (uuid). Docusaurus 3.10.2 is the
latest published release, so supported upstream remediation was not yet available
for these transitive ranges; the three overrides are documented, bounded and
regression-tested. No audit suppression, dev-dependency exclusion, `latest` pin or
`npm audit fix --force` was used.

## Executed checks

| Check | Command | Result |
| --- | --- | --- |
| Clean install | `npm ci` (Node 24.23.0, npm 11.21.3 — the `.nvmrc` toolchain) | PASS, 1415 packages; only the known `whatwg-encoding@3.1.1` deprecation warning; no unreviewed install-script warning |
| Full gate | `npm run prechecks` (Node 24.23.0) | PASS: 14 mandatory checks in 127.8s |
| Audit | included | PASS: 0 critical/high/moderate/low across the full tree |
| Lockfile integrity | included | PASS: 1433 packages, reviewed install scripts `core-js`/`fsevents`, no non-registry sources |
| Licensing | included | PASS: 1433 packages, 5 notices, 4 reviewed metadata corrections |
| Secret scanning | included | PASS: 73 tracked text files |
| Documentation preparation | included | PASS: 14 documents; manifest/sidebar/version coherence |
| Unit tests | included | PASS: 14 tests in 2 test files (9 existing + 5 prechecks) |
| Production build (local) | included | PASS: 19 required routes, brand assets; `onBrokenLinks`/`onBrokenAnchors` throw |
| Internal links/anchors (local) | included | PASS: 817 targets across 24 HTML files |
| Browser checks (local) | included | PASS: 25 search results, Mermaid SVG, light/dark, mobile overflow, keyboard focus, no console/HTTP errors |
| Production build (Pages preview) | included | PASS: base `/melodee/`, 19 routes |
| Internal links/anchors (preview) | included | PASS: 817 targets across 24 HTML files |
| Browser checks (preview) | included | PASS: base-path assets/navigation, search, Mermaid, themes |
| Canonical cutover probe | included | PASS: refused with `Canonical site blocked` while the legacy archive is pending |
| Canonical fixture build | included | PASS: disposable copy with a synthetic reviewed redirect/archive builds under root base and verifies links |
| Forced SSG worker path | `DOCUSAURUS_SSG_WORKER_THREADS=2 npm run build` | PASS: `tinypool` override exercised under Node 24 |
| Development server | `docusaurus start` + HTTP checks (Node 24) | PASS: webpack-dev-server/sockjs/uuid path serves `/` (200) and docs (200) |
| Visual evidence | prechecks screenshots | [`screenshots/`](../design/evidence/website/screenshots) |

`npm run prechecks` is the single mandatory entry point. It also fails if the
reviewed override set, lockfile, install scripts, licenses, secrets, links,
browser output or canonical gate changes unexpectedly. CI runs the committed
lockfile and the same gate before any Pages artifact upload.

## Not verified

- GitHub Actions execution and a real Pages preview deployment (workflow is
  authored and action SHAs are pinned; only local equivalents ran here).
- Real canonical archive and DNS/certificate cutover: blocked by design until the
  legacy archive/URL map is reviewed (W-05/W-07). The disposable canonical
  fixture build verifies the mode code path without claiming archive readiness.
- Pixel-diff visual baselines: the regression gate uses deterministic computed
  layout/theme values and committed screenshots; cross-platform font hinting is
  not used as a pass/fail signal.
- The earlier host run used Node 22.23.1/npm 10.9.8; the final clean install and
  prechecks were rerun under Node 24.23.0/npm 11.21.3 (`.nvmrc`), so both are
  covered.
- Real-browser keyboard/screen-reader acceptance beyond the automated focus
  checks; owner visual acceptance is still recommended.

No commit, push, tag, deployment, Pages setting, domain change or sibling
repository modification was made.
