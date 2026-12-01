# Melodee documentation website

Docusaurus 3.10.2 / React / Node 24. GitHub Pages is the planned host. The official circular Spectrum logo is owner-supplied; `static/img/melodee-badge-original.webp` is the unmodified original.

## Local development

First apply the overlay to the distribution checkout. Follow [the overlay handoff](../WEBSITE-STARTER.md) to generate the initial npm lock. Once the lock is committed:

```sh
npm ci
npm run check
npm run start
npm run build
npm run serve
```

| Mode | URL / base path | Behavior |
| --- | --- | --- |
| `local` (default) | `http://localhost:3000/` | Development or local static preview; noindex. |
| `preview` | `https://melodee-project.github.io/melodee/` | Project Pages path, noindex. |
| `canonical` | `https://melodee.org/` | Public indexing and sitemap; blocked until reviewed legacy archive is present. |

Set `MELODEE_WEBSITE_MODE` for both build and serve. Production requires the Pages environment and deploy variables described in [CUTOVER.md](CUTOVER.md). No `CNAME` file is needed for Actions-based Pages.

## Source layout

- `../docs/` is the authoritative public guide content. Existing operator Markdown is used directly; `../docs/site/` provides product context and navigation. No duplicate generated copies to edit.
- `content-manifest.json`, `sidebars.js` — reviewed guide inventory and navigation. New guides must be registered in both.
- `src/pages/` — home, release status, legacy, and API artifact inventory; `src/css/` — initial Spectrum Carbon theme.
- `src/generated/` — ignored generated metadata, derived from repository VERSION and manifest. Never edit by hand.
- `blog/` — date-stamped project news; not a substitute for release records.
- `reference/api-pin.json` — explicit import provenance. `static/reference/openapi.json` only exists after an approved pinned import.
- `legacy/redirects.json` — pending until archive, old URL inventory and destination map are reviewed. `static/legacy/archive/` is intentionally absent from this starter.
- `static/img/` — exact original badge, resized WebP, favicon and social preview. `../graphics/social/` is the uploadable copy.
- `scripts/` — fail-closed validation, provenance, redirect generation and output checks.

See [MAINTENANCE.md](MAINTENANCE.md) and [AGENTS.md](AGENTS.md) before editing. Use [CUTOVER.md](CUTOVER.md) for deployment. Evidence is in [VERIFICATION.md](VERIFICATION.md).
