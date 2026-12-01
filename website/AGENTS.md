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

- Respect existing `docs/` user-facing vs `design/` engineering/evidence convention. Do not publish `design/` automatically, secrets, real media metadata, credentials, local diagnostics, or unreleased private configuration.
- The official circular logo is `static/img/melodee-badge-original.webp`, supplied by the owner. Preserve its exact seven-bar shape, orientation, palette and ring. Do not generate a substitute equalizer, invert bar heights or alter the badge. Scaling for display is allowed. No unrelated design systems or theme rebrands.
- `versions.lock.json` and `VERSION` are authoritative for displayed distribution metadata. API, CLI and UI releases remain independently versioned. A source version, digest declaration, tag or successful synthetic test alone does not establish supported installation.
- Edit original Markdown under `docs/`, not generated copies. Use stable URLs and clear cross-links. Follow Track/Release/Artist/Storage Volume terminology. Separate verified behavior, proposed behavior and unqualified candidates.
- The API repository owns OpenAPI, error semantics, auth scopes/capabilities and compatibility operations. Only import from an exact committed revision and verified SHA-256. Never hand-edit vendored JSON or infer commands, API paths or auth flows from old C# docs.
- Do not move or remove legacy docs, domain mapping, historical GitHub releases or GHCR packages. No in-place migration claims. Keep the `melodee-net` project distinct.
- No live publishing, domain transfer, repository settings change, tag creation, commit or push unless explicitly authorized. A successful build is not permission to deploy.

## Every change

1. Read affected root docs, API/component contracts, manifest and relevant design evidence. Determine whether the public documentation changes.
2. Update authoritative documentation and affected `docs/site/`, sidebar/content manifest, release status inputs or blog only as needed. Avoid unnecessary content duplication.
3. Review commands, paths, version pins, prerequisites, security constraints, links, accessibility and availability statements. Use actual current code and fixtures, not assumptions.
4. Run `npm run check` and the mandatory `npm run prechecks` in website. For changes to routing or deployment also run `MELODEE_WEBSITE_MODE=preview npm run build`. Canonical requires legacy gate. Test visual/interactive changes on actual browser at narrow and wide viewports, both color modes, with keyboard-only navigation and search.
5. Report exact source revision, files changed, tests and outcomes, browser evidence, gaps, release impact and any owner decisions needed. Never label skipped checks as passes.

For release snapshots and downstream documentation sync see `MAINTENANCE.md`. For domain/legacy changes see `CUTOVER.md`. No dependencies without a reviewed pinned version, license/advisory review and committed lockfile. Do not hide vulnerabilities via forced npm upgrades or change build checks merely to obtain a pass.
