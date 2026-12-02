# Website dependency baseline — 2026-12-01

Recorded before any dependency change. This is the committed state at
`b6b144404a737efeb25bde62b2f3383c232bdaa1` (branch `main`, clean worktree at recording time).

| Item | Value |
| --- | --- |
| Node.js | `v22.23.1` (host; `.nvmrc` says `24`) |
| npm | `10.9.8` |
| Website package version | `0.1.0` |
| package.json SHA-256 | `803d0126adb51d5741b45c213b11b3200cfa4cc2b0fb1d874fc6d6d0df17a785` |
| package-lock.json SHA-256 | `97ab0fae5e1b36addb8ef4ffec07b46f1084da39a6f08c310e7ec2278e02946c` |
| `npm audit` totals | 16 critical, 1 high, 6 moderate, 0 low, 0 info |
| Dependency counts | 1410 prod, 0 dev, 22 optional, 1432 total |

Raw machine-readable audit: [`baseline-audit.json`](baseline-audit.json).
Resolved dependency chains: [`baseline-npm-ls.txt`](baseline-npm-ls.txt).

## Unique advisories

| Severity | Advisory | Vulnerable range | Resolved path |
| --- | --- | --- | --- |
| critical | [Tinypool prototype pollution gadget → RCE](https://github.com/advisories/GHSA-5gmw-xhrv-c9v3) | `<=2.1.0` | `@docusaurus/core@3.10.2` → `tinypool@1.1.1` |
| critical | [Tinypool `run()` options prototype pollution → RCE](https://github.com/advisories/GHSA-85c8-ppgw-ccpr) | `<2.1.2` | `@docusaurus/core@3.10.2` → `tinypool@1.1.1` |
| high | [Serialize JavaScript RCE via RegExp/Date](https://github.com/advisories/GHSA-5c6j-r48x-rmvq) | `<=7.0.2` | `@docusaurus/bundler` → `copy-webpack-plugin@11.0.0` / `css-minimizer-webpack-plugin@5.0.1` → `serialize-javascript@6.0.2` |
| moderate | [Serialize JavaScript CPU exhaustion DoS](https://github.com/advisories/GHSA-qj8w-gfj5-8c6v) | `>=5.0.0 <7.0.5` | same `serialize-javascript@6.0.2` |
| low | [Serialize JavaScript XSS via `</script`](https://github.com/advisories/GHSA-m5mm-p8h7-m29v) | `<7.1.3` | same `serialize-javascript@6.0.2` |
| moderate | [uuid missing buffer bounds check](https://github.com/advisories/GHSA-w5hq-g745-h8pq) | `<11.1.1` | `@docusaurus/core` → `webpack-dev-server@5.2.7` → `sockjs@0.3.24` → `uuid@8.3.2` |

The 16 critical and 6 moderate audit entries are the propagation of these six
advisories through Docusaurus packages; they are not 23 independent advisories.

## Deprecated packages

| Package | Version | Chain | Note |
| --- | --- | --- | --- |
| `uuid` | 8.3.2 | `@docusaurus/core` → `webpack-dev-server` → `sockjs` → `uuid` | Deprecated; advisory GHSA-w5hq-g745-h8pq. |
| `whatwg-encoding` | 3.1.1 | `@easyops-cn/docusaurus-search-local` → `cheerio@1.2.0` → `encoding-sniffer@0.2.1` → `whatwg-encoding` | Package-level deprecation; no advisory. Latest published version is 3.1.1. |

## Exposure classification

| Class | Packages | Notes |
| --- | --- | --- |
| Browser-bundled | `react`, `react-dom`, Docusaurus client runtime, `@easyops-cn/docusaurus-search-local`, `@docusaurus/theme-mermaid`, Mermaid | No advisory in the baseline audit targets these packages directly. Docusaurus's audit entries come from build/dev transitive dependencies, not from a known browser-runtime vulnerability. |
| Build-time | `tinypool` (SSG worker pool), `serialize-javascript` (copy/minifier plugins), `whatwg-encoding` (local search index build) | Not shipped intentionally; RCE/DoS would require running a build with hostile inputs. Still mandatory to remediate under this goal. |
| Development server | `webpack-dev-server` → `sockjs` → `uuid` | Used by `docusaurus start`; not part of the deployed static artifact. Remediation still required. |

## Baseline verification

| Check | Result |
| --- | --- |
| `npm run check` (prepare + 9 Node tests) | PASS |
| `npm run build` (Docusaurus production + output verifier) | PASS: 19 required routes, brand assets, local mode |
| `npm audit` | 16 critical, 1 high, 6 moderate (23 total) |
| Clean `npm ci` | Baseline lockfile present; clean reinstall to be verified after remediation |
| Browser / visual / search / Mermaid runtime | NOT RUN in baseline; no Playwright package installed in the website |

No source, lockfile, deployment or environment setting was modified before this
record. No credentials, tokens or private data are included.
