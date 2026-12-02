# Publication qualification — local, Actions and live preview

Date: 2026-12-01 (America/Chicago)

## What passed locally

| Mode | Base path | Build | Links/anchors | Chromium |
| --- | --- | --- | --- | --- |
| local | `/` | PASS (21 routes) | 9,562 targets / 188 HTML files | PASS |
| GitHub Pages preview | `/melodee/` | PASS (21 routes, noindex) | 9,562 targets / 188 HTML files | PASS |
| canonical custom domain | `/` | PASS (21 routes, canonical indexing) | 9,562 targets / 188 HTML files | PASS |

The canonical build verified:

- `og:image` = `https://melodee.org/img/social-preview.png`;
- favicon links use `/img/favicon-32x32.png`, `/img/favicon-128x128.png` and
  `/img/apple-touch-icon-180x180.png`, all derived from committed official assets;
- no `robots noindex` meta;
- `sitemap.xml` contains `https://melodee.org` URLs, includes docs/components and
  excludes `/legacy/archive/`;
- `robots.txt` allows the site, disallows the archive and references the sitemap;
- 62 historical HTML redirects and 66 copied assets are present, with every
  destination under `/legacy/archive/`;
- the archive banner/install warning and 183-operation API reference render in
  Chromium; `/about/` meta-refresh reaches the archive and `/assets/css/main.css`
  serves the preserved legacy CSS;
- search returns docs and imported component content.

The preview build verified `noindex`, `/melodee/` base-path assets, preview
`og:image`, search, Mermaid, archive reachability and the same links.

## What passed on GitHub Actions and Pages

- Website workflow run [46673293925](https://github.com/melodee-project/melodee/actions/runs/46673293925)
  at commit `a0950dd2d956d7f38d6357bbdeb980835a3b1efa` completed successfully.
- The `verify` job installed Playwright Chromium, ran all 18 mandatory prechecks
  in 145.3s, built the preview artifact and uploaded it.
- The `deploy` job created the Pages deployment. Pages API reports
  `build_type: workflow` and URL `https://melodee-project.github.io/melodee/`.
- Read-only Playwright verification of the live preview passed:
  homepage/logo/metadata, `noindex`, preview `og:image`, 183 API operations,
  archive banner and .NET-only install warning, `/about/` archive redirect,
  48 search results, zero external requests and no same-origin 4xx.

## What is not qualified

- **Canonical cutover has not happened.** `melodee.org` still serves the legacy
  `melodee-net` Pages site (branch `main`, folder `/docs`, CNAME `melodee.org`).
  The new repository has no custom domain; its preview is the project Pages URL.
- **Distribution prechecks are not green.** Run `46673293638` failed in the nginx
  edge harness on `/var/log/nginx/error.log` permissions. The harness now passes
  `-e <disposable-prefix>/error.log`; a new run is required.
- Cross-version component compatibility (API 1.0.1 vs CLI/Admin/Auth 1.0.0
  declarations) remains unqualified.
- Owner visual acceptance beyond automated checks remains recommended.
- GHCR legacy tags were not inventoried (token lacks `read:packages`); no image
  was pulled or published.

## Owner-controlled next steps

1. Review and accept the archive, inventory and 7 documented exceptions.
2. Re-run the hardened distribution-prechecks workflow; confirm the nginx
   `-e` harness fix passes on Ubuntu 24.04.
3. Only after explicit approval, perform the canonical domain cutover and DNS/
   certificate checks. Roll back per `website/CUTOVER.md` section D on failure.
4. Upload `graphics/social/melodee-1280x640.png` manually as the repository social
   preview; keep the historical `melodee-net` mark.

No canonical domain, DNS record, component image or distribution release was
changed by this worktree. The preview Pages settings and deployment were
owner-configured and verified read-only.
