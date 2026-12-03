# Packaged CLI real-API check (2026-12-02)

Scope: the **packaged CLI container image** (`melodee-corrective/cli:local`,
built from `cli/Dockerfile` at working-tree source) executed against a **real
melodee-api process** backed by a disposable PostgreSQL 17 cluster on loopback.
No production service, database, account or media was used.

The API binary was the debug build because `SEC-26` compiles the disposable test
credential out of release artifacts; the CLI under test was the packaged
container, not the debug host binary. The comprehensive 45-check live matrix is
recorded separately in `C3-LIVE-REPORT-1.1.0.json`.

## Observed results

`server status -o json` (authenticated automation credential):

- `liveness.status = ok`, `liveness.version = 1.1.0`
- `contract.server_version = 1.1.0`, `header_version = 1.1.0`,
  `etag = "openapi-1.1.0"`, `pinned_version = 1.1.0`,
  `pinned_sha256 = f31cca80be3f71950c34aebee84e56a4e1c41da9fdbc6e78b87e300af58ba28d`,
  `compatible = true`
- capability/scope enforcement remains authoritative; `authenticated = true`,
  `readiness_verified = false` (the contract publishes no readiness operation)

`track list --limit 5 -o json`:

```json
{"items": [], "kind": "track", "limit": 5, "next_cursor": null}
```

`favorite add <unknown-track>` with a `catalog.read`-only token:

```json
{"code":"AUTH_ERROR","message":"scope catalog.favorite.write is required","server_code":"forbidden","http_status":403,"request_id":"01a23788-2132-7312-842e-eea90e9bd435"}
```

`melodee --version` from the container reports application
`2026.11.0-rc.1`, supported contract `>=1.0.0 <2.0.0`, pinned contract `1.1.0`.

A packaged-container interactive login attempt fails before collecting any
credential with the documented automation-only message because the image has no
secure credential backend:

```text
CONFIG_ERROR: interactive credential storage requires Linux systemd-creds 256+; it is not installed. The packaged CLI container is automation-only: use --token-file or MELODEE_AUTOMATION_TOKEN, or run the native Linux binary for interactive login. Plaintext fallback is disabled.
```

## Limits

- The packaged container does not bundle systemd-creds; interactive CLI login is
  intentionally unsupported there. Live interactive lifecycle was exercised by
  the native CLI in the 45-check harness and the host `systemd-creds` tests.
- No published/hosted image digest is claimed; the image is local only.
