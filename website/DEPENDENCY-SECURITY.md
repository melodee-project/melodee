# Dependency security and reproducible installs

This is a mandatory policy for the documentation website.

## Rules

- `package-lock.json` is committed and authoritative. CI runs `npm ci`; it must
  never regenerate the lock silently.
- `npm run prechecks` must pass before a website change is considered ready. It
  runs a full audit, license review, secret scan, lockfile integrity check,
  documentation preparation, unit tests, local and Pages-preview builds, link
  and anchor checks, and Chromium smoke/theme/search/Mermaid checks.
- Zero known vulnerabilities are accepted across the complete dependency tree.
  Do not use `npm audit --omit=dev`, `npm audit fix --force`, audit suppression,
  or an advisory ignore list to manufacture a pass.
- Docusaurus core packages and official plugins stay on the same exact version.
  A Docusaurus major upgrade requires an owner-reviewed migration.
- New or upgraded dependencies require an advisory review, a license review in
  [`licensing.json`](licensing.json) and, when relevant,
  [`THIRD-PARTY-NOTICES.md`](THIRD-PARTY-NOTICES.md). No Git, file, HTTP or
  unreviewed install-script dependencies.
- Overrides are a last resort for transitive advisories that the current
  upstream release cannot fix. Each one needs a documented removal condition and
  a regression test that exercises the affected code path.

## Supported toolchain

| Tool | Supported | Notes |
| --- | --- | --- |
| Node.js | 24 (`.nvmrc`); `>=22 <27` | CI reads `.nvmrc`; Node 22 also passes locally. |
| npm | 11 (bundled with Node 24); `>=10 <12` | `engines.npm` is enforced by the prechecks and CI. |

Install once per checkout:

```sh
npm ci
npx playwright install chromium   # browser checks; CI installs with OS deps
```

## Reviewed overrides

`package.json` contains exactly these overrides. `npm run prechecks` fails if
the set changes without updating the policy and tests.

| Package | Forced | Upstream constraint | Why | Tested by | Remove when |
| --- | --- | --- | --- | --- | --- |
| `css-what` | `8.1.0` | `css-select@4.3.0` and `5.2.2`, `cheerio-select@2.1.0` and `svgo@3.3.5` -> `^6.0.1`/`^6.1.0` | GHSA-4x64-245j-54h4, GHSA-2xp8-p559-r942 and GHSA-9j36-46c5-8qff (moderate); fixed in `8.1.0`. Consumers only call `parse(selector)` and use exports that `8.1.0` keeps; parsed ASTs are identical for every selector form the site uses. | `scripts/css-what.test.mjs` drives cheerio -> cheerio-select -> css-select 5, pretty-error -> renderkid -> css-select 4 and svgo stylesheet parsing, and asserts each consumer resolves `8.1.0`; the local/preview/canonical production builds exercise the same chains. | Every consumer declares `css-what >=8.1.0`; verify with the same test. |
| `tinypool` | `2.1.2` | `@docusaurus/core@3.10.2` -> `^1.0.2` | GHSA-5gmw-xhrv-c9v3 and GHSA-85c8-ppgw-ccpr (critical); fixed in `2.1.2`. | Production build with `DOCUSAURUS_SSG_WORKER_THREADS=2` (forces the pool) and normal build. | `@docusaurus/core` declares `tinypool >=2.1.2`. |
| `serialize-javascript` | `7.1.4` | `copy-webpack-plugin@11.0.0` and `css-minimizer-webpack-plugin@5.0.1` -> `^6` | GHSA-5c6j-r48x-rmvq (high), GHSA-qj8w-gfj5-8c6v, GHSA-m5mm-p8h7-m29v; fixed in `7.1.3+`. | Production build (both plugins run in the build). | Both webpack plugins accept `serialize-javascript >=7.1.4`. |
| `websocket-driver` | `0.8.3` | `sockjs@0.3.24` and `faye-websocket@0.11.4` -> `^0.7.4` | Denial of service and message-corruption advisories fixed in `0.8.1+`; `sockjs@0.3.24` is the latest release and still pins `^0.7.4`, so upstream cannot fix it yet. | `scripts/websocket-driver.test.mjs` performs a real WebSocket handshake and echo through `faye-websocket`, the exact adapter `sockjs` uses. | `sockjs` (or its replacement) accepts `websocket-driver >=0.8.3`; verify with the same test. |
| `uuid` | `11.1.1` | `sockjs@0.3.24` -> `^8.3.2` (via `webpack-dev-server`) | GHSA-w5hq-g745-h8pq (moderate); `uuid@8` also deprecated. Fixed in `11.1.1`. | `docusaurus start` dev server and browser checks (sockjs/HMR path). | `sockjs`/`webpack-dev-server` update; or `uuid` is no longer a transitive dependency. |
| `parse5` | `8.1.1` | `cheerio@1.0.0-rc.12` and `cheerio@1.2.0` -> `^7`; `parse5-htmlparser2-tree-adapter@7.1.0` and `parse5-parser-stream@7.1.2` -> `^7` | GHSA-wp8c-jm64-5g84 (high) denial of service through incorrect low-surrogate pairing; fixed in `8.1.1`. The current Docusaurus and Cheerio releases still declare `^7`. | `scripts/parse5.test.mjs` resolves the override through the Docusaurus blog and local-search Cheerio chains, asserts `8.1.1`, and parses valid and malformed low-surrogate HTML; all three production builds exercise the same chains. | Every consumer declares `parse5 >=8.1.1`; verify with the same test. |

These overrides do not change the public website output. They replace only
build/dev transitive packages.

## Known deprecation (not a vulnerability)

`whatwg-encoding@3.1.1` is deprecated package-wide by its upstream. It is
transitive through the local-search plugin:

```text
@easyops-cn/docusaurus-search-local@0.55.3
  -> cheerio@1.2.0 -> encoding-sniffer@0.2.1 -> whatwg-encoding@3.1.1
```

The latest published `whatwg-encoding` is `3.1.1`; there is no fixed version.
It has no advisory in the audit. It is not removable without dropping local
search or replacing that upstream chain. Remove it when `cheerio` or
`encoding-sniffer` migrates; re-check the lock and notices at that time.

## Install lifecycle scripts

Only two lock entries declare install scripts, both reviewed:

| Package | Approval | Reason |
| --- | --- | --- |
| `core-js@3.51.0` | `allowScripts` exact pin | Postinstall prints funding/usage information; no network or privileged action. |
| `fsevents@2.3.3` | `allowScripts` exact pin | Optional macOS file-watching build; not installed on Linux/CI. |

npm 11.21+ records install-script approvals in `package.json.allowScripts`; the
approvals are pinned by package **and version**. `npm run prechecks` fails if an
install script appears without an exact approval or if an approval becomes stale.
The earlier npm 10 run did not enforce the policy but the same reviewed set is
validated by the prechecks.

## Third-party plugin review

The only third-party Docusaurus plugin is
`@easyops-cn/docusaurus-search-local@0.55.3` (local, offline search). It is
pinned and has no direct advisory, but it pulls `cheerio` -> `encoding-sniffer`
-> the deprecated `whatwg-encoding@3.1.1` and `lunr-languages` (MPL-1.1). These
costs are documented and reviewed rather than hidden. External Algolia search
was not adopted because the site intentionally has no external search/analytics
service and no uploaded documentation index. Re-evaluate the plugin when its
search/indexing chain updates or if a maintained first-party local-search option
becomes available.

## Audit remediation record

Baseline (committed `b6b1444`): 16 critical, 1 high, 6 moderate, 0 low
(23 audit entries; 6 unique advisories). After the reviewed overrides:
0 critical, 0 high, 0 moderate, 0 low.

2026-12-01: newly published advisories reintroduced 1 critical (`websocket-driver`
`<=0.8.0`) and 19 high results through the `webpack-dev-server` -> `sockjs` ->
`websocket-driver` chain; every high entry was a transitive consequence of that
one package. Adding the reviewed `websocket-driver@0.8.3` override restored
0 critical, 0 high, 0 moderate, 0 low with `@docusaurus/core` still pinned to its
latest published `3.10.2`. See
[`../design/evidence/website/remediation.md`](../design/evidence/website/remediation.md)
and the raw audit records beside it.

2026-12-10: newly published `css-what` advisories reintroduced 30 moderate
results in every transitive consumer (`css-select`, `cheerio`, `svgo`,
`cssnano`, `postcss-svgo`, `html-webpack-plugin`/`renderkid`, the `@svgr` and
Docusaurus packages and `@easyops-cn/docusaurus-search-local`). Adding the
reviewed `css-what@8.1.0` override restored 0 critical, 0 high, 0 moderate and
0 low with `@docusaurus/core` still pinned to its latest published `3.10.2`.
See [`../design/evidence/website/audit-2026-12-10.md`](../design/evidence/website/audit-2026-12-10.md).

2026-12-22: the newly published `parse5` advisory GHSA-wp8c-jm64-5g84
reintroduced 8 high results through both Cheerio chains (Docusaurus blog
content and local search). Adding the reviewed `parse5@8.1.1` override restored
0 critical, 0 high, 0 moderate and 0 low with `@docusaurus/core` and its official
plugins still aligned at `3.10.2`. See
[`../design/evidence/website/audit-2026-12-22.md`](../design/evidence/website/audit-2026-12-22.md).

## Removal procedure

When upstream releases fixed transitive dependencies:

1. Remove the relevant override from `package.json` and `REQUIRED_OVERRIDES` in
   `scripts/checks/dependencies.mjs`.
2. Run `npm install` to refresh the lock and `npm ci` from a clean tree.
3. Run `npm run prechecks` and the forced-worker build.
4. Update this table and the remediation evidence; keep the removal in the same
   reviewed change.

## Non-npm legacy archive assets

The reviewed legacy archive vendors three historical MIT-licensed browser scripts
(Popper 1.14.3, Bootstrap 4.1.3 and Mermaid 10.9.8) under
`legacy/vendor/` and `static/legacy/archive/assets/vendor/`. They are **not** npm
dependencies, are not installed into `node_modules`, and are not loaded by any new
page. They replace third-party CDN requests made by the original .NET pages so the
archive is self-contained. Exact source URLs, versions and SHA-256 values are in
`legacy/source.json`; per-file archive hashes are in
`legacy/archive-provenance.json`. Replacing or adding one requires a license
review, a pinned source URL and a recorded hash.
