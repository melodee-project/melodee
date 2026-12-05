# Agent instructions — Melodee website

These instructions supplement (never supersede) root repository rules. Scope: website, `docs/site/`, and all documentation changes that affect published pages.

## Dependency security (mandatory)

- Every website change runs `npm ci` from the committed lock and then
  `npm run prechecks`; zero critical, high, moderate or low advisories are
  accepted across the full tree. Do not suppress audits, exclude development
  dependencies, run `npm audit fix --force` or regenerate the lock in CI.
- Docusaurus core packages and official plugins stay version-aligned. New
  dependencies require advisory and license review, an entry in
  `licensing.json`/`THIRD-PARTY-NOTICES.md` when relevant, and a committed lock.
- Overrides are permitted only as documented in `DEPENDENCY-SECURITY.md`, with
  a regression test and a removal condition. No Git, file, HTTP or unreviewed
  lifecycle-script dependencies.
- Node 24 / npm 11 are the primary toolchain (`.nvmrc`, `engines`) and CI uses
  the committed lockfile without silently regenerating it.

## Non-negotiable

- Inherit the root architectural governance: read the authoritative
  [ADR policy and complete index](../design/ADR/README.md) and the relevant
  records before changing architecture-affecting website or documentation
  content. Never create an ADR directory, component index or parallel numbering
  scheme under `website/`; record any required decision directly in the single
  flat `design/ADR/` directory through the root workflow.

- Respect existing `docs/` user-facing vs `design/` engineering/evidence convention. Do not publish `design/` automatically, secrets, real media metadata, credentials, local diagnostics, or unreleased private configuration.
- The official circular logo is `static/img/melodee-badge-original.webp`, supplied by the owner. Preserve its exact seven-bar shape, orientation, palette and ring. Do not generate a substitute equalizer, invert bar heights or alter the badge. Scaling for display is allowed. No unrelated design systems or theme rebrands.
- `versions.lock.json` and `VERSION` are authoritative for displayed distribution metadata. API, CLI and UI releases remain independently versioned. A source version, digest declaration, tag or successful synthetic test alone does not establish supported installation.
- Edit original Markdown under `docs/`, not generated copies. Use stable URLs and clear cross-links. Follow Track/Release/Artist/Storage Volume terminology. Separate verified behavior, proposed behavior and unqualified candidates.
- The API component (`api/`) owns OpenAPI, error semantics, auth scopes/capabilities and compatibility operations. Import the repository-local artifact with a recorded SHA-256. Never hand-edit vendored JSON or infer commands, API paths or auth flows from old C# docs.
- Do not move or remove legacy docs, domain mapping, historical GitHub releases or GHCR packages. No in-place migration claims. Keep the `melodee-net` project distinct.
- No live publishing, domain transfer, repository settings change, tag creation, commit or push unless explicitly authorized. A successful build is not permission to deploy.

## Every change

1. Read affected root docs, API/component contracts, manifest and relevant design evidence. Determine whether the public documentation changes.
2. Update authoritative documentation and affected `docs/site/`, sidebar/content manifest, release status inputs or blog only as needed. Avoid unnecessary content duplication.
3. Review commands, paths, version pins, prerequisites, security constraints, links, accessibility and availability statements. Use actual current code and fixtures, not assumptions.
4. Run `npm run check` and the mandatory `npm run prechecks` in website. For changes to routing or deployment also run `MELODEE_WEBSITE_MODE=preview npm run build`. Canonical requires legacy gate. Test visual/interactive changes on actual browser at narrow and wide viewports, both color modes, with keyboard-only navigation and search.
5. Report exact source revision, files changed, tests and outcomes, browser evidence, gaps, release impact and any owner decisions needed. Never label skipped checks as passes.

For release snapshots and downstream documentation sync see `MAINTENANCE.md`. For domain/legacy changes see `CUTOVER.md`. No dependencies without a reviewed pinned version, license/advisory review and committed lockfile. Do not hide vulnerabilities via forced npm upgrades or change build checks merely to obtain a pass.

## Legacy archive, component imports and the API reference

- `static/legacy/archive/` is generated from the exact `melodee-net` commit recorded
  in `legacy/source.json`. Never hand-edit archived HTML, CSS or vendor files.
  Rebuild with a clean checkout and Docker:
  `npm run legacy:build -- --source /path/to/melodee-net [--sitemap /path/to/sitemap.xml]`.
  The build rewrites links to depth-relative paths for both `/` and `/melodee/`,
  corrects the reused repository name, vendors the three historical CDN scripts,
  injects the legacy banner/install warning and writes `legacy/archive-provenance.json`,
  `legacy/url-inventory.json` and `legacy/redirects.json`.
- Every historical public URL needs an explicit redirect, copied asset or documented
  exception in `legacy/url-inventory.json`. Historical implementation documentation
  must map under `/legacy/archive/`, never to a semantically different new guide.
  Do not add a redirect that collides with a new route; document the collision and
  keep the archived page reachable through `/legacy/`. Canonical builds fail closed
  when the inventory, provenance hashes or archive are missing or stale.
- `static/legacy/archive/assets/` is preserved both in the archive and at the old
  `/assets/...` paths by the post-build copy step where there is no collision. Do
  not replace old binary assets with HTML redirect pages.
- `components/content/` is generated from repository-local component docs by
  `npm run import:components`. Edit the authoritative `README.md`, `CHANGELOG.md` or
  `docs/` source under `api/`, `cli/`, `admin-ui/` or `auth-ui/`, not the generated
  copy. `components/manifest.json` records repository, bundled `sourcePath` or
  external full commit, source and output SHA-256, target slug and imported assets.
  Import user-facing files only; never import `design/`, evidence, fixtures or
  internal review packages. `components/sidebar.js` is derived from the manifest.
- `reference/api-pin.json` and `static/reference/openapi.json` are imported together
  from the repository-local `api/openapi/v1/openapi.json` with a recorded SHA-256.
  `prepare.mjs` regenerates the static rendered reference and fails on
  provenance/version drift. Never hand-edit the vendored JSON or infer routes from
  legacy C# documentation.
- Official favicons are exact copies of `graphics/icons/{icon.ico,32x32.png,128x128.png}`;
  the apple-touch icon is a reviewed 180×180 scale of the official badge on white.
  `prepare.mjs` fails if the favicon copies drift from `graphics/`.
- Local qualification now includes a real canonical build, link/anchor checks and
  Chromium archive/search/Mermaid checks. A local canonical pass is **not** GitHub
  Actions execution, a Pages deployment or owner approval for domain cutover.
