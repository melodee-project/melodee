# GitHub Actions website qualification — run 46673293925

Date: 2026-12-01 (America/Chicago)

| Item | Value |
| --- | --- |
| Run | https://github.com/melodee-project/melodee/actions/runs/46673293925 |
| Workflow | Website quality and Pages |
| Event | `push` |
| Commit | `a0950dd2d956d7f38d6357bbdeb980835a3b1efa` |
| `verify` | success |
| `deploy` | success |
| Preview URL | https://melodee-project.github.io/melodee/ |
| Pages build type | `workflow` |
| Custom domain | none (canonical cutover not performed) |

## Workflow result

- `Install Chromium for browser checks`: success (Playwright Chromium; the
  hardened retry path was not needed on this run).
- `Mandatory dependency, build, link and browser prechecks`: success —
  **18 mandatory checks in 145.3s**.
- Local, GitHub Pages preview and canonical builds all passed.
- `Build deployment artifact in the selected mode`: success.
- `Upload Pages artifact after mandatory checks`: success.
- `Deploy verified artifact`: success, deployment created for `a0950dd…`.

## Live read-only verification

Playwright against the deployed preview recorded:

- homepage 200, hydrated, official logo loaded, no horizontal overflow;
- `robots: noindex, nofollow`;
- preview `og:image` = `https://melodee-project.github.io/melodee/img/social-preview.png`;
- `/docs/site/components/`, `/api-reference/`, `/legacy/`,
  `/legacy/archive/` and `/legacy/archive/installing/` returned 200;
- 183 rendered API operations;
- archive banner and .NET-only installation warning present;
- `/about/` reached `/legacy/archive/about/`;
- local search returned 48 results;
- zero external requests and no same-origin 4xx during the check.

Screenshots from the live preview are recorded as
`design/evidence/website/screenshots/live-preview-{home,archive,api}.png`.

A later website workflow run [46676798240](https://github.com/melodee-project/melodee/actions/runs/46676798240)
at commit `2ab5e2b…` also succeeded, confirming the website gate remained green.

## Boundaries

This qualifies the **project preview**, not the canonical domain. `melodee.org`
still serves the legacy `melodee-net` Pages site; no DNS, custom domain,
certificate or canonical cutover was performed. The separate Distribution
prechecks workflow failed on an nginx test-harness permission issue; see
`github-actions-failure-46673293638.md`.
