# Production cutover — completed 2026-12-01

`https://melodee.org` and `https://www.melodee.org` now serve the Docusaurus
website from `melodee-project/melodee`. The legacy `melodee-net` Jekyll site
remains published and untouched apart from GitHub's own `docs/CNAME` removal.

## Result

| Item | Value |
| --- | --- |
| Apex | `https://melodee.org/` → 200, Docusaurus v3.10.2 |
| `www` | `https://www.melodee.org/` → 301 → `https://melodee.org/` |
| Plain HTTP | `http://melodee.org/` and `http://www.melodee.org/` → 301 → HTTPS apex |
| TLS | Let's Encrypt `CN=melodee.org`, SAN `melodee.org` + `www.melodee.org`, valid to 2027-01-02, verification 0 for both names |
| HTTPS enforcement | enabled (`https_enforced: true`) |
| `melodee` Pages | `cname: melodee.org`, `build_type: workflow`, `protected_domain_state: verified`, certificate `approved` |
| `melodee-net` Pages | `cname: null` (released), `build_type: legacy`, status `built`, site still served at `https://melodee-project.github.io/melodee-net/` |
| Deployment variables | `MELODEE_WEBSITE_MODE=canonical`, `MELODEE_WEBSITE_DEPLOY=true` |
| Deployed revision | `4cceec8f2b8c2cfa16871262b9dc7e4cd3529ec7`, deployment `8203325509` |
| Cutover run | [46702782916](https://github.com/melodee-project/melodee/actions/runs/46702782916) — `verify` and `deploy` both succeeded |
| Repository homepage | `https://melodee.org` |

Sanitized capture: [`cutover-completion-2026-12-01.json`](cutover-completion-2026-12-01.json).

## Timing of the domain move

| Event | Time (UTC) |
| --- | --- |
| Deployment paused, canonical artifact built and deployed | 17:24–17:29 |
| Domain removed from `melodee-net` | 17:30:03 |
| Domain assigned to `melodee`, `protected_domain_state: verified` | 17:30:07–17:30:09 |
| Edge began serving the canonical site | 17:33:11 |
| Certificate confirmed approved, HTTPS enforced | 17:30:10 |
| Cutover verification passed | 17:34:36 |

Throughout the switch the hostname kept returning HTTP 200: it served the legacy
site until GitHub's edge switched to the already-deployed canonical artifact,
so there was no 404 window. The canonical artifact was deliberately published
**before** the domain moved so the apex never served a preview build.

## Verification

`npm run cutover:verify` (canonical mode) — **46/46 checks pass**:

- homepage, title, official logo, dark default and light/dark toggle;
- canonical `rel=canonical` (`https://melodee.org/`), `og:image`
  (`https://melodee.org/img/social-preview.png`), favicons;
- no `robots noindex` on the homepage, docs, `/api-reference/`, `/releases/`;
  the archive keeps its intentional `noindex, follow`;
- `sitemap.xml` (65 URLs, all `https://melodee.org`, no archive entries) and
  `robots.txt` (references the sitemap, disallows the archive);
- no `/melodee/` project-preview base path anywhere in canonical HTML;
- `/docs/site/intro/`, `/docs/installation/`, `/docs/site/components/`,
  `/api-reference/` (183 operations), `/legacy/`, `/legacy/archive/`,
  `/legacy/archive/installing/`, `/releases/` all 200 with visible content;
- archive banner identifies the **original C#/.NET** implementation and the
  archived installation page keeps its .NET-only warning; the new Rust docs are
  distinct and link to the archive as "the original .NET edition";
- **all 128 reviewed historical URLs**: 62 redirects reach
  `/legacy/archive/…`, 66 copied assets keep their old paths, **0 mismatches**;
  `/about/` redirects and lands correctly in the browser;
- search returns 48 results, Mermaid renders as SVG, mobile has no horizontal
  overflow, and there are **zero** console errors or same-origin 4xx/5xx.

Raw results: [`hosted-canonical-2026-12-01.json`](hosted-canonical-2026-12-01.json).
`GET /repos/melodee-project/melodee/pages/health` returns `{}` (no DNS issues).

## Attempts and rollback

1. **Attempt 1 failed and rolled back automatically.** Verification started ~2s
   after the domain move while the edge still served the legacy site, so
   hydration timed out and the cutover reported a false negative. The automatic
   rollback reattached `melodee.org` to `melodee-net`, restored the preview
   variables and verified the legacy site was public again within seconds.
   Recovery work: `melodee-net`'s Pages build raced GitHub's own
   `docs/CNAME` rewrite and ended `errored`; a rebuild restored it to `built`.
2. **Attempt 2 refused at preflight** because the project preview URL still
   served the leftover canonical artifact (no `noindex`). A preview redeploy
   restored it; no production change was made.
3. **Attempt 3 succeeded** with an edge-readiness wait, a single verification
   retry, and a legacy-build health check.

The fixes from attempt 1 are committed: readiness polling before verification,
reporting that always emits results, a rollback that redeploys the preview, and
legacy Pages healing.

## Repository settings changed

- `melodee` Pages: custom domain `melodee.org` assigned (verified, certificate
  approved, HTTPS enforced already on).
- `melodee` variables: `MELODEE_WEBSITE_MODE=canonical` (was `preview`);
  `MELODEE_WEBSITE_DEPLOY=true` (unchanged value, re-set).
- `melodee` repository: homepage `https://melodee.org`; description updated to
  "Self-hosted music management — official distribution, documentation and
  component contracts."
- `melodee-net` Pages: custom domain released by GitHub's documented API; the
  site, repository, releases and packages remain published.
- DNS: **not modified**.

## Remaining owner actions

- Upload `graphics/social/melodee-1280x640.png` as the repository social preview
  (no supported public API; Settings → General → Social preview).
- Accept the reviewed legacy archive and its 7 documented URL exceptions.
- Reconcile or reject the API 1.0.1 vs component 1.0.0 declarations.
