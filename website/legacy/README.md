# Legacy Melodee archive provenance

This directory records the reviewed preservation of the original C#/.NET
documentation from `melodee-project/melodee-net`. The generated website output is
`static/legacy/archive/`; nothing here authorizes publication or an in-place
migration.

## Source

| Item | Value |
| --- | --- |
| Repository | `melodee-project/melodee-net` |
| Exact commit | `82f2d53eca65c60483bf9a59f77da137181d381d` (2026-07-11) |
| Documentation path | `docs/` (Jekyll 3.10.0, GitHub Pages legacy build) |
| Public origin | `https://melodee.org` |
| Legacy Pages source | branch `main`, folder `/docs` |
| Legacy CNAME | `melodee.org` |
| Recorded sitemap | 59 URLs, fetched 2026-12-01, SHA-256 `e5701a5f…` |
| Historical tags | 1.7.6, 1.8.0, 2.0.0, 2.0.1, 2.1.0, 2.1.4, 2.2.0 |

`source.json` is the machine-readable record. The source repository was inspected
read-only and was not modified.

## Files

| File | Purpose |
| --- | --- |
| `source.json` | Source commit, Pages/DNS behavior, sitemap URL list, releases, external-link checks and vendored-asset record. |
| `url-inventory.json` | Every reviewed historical URL plus redirect/copy action, documented exceptions and normalization notes. |
| `redirects.json` | Reviewed HTML redirect map consumed by the static build. |
| `archive-provenance.json` | Per-file SHA-256 and byte counts for the generated archive, transforms applied and vendored assets. |
| `vendor/` | Pinned historical Popper 1.14.3, Bootstrap 4.1.3 and Mermaid 10.9.8 scripts plus the Latin Open Sans faces, stored locally. Open Sans is embedded into the archived CSS so pages make no third-party font/script requests. |

## Historical content note

The archived homepage reproduces the original project's public demo credentials. They
are historical public documentation for a demo that was already published; they
are not credentials for this distribution, any current system or any support
account. Do not reuse them, and do not treat the demo host as available.

## Releases, downloads and packages

The seven legacy GitHub releases (1.7.6 through 2.2.0) have no attached binary
assets. Historical distribution used container images. The GHCR package namespace
`ghcr.io/melodee-project/melodee` is preserved but was **not inventoried**: the
preparation token lacks `read:packages` and anonymous token exchange was refused.
No image was pulled, retagged or published, and this distribution does not reuse
the old namespace. Recorded in `source.json`.

## Asset licensing note

The archive preserves original legacy CSS, fonts, favicons, images and release
artwork unmodified. Those files retain their upstream licenses; the repository's
MIT license does not relicense them. Vendored browser scripts are recorded in
`THIRD-PARTY-NOTICES.md`. This archive does not imply trademark clearance for the
historical Melodee artwork.

## Review scope

The reviewed inventory covers the recorded sitemap, all crawled legacy pages and
release announcements, archive assets, external references and known broken
historical URLs. Every sitemap URL has an explicit redirect, copied asset or
exception. Historical implementation documentation redirects to
`/legacy/archive/…`; none of it is mapped to a new Rust guide.

Documented exceptions:

- `/` — the new product home; the original homepage remains at
  `/legacy/archive/`.
- `/search/` — the new site owns local documentation search; the legacy lunr
  search remains at `/legacy/archive/search/`.
- `/404.html` — the new site owns the 404 page.
- `/sitemap.xml`, `/robots.txt` — the new site owns them.
- Two legacy favicon URLs that returned 404; archive references are corrected to
  the files that exist. No redirect is invented for a URL that never served a
  file.

The old version menu advertised `/docs/Archive/<version>/` for 1.7.0–2.2.0, but
the deployed site returned 404 for those paths. The archive consolidates the
surviving release information at `/legacy/archive/docs/historical-versions/`
rather than fabricating missing version trees. The release announcements and
archived changelog remain the substantive historical record.

## Exceptions and behavior that cannot be preserved exactly

- Static GitHub Pages hosting has no server-side per-route HTTP 301. Redirects are
  HTML meta-refresh pages with a visible fallback link and canonical target.
- Slashless legacy URLs relied on GitHub Pages trailing-slash normalization; the
  archive uses canonical trailing-slash URLs.
- Query strings are not carried by static redirect pages. The archived search page
  still reads `?q=` when opened directly.
- `www.melodee.org` and `http://` redirected to the apex; the apex remains the
  canonical origin.
- `https://twitter.com/sphildreth` returned 404 during review. It remains as a
  historical footer link with no availability claim.
- `https://demo.melodee.org/` was unreachable from the preparation environment; it
  is preserved as a historical external reference with no availability claim.

## Commands

```sh
# Rebuild the archive from a clean pinned checkout (Docker + network for gems).
npm run legacy:build -- --source /path/to/melodee-net

# Optionally refresh the recorded live sitemap at the same time.
npm run legacy:build -- --source /path/to/melodee-net --sitemap /path/to/sitemap.xml
```

`npm run prechecks` verifies the committed archive, every provenance hash, the URL
inventory, redirect safety and archive links offline. It does not contact the
legacy deployment.
