# Legacy .NET documentation preservation

> **Historical record (pre-consolidation).** This evidence describes the
> multi-repository layout that was replaced on 2026-12-01 by the consolidated
> `melodee-project/melodee` repository. Paths such as `../melodee-api/` now map to
> `api/`, `admin-ui/`, `auth-ui/` and `cli/` in this repository. It is retained as
> engineering evidence, not as current instructions.


Date: 2026-12-01 (America/Chicago)

## Source

| Item | Value |
| --- | --- |
| Repository | `melodee-project/melodee-net` |
| Exact commit | `82f2d53eca65c60483bf9a59f77da137181d381d` |
| Commit date | 2026-07-11T22:59:39-05:00 |
| Site path | `docs/` (Jekyll 3.10.0, GitHub Pages legacy builder) |
| Public origin | `https://melodee.org` |
| Legacy Pages source | `main` / `docs`; CNAME `melodee.org` |
| Recorded sitemap | 59 URLs, SHA-256 `e5701a5fcd890e1385531390d5456b60ed700800d8ed4f925c6a6aca46cbf0a5` |

The seven legacy GitHub releases have no attached binary assets. The old GHCR
namespace is preserved but was not inventoried because the preparation token
lacks `read:packages` and anonymous token exchange was refused; no image was
pulled, retagged or published. This is recorded in `website/legacy/source.json`.

The source was cloned read-only into an ignored working directory. It was built
from `git archive <commit> docs`, not from a copied deployment or a dirty
worktree. No sibling repository was modified.

## Output

`website/static/legacy/archive/` contains 126 files (11,251,337 bytes) built from
the pinned commit and post-processed for dual base paths. `website/legacy/`
records:

- `source.json` — commit, Pages/DNS behavior, sitemap URL list, releases, external
  link checks and vendored assets;
- `url-inventory.json` — 128 reviewed decisions (62 HTML redirects, 66 copied
  assets/files) and 7 documented exceptions;
- `redirects.json` — reviewed HTML redirect map;
- `archive-provenance.json` — per-file SHA-256 and transform record;
- `vendor/` — Popper 1.14.3, Bootstrap 4.1.3 and Mermaid 10.9.8 pinned locally.

## Preservation measures

- Original Jekyll branding, navigation, files and release announcements remain.
- Every archived page carries a visible banner identifying the original C#/.NET
  implementation and explaining that there is no direct in-place migration.
- Installation pages carry a second legacy-only warning and link to the current
  installation guide; the old commands cannot be mistaken for the Rust install.
- Root-absolute links were rewritten to depth-relative paths so the archive works
  at both `/legacy/archive/` and `/melodee/legacy/archive/`.
- Obsolete `github.com/melodee-project/melodee` references were corrected to
  `melodee-net` with the real `docs/` source path. Old GHCR references remain
  historical; no new image uses that namespace.
- Three CDN scripts were vendored at pinned versions and the original Google
  Fonts Open Sans import was replaced with embedded Latin WOFF2 faces, so archived
  pages make no third-party script or font requests. A Chromium request audit of
  `/legacy/archive/` recorded zero external requests.
- Historical release tags 1.7.6–2.2.0 are recorded; the version menu paths that
  returned 404 are consolidated at `docs/historical-versions/` rather than
  fabricated.

## URL decisions and exceptions

All 59 recorded sitemap URLs have a redirect, copy or explicit exception. The
inventory covers crawled pages, four release announcements, assets, the feed and
known broken historical URLs. Exceptions: `/`, `/search/`, `/404.html`,
`/sitemap.xml`, `/robots.txt` and two favicon URLs that never served files. See
`website/legacy/README.md` and `website/legacy/url-inventory.json`.

## Verification

- `node scripts/legacy.test.mjs` validates provenance, sitemap coverage, redirect
  safety, archive branding/noindex/install warnings and link rewriting.
- `npm run prechecks` verifies every archive hash, inventory/redirect coherence,
  build output links and the canonical gate.
- No publication, deployment, DNS or Pages change was performed.
