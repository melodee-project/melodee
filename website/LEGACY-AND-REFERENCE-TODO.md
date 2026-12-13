# Follow-up acceptance register

| ID | Deliverable | Status |
| --- | --- | --- |
| W-01 | npm lock, license/advisory review, full build under Node 24 | Closed: lock committed, audit 0 across the full tree, clean `npm ci`, local/preview builds and browser gate pass. See `../design/evidence/website/`. |
| W-02 | Browser/keyboard/visual regression, light/dark, mobile, local search, Mermaid, project base URL | Closed for local, preview, canonical and the live project preview, including the legacy archive, component docs and the then-imported 183-operation 1.0.1 API reference (historical; the current 1.7.0 pin renders 287 operations). Owner visual acceptance remains recommended. |
| W-03 | Real exact API artifact import and rendered operation reference | Closed: imported the repository-local `api/openapi/v1/openapi.json` artifact with recorded SHA-256; the current pin is contract 1.7.0 (234 paths / 287 operations / 126 administrative operations / 363 schemas), rendered as a static reference with generated-reference tests. The original 2026-12-01 closure recorded the 1.0.1/183-operation artifact. |
| W-04 | Pinned curated component guide import/provenance | Closed: six components, 42 deterministic imported pages, bundled source paths and external commits with source/output hashes in `components/manifest.json`; internal design/evidence excluded. |
| W-05 | Complete legacy static archive, old URLs, redirect/crawl evidence | Closed locally: pinned `melodee-net` archive, 128 URL decisions (62 redirects, 66 copied assets), 7 documented exceptions, per-file provenance and link/banner tests. Owner review remains required before publication. |
| W-06 | Configure Actions Pages preview and verify deployment environment | Closed by owner: Pages source Actions, `github-pages` branch policy, `MELODEE_WEBSITE_MODE=preview`, `MELODEE_WEBSITE_DEPLOY=true`. Run `46673293925` passed 18 checks and deployed `https://melodee-project.github.io/melodee/`; live read-only verification passed. |
| W-07 | Owner-approved domain cutover and rollback rehearsal | Open; local canonical build and build-order rollback rehearsal pass, but DNS/Pages cutover is not performed. |
| W-08 | GitHub social preview and organization branding settings | Open; upload-ready image and official favicon set supplied; owner must upload/change settings. |
| W-09 | Release version snapshot, version switcher and compatibility matrix | Partially addressed: component status/compatibility matrix published; no qualified distribution release snapshot exists, so no version snapshot or switcher was fabricated. |
| W-10 | Component-specific social variants, approved Discord link | Optional, owner review. |
| W-11 | GitHub Actions execution and real Pages qualification | Website workflow: closed — run `46673293925` passed and deployed the preview. Distribution prechecks: open — runs `46673293638` and `46676798015` failed in the nginx edge tests on `/var/log/nginx/error.log` permissions. The first `-e`-only fix was insufficient; the harness now rewrites both the early and server-level log paths into the disposable prefix. The four edge tests and `do-prechecks.py --require-nginx` pass as a non-root Ubuntu 24.04 user; a new run is required. |
| W-12 | Cross-version API/client compatibility reconciliation | Historical (recorded 2026-12-01 as API 1.0.1 vs component 1.0.0 declarations). Superseded by the 1.7.0 re-pin: every bundled client vendors the same 1.7.0 artifact, and component images are pinned by digest in `versions.lock.json`. Compatibility with earlier contracts remains unqualified, not waived. |

Do not report any open item as complete merely because the scaffold or documentation exists.
Agent changes should reference this register and attach evidence to the distribution's
`design/evidence/`.
