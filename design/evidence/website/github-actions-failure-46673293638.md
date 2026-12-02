# GitHub Actions run 46673293638 — nginx test harness failure

Date reviewed: 2026-12-01 (America/Chicago)

| Item | Value |
| --- | --- |
| Run | https://github.com/melodee-project/melodee/actions/runs/46673293638 |
| Workflow | Distribution prechecks |
| Event | `push` |
| Commit | `a0950dd2d956d7f38d6357bbdeb980835a3b1efa` |
| Failed jobs | `prechecks (3.11)`, `prechecks (3.13)` |
| Failed step | `Static, unit, edge-routing and Compose gates` |

## Root cause

Both Python matrices installed nginx and ran the edge-routing tests. Every edge test
failed in `setUp` before making a request:

```text
[emerg] open() "/var/log/nginx/error.log" failed (13: Permission denied)
nginx exited during startup
```

The test harness started nginx as the non-root GitHub runner user. Two things
kept nginx pointed at `/var/log/nginx/error.log`:

1. nginx opens its default/early error log before applying the config; and
2. the rendered `config/nginx/default.conf.template` itself contains
   `error_log /var/log/nginx/error.log crit;` in the server block, which overrode
   the disposable global log.

The runner user cannot write `/var/log/nginx`, so nginx exited during startup.
The website workflow was not responsible for this failure; it exposed a latent
edge-test harness portability bug when nginx was actually available.

## Remediation

- `tests/test_edge_routing.py` starts nginx with
  `-e <disposable-prefix>/error.log`, keeping the early/default error log writable,
  and rewrites the template's server-level
  `error_log /var/log/nginx/error.log crit;` to the same disposable prefix.
- `scripts/do-static-extras.py` passes the same `-e` option and rewrites the
  server-level log in both the edge and Auth UI rendered configs.
- The production nginx configuration and routing behavior are unchanged; this is a
  test/static-check harness fix, not a relaxation of the gate.

## Verification

- Reproduced the failure in an Ubuntu 24.04 container as the non-root `runner`
  user with nginx 1.24.0.
- After the fix, all four edge-routing tests pass in that same non-root Ubuntu
  24.04 environment.
- `python3 scripts/do-prechecks.py --require-nginx` passes there: 29 tests
  (3 Compose skips because Docker Compose is unavailable inside the container),
  43 Markdown files, both `nginx -t` checks and the full edge-routing suite.
- `ruff check tests/test_edge_routing.py scripts/do-static-extras.py`: pass.
- **A new GitHub Actions run is still required** to record the green CI result.
  This record is not a passing CI result.

## Follow-up run 46676798015

The first remediation (passing `-e` only) was committed as `2ab5e2b…` and rerun at
https://github.com/melodee-project/melodee/actions/runs/46676798015. Both
`prechecks (3.11)` and `prechecks (3.13)` still failed with the same
`/var/log/nginx/error.log` error. `gh api` confirmed both jobs ran on
`ubuntu-24.04` and failed at step 7; the log showed all four edge tests failing in
`setUp`.

That rerun proved the incomplete diagnosis: the rendered template's server-level
`error_log /var/log/nginx/error.log crit;` overrides the early `-e` setting. The
final fix rewrites both log paths into the disposable prefix and was validated in
a non-root Ubuntu 24.04/nginx 1.24.0 container. A new CI run is still required.
