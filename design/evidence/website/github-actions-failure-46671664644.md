# GitHub Actions run 46671664644 — browser dependency failure

Date reviewed: 2026-12-01 (America/Chicago)

| Item | Value |
| --- | --- |
| Run | https://github.com/melodee-project/melodee/actions/runs/46671664644 |
| Workflow | Website quality and Pages |
| Event | `workflow_dispatch` |
| Commit | `05fd03f94dc63f43fe5757e5f6a1932c8131b921` |
| Failed job | `verify` (`142728265631`) |
| Failed step | `Install Chromium for browser checks` |
| Result | The mandatory prechecks step was skipped; no website test result was produced. |

## Root cause

`npx playwright install --with-deps chromium` spent 4m37s fetching Ubuntu font
packages and then failed while downloading `fonts-ipafont-gothic`,
`fonts-freefont-ttf`, `fonts-unifont` and `fonts-wqy-zenhei`:

```
Err: ... Connection timed out [IP: 52.154.174.208 80]
Could not wait for server fd - select (11: Resource temporarily unavailable)
E: Unable to fetch some archives
Failed to install browsers
Error: Installation process exited with code: 100
```

This is an Ubuntu package-mirror/network failure on the `ubuntu-latest` image
(which had moved to a newer Ubuntu release), not a site build, link, test,
security-audit or Pages-permission failure. The workflow correctly skipped
prechecks and deployment after the dependency install failed.

## Follow-up

After the fix was committed as `a0950dd…`, the website workflow run
[46673293925](https://github.com/melodee-project/melodee/actions/runs/46673293925)
passed all 18 prechecks, installed Playwright Chromium, uploaded the artifact and
deployed the preview. The separate Distribution prechecks run failed later on an
nginx test-harness issue; see `github-actions-failure-46673293638.md`.

## Remediation

The workflow was hardened without weakening any website gate:

- `verify` and `deploy` now pin `runs-on: ubuntu-24.04` instead of
  `ubuntu-latest`.
- apt is configured with `Acquire::Retries "5"` and 60-second HTTP/HTTPS
  timeouts before installing browser dependencies.
- The Playwright dependency install is attempted twice, with an `apt-get update`
  between attempts.
- If both attempts fail, the workflow uses the GitHub runner's preinstalled
  Google Chrome via `PLAYWRIGHT_CHANNEL=chrome`; `browser-check.mjs` passes that
  channel to Playwright. The browser checks still run against a real browser.
- If no browser is available, the job still fails closed rather than skipping the
  browser gate.

## Verification of the fix

- Workflow YAML parses with PyYAML and passes `actionlint`.
- Every workflow `run` block passes `bash -n`.
- `node scripts/browser-check.mjs --mode preview` passes locally with Playwright
  Chromium (48 search results, 12 component search results, 183 API operations).
- The failure scenario cannot be reproduced locally because it is an
  Ubuntu-mirror/network condition. **A new GitHub Actions run is required** after
  the owner commits and pushes this workflow change. Do not treat this record as
  a passing Actions qualification.
