# GitHub Pages migration and rollback

**Owner-controlled operation. Do not transfer `melodee.org` until the following evidence is complete.** Current site: `melodee-net` Settings → Pages, Deploy from branch `main` `/docs`, domain `melodee.org`, HTTPS enabled. The legacy Jekyll `docs/CNAME` and configuration still exist. The screenshot showed a DNS check in progress; it is not proof of current DNS health.

## A. Qualify new site without disturbing the old one

1. Apply and commit the reviewed website overlay, including an actual `package-lock.json`. Run `npm ci` and the full `npm run prechecks` gate (audit, licenses, secrets, builds, links and browser checks). Fix all failures before enabling any deployment.
2. In **new** `melodee` repository Settings → Pages, select **GitHub Actions** as the source. Leave custom domain unset. Keep the old site and settings unchanged. Verify organization domain ownership first (Settings → Pages, DNS TXT verification) if not already verified.
3. Configure the `github-pages` environment to allow only `main` and appropriate reviewers/protection. In Settings → Secrets and variables → Actions → Variables set `MELODEE_WEBSITE_MODE=preview` and `MELODEE_WEBSITE_DEPLOY=true` only after owner approval. This enables deployments on main pushes and manual runs. Workflow never deploys PRs or arbitrary branches. Keep `MELODEE_WEBSITE_DEPLOY` unset or false otherwise.
4. Run Website quality and Pages from main. Visit `https://melodee-project.github.io/melodee/` if Pages assigns that project URL; use the actual deployment URL from the Actions environment. Verify route reloads, assets, browser theme toggle, search, diagrams, mobile, noindex and all key URLs. If organization-level Pages routing changes the URL, update and test `site-settings.cjs` rather than guessing.

## B. Preserve old documentation and redirects (mandatory)

The starter contains a legacy landing page, NOT a full legacy archive. Before cutover:

1. Record the exact `melodee-net` commit, deployed Jekyll version, original domain config, DNS records/TTL, Pages status and complete old public URL inventory. Obtain URLs from the deployed sitemap, crawl, repository front matter/permalinks, version archives, post paths and known incoming links. The preparation environment could not retrieve the old sitemap, so no fake redirect inventory is supplied.
2. From a separate clean checkout at a pinned revision, audit Jekyll repo links (`melodee` now points at a new repository), historical package URLs and legacy installation instructions. Preserve original versions, historical releases, original assets and attribution. Never overwrite existing legacy package namespaces.
3. Build/export the legacy documentation as a static, reviewed archive with base-path-safe internal links/assets at `/legacy/archive/`. Existing Jekyll templates may hard-code root URLs: fix those in the archive build, not by assuming a copied `_site` works. Test the archive under `/melodee/legacy/archive/` during preview AND `/legacy/archive/` in canonical hosting. Use relative paths (or a deliberate reviewed mode-aware generation) so both work. Remove/archive-only external analytics and interactive forms as appropriate; retain substantive content.
4. Place the approved, static archive under `website/static/legacy/archive/` with an `index.html`. Only copy reviewed public output, not Ruby dependencies, private inputs, logs, local configs or arbitrary executable content. Inspect links, security and size against GitHub Pages constraints. Keep all old versioned docs accessible or explicitly document approved exceptions.
5. Populate `website/legacy/redirects.json` with `status: "reviewed"`, exact `legacySourceCommit`, `inventoryReviewed: true`, and complete explicit `entries` objects `{"from":"/old-public-path/","to":"/legacy/archive/reviewed-path/"}`. Actual paths must come from the inventory, not these placeholders. Root `/` becomes the new product home; old homepage access belongs in legacy. Do not redirect old operator commands to a semantically different Rust guide; use archived .NET content. Map collisions with new routes to dedicated reviewed routes or a visible legacy navigation notice; the generator refuses overwriting. No external URL, traversal, redirect chains or duplicate sources. Static redirect pages are HTML meta-refresh plus fallback links (GitHub Pages does not implement server-side per-route 301s).
6. Keep a reviewed URL inventory and archive/crawl evidence under `website/legacy/` alongside the map, including source commit, old URL, destination, result and exceptions. Test every old route and archived assets in preview. `prepare.mjs` requires archive presence and reviewed manifest for canonical builds; `verify-build.mjs` checks mapped destinations and prevents collisions. The marker is not a substitute for human review or comprehensive link crawling.
7. Ensure the new site clearly separates original .NET and Rust documentation. Do not decommission the original deployment until archive is approved.

## C. Transfer domain (only after owner approval)

- Record a known-good legacy deployment revision and settings. Confirm organizational domain verification and DNS ownership for `melodee.org`/`www.melodee.org`. Do not remove verification TXT. Avoid wildcard DNS. DNS may already point at the correct GitHub Pages organization; verify, do not assume.
- Build canonical mode locally first (`MELODEE_WEBSITE_MODE=canonical npm run build`); validate the actual static artifact and all redirects. Stage a coordinated short cutover window; pause automatic deploys by setting `MELODEE_WEBSITE_DEPLOY=false` while changing settings.
- Remove the custom domain assignment from `melodee-net` **only when ready to immediately attach it to `melodee`**. Update or remove the legacy branch `docs/CNAME` with owner authorization so subsequent legacy branch builds cannot reclaim it. Set `melodee.org` as custom domain in the new repo Pages settings. Actions-based Pages ignores CNAME files; settings are authoritative.
- Verify current GitHub Pages apex A/AAAA or ALIAS/ANAME configuration and `www` CNAME pointing to the organization Pages hostname; use the current official GitHub instructions, not copied historic IPs. Verify DNS check, certificate, Enforce HTTPS and redirect behavior. Set `MELODEE_WEBSITE_MODE=canonical`, then re-enable `MELODEE_WEBSITE_DEPLOY=true` and dispatch on main. Pages deployment/certificate provisioning timing is not guaranteed.
- Test HTTPS apex and www, homepage, CSS/JS, search, docs, release status, API reference, old URL redirects, legacy assets and historical docs. Ensure canonical sitemap/robots behavior and that no preview canonical paths remain. Update public repo description/site links and upload the new `graphics/social/melodee-1280x640.png` manually (Settings → General → Social preview). Keep the .NET mark on the historical repo.

## D. Rollback

If cutover fails, disable automatic deploys, preserve logs and evidence. Restore the old site's known-good Pages source and domain assignment/CNAME (remove assignment from the new repo before reassigning), restore prior DNS only if changed, verify certificate/HTTPS and old URLs. Do not destroy either repo or domain verification. Roll back new website source by reviewed revert; do not force-move a tag. After recovery, reassess preview before repeating migration.

## Official references

- Docusaurus deployment: https://docusaurus.io/docs/deployment
- GitHub Pages custom domain: https://docs.github.com/en/pages/configuring-a-custom-domain-for-your-github-pages-site/managing-a-custom-domain-for-your-github-pages-site
- Domain verification: https://docs.github.com/en/pages/configuring-a-custom-domain-for-your-github-pages-site/verifying-your-custom-domain-for-github-pages
- Publishing source: https://docs.github.com/en/pages/getting-started-with-github-pages/configuring-a-publishing-source-for-your-github-pages-site
