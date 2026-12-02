# GitHub Pages publication, cutover and rollback

## Status 2026-12-01 — COMPLETE: melodee.org serves the Docusaurus site

`https://melodee.org` and `https://www.melodee.org` now serve the Docusaurus
website from this repository, published by the `website.yml` workflow, with a
verified custom domain, an approved certificate and HTTPS enforced.

| Item | State |
| --- | --- |
| Apex / `www` | `https://melodee.org/` 200 (Docusaurus 3.10.2); `www` 301 → apex; HTTP 301 → HTTPS |
| Certificate | Let's Encrypt for `melodee.org` + `www.melodee.org`, `approved`, valid to 2027-01-02 |
| `melodee` Pages | `cname: melodee.org`, `build_type: workflow`, `protected_domain_state: verified`, `https_enforced: true` |
| `melodee-net` Pages | `cname: null`, `build_type: legacy`, status `built`, still published at `https://melodee-project.github.io/melodee-net/` |
| Variables | `MELODEE_WEBSITE_MODE=canonical`, `MELODEE_WEBSITE_DEPLOY=true` |
| Deployment | `8203325509` at `4cceec8f2b8c2cfa16871262b9dc7e4cd3529ec7`, from run [46702782916](https://github.com/melodee-project/melodee/actions/runs/46702782916) |
| Verification | **46/46** canonical hosted checks, 128/128 historical URLs, zero console or same-origin errors |

Every future push to `main` deploys the canonical site automatically. Completion
evidence, including the failed-and-rolled-back first attempt, is in
[`design/evidence/website/cutover-completion-2026-12-01.md`](../design/evidence/website/cutover-completion-2026-12-01.md).

The sections below are kept as the reproducible setup and recovery record.
## A. Project preview (already configured and verified)

The owner completed the preview setup described below; this section remains the
reproducible procedure and verification checklist. Keep the legacy Pages site,
custom domain and DNS untouched.

1. Confirm the new repository is the intended `melodee-project/melodee`, and the
   owner has approved the commit to publish. Do not deploy a pull request.
2. **Settings → Pages → Build and deployment → Source: GitHub Actions.** Leave
   **Custom domain** empty. Do not add a `CNAME` file: Actions-based Pages uses
   the setting, not a file.
3. If the organization has not already verified `melodee.org` under
   **Organization Settings → Pages** (domain verification), do that before any
   preview or domain work. Keep the verification TXT record.
4. **Settings → Environments → `github-pages`:** allow only `main`, add the
   owner/reviewers, and keep the environment protected. The workflow's `deploy`
   job already targets this environment.
5. **Settings → Secrets and variables → Actions → Variables:**
   - `MELODEE_WEBSITE_MODE=preview`
   - `MELODEE_WEBSITE_DEPLOY=true` only after owner approval.

   Do not set `MELODEE_WEBSITE_MODE=canonical` yet. The workflow never deploys
   pull requests or arbitrary branches.
6. Run **Actions → Website quality and Pages → Run workflow** on `main`. The job
   runs `npm ci`, Chromium, the full `npm run prechecks` (including the canonical
   build) and then uploads/deploys the preview artifact.
7. Verify the exact URL reported by the deployment (normally
   `https://melodee-project.github.io/melodee/`, but use the Actions environment
   output if organization routing differs):
   - homepage, logo, CSS/JS, light/dark toggle, mobile layout;
   - docs, components, API reference, releases, legacy landing, blog, search;
   - Mermaid rendering and keyboard focus;
   - `/legacy/archive/` and `/legacy/archive/installing/` show the legacy banner
     and install warning;
   - a sample redirect such as `/about/` reaches the archive;
   - `noindex` is present and the preview is not indexed;
   - no console errors, failed assets or mixed canonical URLs.
8. Record the deployment URL, workflow run id, commit SHA and screenshot evidence
   in `../design/evidence/website/`.

If the published URL differs from `/melodee/`, update and test
`site-settings.cjs` rather than guessing. Do not change the canonical `url`.

**Verification status:** preview steps 1–8 were completed by the owner and
read-only verified on 2026-12-01 from run `46673293925` at `a0950dd…`. The live
URL is `https://melodee-project.github.io/melodee/`; it is `noindex` and has no
custom domain.

## B. Legacy archive, URL preservation and owner review

The archive and map are already prepared; this section is the acceptance record
and the rules for future changes.

1. Source pinned to `melodee-net` `82f2d53…`; `legacy/source.json` records the
   public origin, CNAME, Jekyll version, GitHub Pages source, 59-URL sitemap and
   historical releases.
2. `static/legacy/archive/` is a reviewed static build under `/legacy/archive/`.
   It preserves the original Jekyll branding and release announcements, is clearly
   marked as the original C#/.NET implementation, and cannot be mistaken for the
   new Rust installation.
3. `legacy/url-inventory.json` records every sitemap/crawled URL, release post,
   asset and known broken historical URL with a redirect, copy or documented
   exception. `legacy/redirects.json` contains the reviewed HTML redirects.
4. Historical implementation documentation maps to `/legacy/archive/…`; it is not
   redirected to unrelated Rust guides. The old `/docs/Archive/<version>/` URLs
   returned 404 on the live site and are consolidated into
   `/legacy/archive/docs/historical-versions/`; they are not invented pages.
5. Documented exceptions that cannot be preserved without overwriting new content:
   - `/` — new product home (old homepage remains at `/legacy/archive/`);
   - `/search/` — new local documentation search (old lunr search remains at
     `/legacy/archive/search/`);
   - `/404.html` — new site 404;
   - `/sitemap.xml`, `/robots.txt` — new site owns them;
   - two legacy favicon URLs that returned 404; archive links are corrected to the
     files that actually exist.
6. Old `/assets/…` files are copied to their original paths where they do not
   collide, so historical CSS, images, fonts and favicons keep working. Slashless
   URLs rely on GitHub Pages path normalization; query strings are not carried by
   static redirect pages. See the inventory's `normalization` notes.
7. Do not decommission the old deployment until the owner accepts the archive and
   the preview. Keep `melodee-net` releases, tags, issues and old GHCR packages.

## C. Transfer the canonical domain (automated)

The transfer is implemented by `scripts/pages-cutover.mjs`. It is resumable,
fail-closed and bounded: it persists captured state before touching production and
rolls back automatically on any failure. Run it only after the domain gate in the
status section is open.

```sh
npm run cutover:preflight        # read-only: captures state and checks the gate
npm run cutover -- --confirm     # transfer, deploy, certificate, verification
npm run cutover:verify           # re-run the 38 hosted checks at any time
```

What the cutover does, in order:

1. Captures both Pages configurations, both variable sets, both `main` SHAs, the
   legacy `docs/CNAME` blob and the DNS records into
   `.prechecks/cutover-state.json`, and refuses to continue unless the domain is
   verified (Pages `protected_domain_state: "verified"`, corroborated by the
   challenge TXT found through the local resolver or DNS-over-HTTPS), the legacy
   site is live, and the preview is `noindex` and healthy.
2. Sets `MELODEE_WEBSITE_DEPLOY=false` and waits for in-flight runs to drain, so
   no preview deployment can race the canonical one.
3. Sets `MELODEE_WEBSITE_MODE=canonical` and `MELODEE_WEBSITE_DEPLOY=true`,
   dispatches `website.yml` on `main`, identifies the run created by that
   dispatch for the exact `main` SHA, and watches it with `--exit-status`. It
   refuses to continue unless the `verify` **and** `deploy` jobs both succeeded
   and a `github-pages` deployment exists for that SHA. Publishing the canonical
   artifact **before** the move means the apex never serves the preview build
   with `/melodee/` base paths.
4. Removes the custom domain from `melodee-net` with the documented Pages API and
   immediately re-reads the legacy configuration to confirm the removal.
5. Assigns `melodee.org` to `melodee` and requires
   `protected_domain_state == "verified"` (inherited from the organization
   verification); anything else triggers rollback while the window is still
   seconds wide.
6. Removes `docs/CNAME` from the legacy branch with a dedicated commit **only
   after** the legacy Pages site no longer owns the domain, so a later legacy
   build cannot reclaim it. The legacy repository, releases and packages stay
   intact.
7. Waits until `https://melodee.org/` actually serves the canonical Docusaurus
   document with a working app bundle (bounded to 15 minutes; immediately after
   the move the edge can still serve the previous site), verifies the
   certificate is `approved` for both hostnames, enables **Enforce HTTPS** if it
   is not already on, and runs
   `scripts/hosted-check.mjs --mode canonical` against `https://melodee.org`,
   which verifies canonical metadata, sitemap, `robots.txt`, no `noindex`, no
   leaked `/melodee/` base paths, HTTP→HTTPS and `www`→apex redirects, every one
   of the 128 historical URLs, search, Mermaid, the archive, the API reference
   and a clean browser console.

Manual fallback (if the automation cannot run) is the documented API sequence:
pause `MELODEE_WEBSITE_DEPLOY`; `PUT {"cname":null}` on `melodee-net`; `PUT
{"cname":"melodee.org"}` on `melodee`; confirm `protected_domain_state:
"verified"` on both reads; remove legacy `docs/CNAME`; set canonical variables;
dispatch and watch the run; confirm the certificate; enforce HTTPS; run
`npm run cutover:verify`. Do not change DNS if any step fails — roll back instead.

## D. Rollback

Rollback is automated and was rehearsed at the build level (canonical → preview →
local rebuild with links and browser checks, see
`design/evidence/website/rollback-rehearsal.txt`). It never deletes either
repository, never force-pushes and never moves a tag.

```sh
npm run cutover:rollback -- --confirm
```

The procedure restores the captured state, in this order:

1. Set `MELODEE_WEBSITE_DEPLOY=false` and cancel any active deployment run.
2. Remove the custom domain from `melodee` **before** reassigning it, so the
   domain is never claimed by two sites.
3. Reattach `melodee.org` to `melodee-net`, restore its publishing source
   (`main` `/docs`) and restore `docs/CNAME` from the captured blob if it was
   removed.
4. Restore the captured deployment variables (preview mode).
5. Poll `https://melodee.org/` (bounded) until the legacy Jekyll site is served
   again, then verify `www`/HTTP redirects and the certificate; rebuild the
   legacy Pages site if the swap left it `errored`, and dispatch a preview
   deployment so the project Pages URL no longer serves the canonical artifact.
6. Record the failure and recovery in `design/evidence/website/` and keep the new
   deployment paused until the failure is understood.

If the rollback itself cannot restore the legacy site, keep deployments paused,
leave the domain detached from the new repository and escalate with the captured
`.prechecks/cutover-state.json`.

## Owner decisions still required

| Decision | Current state |
| --- | --- |
| Verify `melodee.org` for the `melodee-project` organization (Pages domain verification) | **Done** — TXT live, `protected_domain_state: verified` |
| Accept the reviewed legacy archive and URL exceptions | Pending owner review |
| Approve canonical domain transfer | **Done** — melodee.org serves this repository |
| Change DNS A/AAAA/`www`/CAA records | Not required, not changed (existing records work) |
| Upload the social preview and organization branding | Pending owner UI action (no supported public API) |
| Publish any component image or distribution release | Not changed |

## Official references

- Docusaurus deployment: https://docusaurus.io/docs/deployment
- GitHub Pages custom domain: https://docs.github.com/en/pages/configuring-a-custom-domain-for-your-github-pages-site/managing-a-custom-domain-for-your-github-pages-site
- Domain verification: https://docs.github.com/en/pages/configuring-a-custom-domain-for-your-github-pages-site/verifying-your-custom-domain-for-github-pages
- Publishing source: https://docs.github.com/en/pages/getting-started-with-github-pages/configuring-a-publishing-source-for-your-github-pages-site
- Pages deployment with Actions: https://docs.github.com/en/pages/getting-started-with-github-pages/configuring-a-publishing-source-for-your-github-pages-site#publishing-with-a-custom-github-actions-workflow
