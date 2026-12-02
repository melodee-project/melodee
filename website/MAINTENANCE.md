# Documentation maintenance contract

## Authority and ownership

| Topic | Source of truth | Website action |
| --- | --- | --- |
| Supported system deployment, backup, storage, operations | Distribution `docs/`, `versions.lock.json`, scripts and qualification evidence | Render guides directly; update in the same change. |
| Product concepts and navigation | Distribution `docs/site/` | Write readable summaries; link to authority. |
| API contract, authentication and capabilities | `api/openapi/v1/openapi.json` and `api/docs/` in this repository | Import the repository-local artifact and user docs; no independent contract. |
| CLI command syntax | `cli/` source and help/qualification in this repository | Link or import generated help from a verified binary when available. |
| Browser UI workflows | Auth UI / Admin UI user docs and real-browser evidence | Link to exact release docs; only document qualified flows. |
| Android, Auto, MeloAmp and compatibility | Respective released client and real-client evidence | Maintain compatibility matrix only when verified. |
| Legacy .NET | Pinned `melodee-net` archive | Preserve separately; do not remix legacy commands with current product. |

## Change triggers

A PR that changes a user-visible command, default/config key, environment or storage contract, endpoint, permission, login behavior, UI workflow, package name, image pin, supported platform, upgrade/recovery procedure, or release status must consider documentation impact. Make the authoritative docs update part of the same PR or explicitly record a cross-repo dependency and block the release until it lands. Review the user guide alongside the behavior change, not at the end of a release.

The website workflow builds every main PR/push (not just website paths). Its dependency-free `check` validates docs inventory, version/manifest coherence, pin format, brand hash, social asset agreement, API digest and legacy redirect metadata. Docusaurus fails on broken Markdown/internal routes; the post-build script verifies expected routes, logo base path and mapped redirect destinations. These checks do not prove external links, screenshots, accessibility, command execution or legacy archive link completeness; test those explicitly.

## Import the API artifact

`api/openapi/v1/openapi.json` in this repository is the authoritative API
artifact. Import it byte-for-byte:

```sh
# Run inside website/.
npm run import:api
npm run check
npm run build
```

The importer validates the JSON document and OpenAPI version, records the
SHA-256, contract version and operation/path counts, and copies the exact bytes.
Review and commit `reference/api-pin.json` and `static/reference/openapi.json`
together. `prepare.mjs` renders the operation reference from the recorded
artifact, so there is no follow-up manual copy. Component guides are recorded in
`components/manifest.json` (repository, `sourcePath` for bundled components or
full commit for external ones, source/output SHA-256, target slug, license,
reviewed status) and imported only through `npm run import:components`. Neither
importer uses git or the network.

## Dependency security

Dependency changes are security changes. The mandatory gate is `npm run prechecks`
from a clean `npm ci`; it must report zero critical, high, moderate and low
advisories across the complete tree. CI runs the committed lockfile and the same
gate before any Pages artifact can be uploaded.

- Do not add `npm audit` ignores, `--omit=dev`, forced upgrades or a regenerated
  lock to obtain a pass. Review the advisory, dependency chain, exposure and
  patched versions instead.
- Docusaurus core packages and official plugins remain on one exact version.
  Third-party plugins are reviewed for dependency and security overhead before
  adoption.
- New packages require a license decision in `licensing.json` and an entry in
  `THIRD-PARTY-NOTICES.md` when attribution or weak-copyleft notice applies.
- `package.json` overrides are limited to the documented set in
  [DEPENDENCY-SECURITY.md](DEPENDENCY-SECURITY.md). Each has a regression test and
  a removal condition; remove it when upstream accepts the fixed version.
- `whatwg-encoding@3.1.1` is a deprecated transitive of the local-search plugin
  with no newer published version. It has no advisory; remove it when
  `cheerio`/`encoding-sniffer` migrates.
- Dependabot updates `/website` npm dependencies in compatible Docusaurus groups
  and the repository's GitHub Actions. Major Docusaurus upgrades require owner
  review and a full migration, not an automatic merge.

Node 24 (`.nvmrc`) and npm 11 are primary; `engines` permits Node 22+ and npm
10+. CI uses `actions/setup-node` with the `.nvmrc` file and `npm ci`.

## Versioning and releases

Docusaurus versioning is enabled but no synthetic stable snapshot exists. When a qualified distribution tag is authorized, update release metadata and guide warnings/announcement in the same release workflow, verify the selected system, then run `npm run docs:version -- <distribution-version>` from `website/`. Commit generated version files and sidebars; review links and confirm the version switcher. The current navigation links intentionally point to development docs; when introducing the first historical snapshot, test version-aware navigation and update the release status/intro links if required. Do not conflate component CalVer or API SemVer with distribution versions. Do not modify an old published doc version to describe newer behavior except clearly marked corrections.

## Review checklist

- Verify example commands against the real implementation and relevant qualification results; explicitly mark unsafe or planned commands. No `latest` image substitution, TLS bypass, ad-hoc SQL or destructive volume recovery.
- Keep filenames/URLs stable. If renaming, provide a reviewed redirect without overwriting another page. Update `content-manifest.json` and `sidebars.js` together. Current inventory uses explicit Markdown paths; extending nested folders requires corresponding validation update and tests.
- Check desktop/mobile, dark/light, focus order, contrast, search results, diagrams, copy buttons, long tables, release and legacy links.
- Verify links against the project preview base (`/melodee/`) and canonical base (`/`). Build preview with `noIndex` enabled. Use no analytics, external search, fonts or live API calls without approval. Local search index must not index private material.
- Review generated output for secrets and unexpected files. Run full gates and document actual results. Audit dependencies and Actions versions/immutable SHA pinning according to the repository's CI policy before enabling deployment.
- Maintain an operator-approved community/Discord invitation link if supplied; do not invent one.

## Suggested release handoff

Every product release should record distribution version and commit, component artifact and contract pins, docs version, website build SHA, qualified commands, open limitations, migration/rollback instructions and the human decision for publication. Site docs cannot replace real deployment and security evidence.

## Component documentation imports

`components/content/` is generated presentation, not a second authority. The
authoritative sources are the user-facing files under this repository's `api/`,
`cli/`, `admin-ui/` and `auth-ui/` directories, plus the pinned external client
imports.

1. Edit the authoritative component source, not the generated copy. Do not
   change the external Android or MeloAmp imports; they are out of scope unless
   their own repositories are deliberately re-reviewed.
2. Add or adjust only user-facing `README.md`, `CHANGELOG.md` or `docs/` files in
   `scripts/import-components.mjs`. Never import `design/`, evidence, fixtures,
   generated clients or internal review packages.
3. Run the importer with no arguments:

   ```sh
   npm run import:components
   ```

4. Review `components/manifest.json` and the generated diff. The importer reads
   repository-local files, copies referenced images, rewrites relative links to
   imported guides or `https://github.com/melodee-project/melodee/blob/main/<sourcePath>/…`,
   records source and output SHA-256, and preserves the pinned external entries.
5. Update the status/compatibility statements in `../docs/site/components.md` and
   `scripts/import-components.mjs` when a component changes its release status.
   A version string or tag alone is not a distribution release claim.
6. Run `npm run check` and `npm run prechecks`. CI does not need sibling checkouts:
   it verifies the committed manifest hashes and generated copies offline.

## Legacy archive and URL preservation

`static/legacy/archive/` is the reviewed static export of the original
`melodee-net` Jekyll site. It is generated from `legacy/source.json`; do not edit
the output. Rebuilding needs a clean `melodee-net` checkout, Docker and network
access for the pinned `github-pages` bundle; prechecks do not need any of those.

```sh
npm run legacy:build -- --source /path/to/melodee-net
# Optionally record a fresh live sitemap (network required):
npm run legacy:build -- --source /path/to/melodee-net --sitemap /path/to/sitemap.xml
```

The build:

- verifies the checkout origin and exact 40-character commit;
- builds Jekyll 3.10.0 from the pinned source, not a copied deployment;
- rewrites root-absolute links to depth-relative paths so the archive works under
  both `/melodee/legacy/archive/` and `/legacy/archive/`;
- corrects the reused `melodee` repository name to `melodee-net` with the real
  `docs/` source path, and vendors the three old CDN scripts;
- injects the legacy-only banner, noindex, canonical archive URL and an
  installation warning that prevents confusing the .NET instructions with the new
  Rust installation;
- writes `legacy/archive-provenance.json` (per-file hashes),
  `legacy/url-inventory.json` (every sitemap/crawled URL, redirect, copied asset and
  documented exception) and `legacy/redirects.json` (reviewed HTML redirects).

Rules for future edits:

- Never add a redirect for `/` (the new home owns it), for a path the new site
  already serves, or for a destination outside `/legacy/archive/`. Record a
  collision as an exception with a reachable archive path and a visible link from
  `/legacy/`.
- Do not create HTML redirects for binary assets. The post-build step copies old
  `/assets/...` files to their original paths when there is no collision; otherwise
  document the exception.
- Every recorded sitemap URL must be covered by a redirect, a copy or an exception.
  `prepare.mjs`, `verify-build.mjs` and `scripts/legacy.test.mjs` fail closed.
- Keep historical release announcements, changelog and the
  `docs/historical-versions/` notice. Do not invent missing historical versions.
- Canonical builds are permitted only while the archive index, provenance hashes,
  reviewed inventory and redirect map all validate. A local canonical build is not
  a GitHub Pages deployment or domain approval.

## Canonical publication qualification

The mandatory `npm run prechecks` now runs local, GitHub Pages project-preview and
canonical builds when the archive is reviewed. It also proves that canonical mode
still refuses a missing archive. `verify-build.mjs` checks:

- required routes, brand assets, official favicons and social preview metadata;
- `noindex` for local/preview and canonical indexing for the custom domain;
- every redirect target under the archive, every copied asset and every collision;
- canonical `sitemap.xml` host/paths, exclusion of the archive and `robots.txt`.

Actual GitHub Actions execution, Pages environment approval, preview deployment
and domain/DNS changes remain owner-controlled and are not performed by these
local gates. Follow [CUTOVER.md](CUTOVER.md).
