# Documentation maintenance contract

## Authority and ownership

| Topic | Source of truth | Website action |
| --- | --- | --- |
| Supported system deployment, backup, storage, operations | Distribution `docs/`, `versions.lock.json`, scripts and qualification evidence | Render guides directly; update in the same change. |
| Product concepts and navigation | Distribution `docs/site/` | Write readable summaries; link to authority. |
| API contract, authentication and capabilities | `melodee-api` exact committed OpenAPI and user docs | Link or import reviewed pinned artifacts; no independent contract. |
| CLI command syntax | `melodee-cli` exact released source and help/qualification | Link or import generated help from verified binary when available. |
| Browser UI workflows | Auth UI / Admin UI user docs and real-browser evidence | Link to exact release docs; only document qualified flows. |
| Android, Auto, MeloAmp and compatibility | Respective released client and real-client evidence | Maintain compatibility matrix only when verified. |
| Legacy .NET | Pinned `melodee-net` archive | Preserve separately; do not remix legacy commands with current product. |

## Change triggers

A PR that changes a user-visible command, default/config key, environment or storage contract, endpoint, permission, login behavior, UI workflow, package name, image pin, supported platform, upgrade/recovery procedure, or release status must consider documentation impact. Make the authoritative docs update part of the same PR or explicitly record a cross-repo dependency and block the release until it lands. Review the user guide alongside the behavior change, not at the end of a release.

The website workflow builds every main PR/push (not just website paths). Its dependency-free `check` validates docs inventory, version/manifest coherence, pin format, brand hash, social asset agreement, API digest and legacy redirect metadata. Docusaurus fails on broken Markdown/internal routes; the post-build script verifies expected routes, logo base path and mapped redirect destinations. These checks do not prove external links, screenshots, accessibility, command execution or legacy archive link completeness; test those explicitly.

## Import exact API artifact

First resolve the API downstream handoff's inconsistent revision/digest examples against the authoritative commit. Use `git show` on the approved commit and calculate its SHA-256 independently; compare the reviewed handoff. Then:

```sh
# Run inside website/; placeholders are deliberate, never guesses.
npm run import:api -- /path/to/melodee-api FULL_40_CHARACTER_COMMIT REVIEWED_64_CHARACTER_SHA256
npm run check
npm run build
```

The importer verifies local origin, exact commit, artifact bytes, OpenAPI major format and version; no network, no sibling edits. Review and commit `reference/api-pin.json` and `static/reference/openapi.json` together. It is a static JSON reference inventory in this initial site; a full rendered operation browser is follow-up work. Pin all future imported component guides in an explicit provenance manifest (repository, full commit, path, SHA-256, target URL, license, reviewed release relationship). No unattended pulls of sibling `main` during a site build. The initial site links to authorities instead of copying unreviewed component pages.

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
