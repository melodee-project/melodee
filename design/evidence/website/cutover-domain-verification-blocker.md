# Production cutover preflight — blocked on GitHub Pages domain verification

Date: 2026-12-01 (America/Chicago)
Scope: Phase 1 and Phase 2 of the `melodee.org` cutover assignment.
Outcome: **no production change was made.** `melodee.org` still serves the legacy
`melodee-net` Jekyll site. The migration is fully prepared and stops at one
owner-only step: verifying `melodee.org` for the `melodee-project` organization.

## Why the cutover stopped

The cutover moves the custom domain from `melodee-net` to `melodee`. That is only
safe when GitHub recognizes `melodee.org` as a **verified** domain for the
organization: an unverified custom domain is not protected against takeover and
can be released from a Pages site, which would leave the public site broken
without further action.

Two independent observations show that verification is **not** in place.

1. The Pages API reports no protection for either site:

   ```text
   GET /repos/melodee-project/melodee/pages
     {"cname":null,"build_type":"workflow","protected_domain_state":null,
      "pending_domain_unverified_at":null,"https_enforced":true,...}

   GET /repos/melodee-project/melodee-net/pages
     {"cname":"melodee.org","build_type":"legacy","protected_domain_state":null,
      "pending_domain_unverified_at":null,"https_enforced":true,
      "https_certificate":{"state":"approved","domains":["melodee.org","www.melodee.org"],"expires_at":"2027-01-01"},...}

   GET /repos/melodee-project/melodee/pages/health
     422 {"message":"There isn't a cname for this page."}
   GET /repos/melodee-project/melodee-net/pages/health
     200 {}
   ```

   A verified custom domain reports `"protected_domain_state": "verified"` (this
   is the documented example value for "Get a GitHub Pages site"). Both sites
   report `null`, and `pending_domain_unverified_at` is `null` as well.

2. The verification TXT record does not exist at the authoritative DNS provider
   (Gandi), confirmed with the local resolver and with Google and Cloudflare
   DNS-over-HTTPS:

   ```text
   _github-pages-challenge-melodee-project.melodee.org  TXT  -> NXDOMAIN
   _github-pages-challenge-sphildreth.melodee.org       TXT  -> NXDOMAIN
   _github-challenge-melodee-project.melodee.org        TXT  -> NXDOMAIN
   melodee.org                                          TXT  -> "v=spf1 include:amazonses.com ~all" (only)
   ```

   GitHub's procedure requires adding
   `_github-pages-challenge-melodee-project.melodee.org` and clicking **Verify**,
   and keeping the record so the domain stays verified.

The site works today because GitHub is still serving the existing legacy Pages
site; that is not evidence of verified ownership. The Pages API exposed no
verification state for `melodee-project` (`GET /orgs/melodee-project/pages` and
`.../verified-domains` are `404`), and the token holds `repo`, `workflow`,
`read:org` and `gist` scopes — enough for Pages administration, not `admin:org`.

## What was verified before stopping

| Item | State |
| --- | --- |
| Legacy Pages | `melodee.org`, `build_type: legacy`, source `main` `/docs`, status `built`, HTTPS enforced |
| Legacy certificate | `approved` for `melodee.org` + `www.melodee.org`, expires 2027-01-01 |
| New Pages | `build_type: workflow`, source `main` `/`, no custom domain, `https_enforced: true`, `https://melodee-project.github.io/melodee/` |
| Variables | `MELODEE_WEBSITE_MODE=preview`, `MELODEE_WEBSITE_DEPLOY=true` |
| Environment | `github-pages`, branch policy limited to `main`, no required reviewers |
| Latest website run | [46678734195](https://github.com/melodee-project/melodee/actions/runs/46678734195) at `0c624c3`, `verify` and `deploy` both succeeded |
| Latest deployment | id `8200115934`, `github-pages`, `main`, `0c624c375ef2dc0c8453848dfeac72b5fd969a81` |
| Production | `https://melodee.org/` → 200 (Jekyll, `last-modified` 2026-12-01T12:06:50Z); `www` and `http` redirect to the apex |
| Preview | `https://melodee-project.github.io/melodee/` → 200, `noindex`, 38/38 hosted checks pass |
| DNS | A `185.199.108.153`; AAAA `2606:50c0:8000::153`; `www` CNAME `sphildreth.github.io.`; no CAA |
| Local gate | 18/18 mandatory prechecks pass at `0c624c3`, npm audit 0/0/0/0 |

Full capture: [`cutover-state-2026-12-01.json`](cutover-state-2026-12-01.json).
Hosted preview results: [`hosted-preview-0c624c3.json`](hosted-preview-0c624c3.json).

## The one owner action

In **Organization settings → Pages → Verified domains → Add a domain**, enter
`melodee.org`, copy the generated value into a TXT record named
`_github-pages-challenge-melodee-project.melodee.org` at the Gandi DNS zone, and
click **Verify**. Keep the record permanently. Do not change the A/AAAA/`www`
records: they already point at GitHub Pages and the certificate is valid for both
hostnames.

`npm run cutover:preflight` (in `website/`) re-runs the read-only gate and reports
this condition as the only blocker. It exits non-zero and makes no change.

## What happens after verification

No further manual work is required. From `website/`:

```sh
npm run cutover:preflight   # must report "Preflight passed"
npm run cutover -- --confirm # pause, transfer, dispatch, verify (auto-rollback on failure)
```

`website/scripts/pages-cutover.mjs` implements the resumable procedure:
it pauses deployment variables, drains in-flight runs, builds and publishes the
canonical artifact (requiring successful `verify` and `deploy` jobs and a
recorded deployment for the exact `main` SHA), detaches the legacy domain,
assigns it to `melodee`, proves `protected_domain_state == verified` (or rolls
back immediately), removes `docs/CNAME` with a dedicated legacy commit, waits
for certificate approval, enforces HTTPS, and runs the same 38 hosted checks
against `https://melodee.org`. Publishing the canonical artifact before the move
means the apex never serves the preview build. State is persisted in
`website/.prechecks/cutover-state.json`; `rollback` restores the captured Pages
configuration, variables, CNAME file and verifies the legacy site.

## Risks identified but not changed

- The `www` CNAME targets `sphildreth.github.io.` rather than
  `melodee-project.github.io`. It works because GitHub Pages routes by host, and
  DNS changes are out of scope, but the canonical hostname for the organization
  would be preferable on a future DNS review.
- The apex publishes a single A record and a single AAAA record instead of the
  four GitHub addresses; this is a resilience gap, not a functional blocker.
- No CAA record exists; certificate issuance currently succeeds.
