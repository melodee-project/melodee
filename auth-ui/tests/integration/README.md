# Real integration harness

`run.sh` is the disposable live gate. It is deliberately separate from the
ordinary fast gate because it needs Docker, a browser, PostgreSQL, SMTP, TLS and a
compiled API.

## What it proves

* Verifies the repository-local API contract digest (`1.5.1`) before building,
  copies that exact tree into disposable state and never consumes a sibling
  checkout or a dirty working tree.
* Builds the API with `cargo build --release --locked`, starts disposable
  PostgreSQL 17.6 and Mailpit, applies migrations with the operator credential
  and serves the API as the restricted `melodee_app` role. The installation is
  provisioned through the API's own operator bootstrap command.
* Creates two marked test accounts and a writable protected-object volume with
  the API's controlled-test helper. It never creates a session, cookie,
  credential or approval.
* Generates a disposable local CA/leaf certificate and trusts it only in a
  disposable NSS database under the workspace, so Chromium performs normal
  certificate validation. No `ignoreHTTPSErrors` bypass is used.
* Starts a controlled OpenID Connect fixture over disposable HTTPS for Google
  authorization-code sign-in and ID-token linking. No live Google credential is
  used.
* Builds the Auth UI OCI image (with a public fixture Google client ID) and serves
  it through HTTPS nginx in front of the real API. `/api/` and compatibility
  protocol paths are proxied; unknown API paths never become SPA HTML.
* Runs Chromium with:
  * a deterministic native device client (`device-client.mjs`) through approval,
    scoped credential use, least privilege, denial, rate limit and self-revocation;
  * a virtual authenticator through passkey enrollment, labels, discoverable
    sign-in, genuine step-up, cancellation, cross-account isolation and last-path
    protection;
  * controlled Google linking, conflict, browser sign-in and cancellation;
  * contacts, session revocation, automation credentials, OpenSubsonic
    compatibility credentials, account recovery and operator bootstrap;
  * accessibility, headers, route precedence, safe continuation, cookie/CSRF/
    origin negatives, and log/browser-storage redaction.

## Requirements

Linux host with:

* Docker and the ability to run the pinned PostgreSQL 17.6 image, `axllent/mailpit:latest`,
  `node:22.23.1-alpine` and `nginx:1.29-alpine`;
* `git`, `cargo`/Rust 1.100.1, `psql`, `openssl`, `certutil` (NSS tools), `curl`,
  Node 22.23.1/npm 10.9.8;
* Playwright Chromium installed (`npx playwright install chromium`).

The same six suites run as the mandatory `integration` job in
`.github/workflows/auth-ui.yml` on a stock Ubuntu runner with Docker. Local
requirements are the pinned tools above; host networking and the disposable NSS
trust store are recreated per run and never touch the host's real trust store.

## Run

```sh
npm ci
bash tests/integration/run.sh
```

Sanitized evidence is published to `design/evidence/`:

* `A3-DEVICE-LIVE-REPORT.json`
* `A4-LIVE-REPORT.json`
* `A5-LIVE-REPORT.json`
* `A6-A8-LIVE-REPORT.json`
* `A8-BOOTSTRAP-LIVE-REPORT.json`
* `A10-SECURITY-LIVE-REPORT.json`

The aggregate is `A0-A10-LIVE-SUMMARY.json`. Raw state is retained under the
git-ignored `tests/integration/.state/` only on failure; never copy raw traces,
tokens, codes or emails into Git.

## Configuration

| Variable | Default | Purpose |
|---|---|---|
| `MELODEE_API_SRC` | `../melodee-api` | Sibling checkout containing commit `0267c458` |
| `MELODEE_IT_PG_PORT` | `55433` | PostgreSQL host port |
| `MELODEE_IT_SMTP_PORT` | `1125` | Mailpit SMTP port |
| `MELODEE_IT_MAILPIT_PORT` | `8125` | Mailpit HTTP API port |
| `MELODEE_IT_API_PORT` | `18083` | Real API loopback port |
| `MELODEE_IT_UI_PORT` | `8443` | HTTPS front-door port |
| `MELODEE_IT_GOOGLE_HTTP_PORT` | `18084` | Fixture token/JWKS loopback port |
| `MELODEE_IT_GOOGLE_HTTPS_PORT` | `19443` | Fixture authorization page HTTPS port |
| `MELODEE_KEEP_STATE` | unset | `1` retains `.state/` after a pass |
| `MELODEE_REUSE_STATE` | unset | `1` reuses a retained API build/source while iterating |
| `MELODEE_PLAYWRIGHT_TARGET` | unset | Optional spec selector for iteration |

Pinned revisions are in [`upstream.json`](upstream.json). Change them only after
re-verifying the upstream revision, digest and contract.

## Fixture caveats

* The API is built from the exact reviewed revision; the observed CLI pin
  predates 1.0.1 and is not used. `device-client.mjs` is a real native client of
  the published device flow, not a mock and not a substitute for the product CLI.
* Google is a controlled OpenID Connect/GIS fixture, not live Google.
* Passkey evidence is a Chromium virtual authenticator, not hardware or a
  synchronized provider.
* Suites share one disposable account by design. The passkey suite isolates its
  last-usable-path precondition by clearing every verified contact for the
  account and restoring the exact prior timestamps in a `finally` block; the API
  still enforces the real last-path invariant against database state. This is
  fixture isolation, not a security-control bypass.
* The bootstrap challenge is read from a `0600` state file and never printed or
  written to evidence.
* Do not reuse this harness against real data, real accounts or a production
  host.
