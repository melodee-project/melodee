# Native API contract boundary

Authoritative source: [the API component (`api/`)](https://github.com/melodee-project/melodee/tree/main/api),
design baseline 0.2.0.

The upstream API publishes a versioned OpenAPI 3.1 contract. C3 consumes it:
the exact artifact is vendored at
[`openapi/v1/openapi.json`](openapi/v1/openapi.json), pinned by commit and
SHA-256 in [openapi/README.md](openapi/README.md), and summarized (not replaced)
by [api-v1.observed.md](api-v1.observed.md).

- Current remediation candidate `1.0.1` from the consolidated repository
  (no release tag; provenance in `api/openapi/v1/PROVENANCE.json`), URL major
  `1`, OpenAPI 3.1.0, SHA-256 `ac886a26…a8b`, 174 paths / 199 operations /
  89 administrative / 245 schemas. It is not published or production-qualified.
- Served publicly at `GET /api/v1/openapi.json` with
  `X-Melodee-API-Version: 1.0.1` and `ETag: "openapi-1.0.1"`.
- Public-share pagination uses opaque composite string cursors; a metadata open
  starts a bounded playback-authorization window reported as
  `playbackExpiresAtMillis`.
- The CLI checks the major/version at runtime and the gate checks artifact drift.
- The live harness also compares the served bytes with the vendored artifact.

Liveness remains the only unversioned endpoint: `GET /healthz`, HTTP 200,
`application/json`, strict `{status,service,version}`, never readiness. The
synthetic fixture is [healthz.example.json](healthz.example.json).

## Authentication boundary

C3–C6 use the published device grant, disposable scoped automation credentials
and granular admin scopes against a disposable API for integration. Listener
state and account security use a separately published native interactive session:

- C4 `auth login` stores one device-issued automation credential encrypted with
  Linux user-scoped `systemd-creds` (256+), keyed by profile/server, with no
  plaintext fallback;
- automation may still supply a token from `MELODEE_AUTOMATION_TOKEN` or a
  private `--token-file`; explicit sources take precedence over stored login and
  login/logout refuse to mix them;
- never a CLI argument, TOML field, URL, stdout/stderr, log or fixture;
- no bearer token on non-loopback HTTP, through redirects or to another origin;
- the magic-link/bootstrap interactive session rotates before `rotateAtMillis`
  with one bounded 401 retry; the device automation credential is never refreshed;
- browser Auth UI/OAuth/passkey ceremonies remain browser-owned. The 1.0.1
  transport requires an interactive session for MQL, playlists, listener
  preferences/ratings/dislikes, user state, history, shares, notifications,
  account security and credential management.

## Drift policy

Additive changes within major 1 are accepted by ignoring unknown response fields;
a different major or an older contract version is rejected. The reviewed
development-era `1.6.2` and never-published `1.0.0` pins are history; the client
never selects the numerically highest visible contract version. A contract refresh
must update the vendored artifact, `scripts/check-openapi.py`,
`src/contract.rs`, this directory's provenance and rerun the live suite. Do not
hand-edit the artifact or publish a generated substitute.
