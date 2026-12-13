# Native API contract boundary

Authoritative source: [the API component (`api/`)](https://github.com/melodee-project/melodee/tree/main/api),
design baseline 0.2.0.

The upstream API publishes a versioned OpenAPI 3.1 contract. The CLI consumes it:
the exact artifact is vendored at
[`openapi/v1/openapi.json`](openapi/v1/openapi.json), pinned by digest and surface
counts in [openapi/README.md](openapi/README.md), and summarized (not replaced)
by [api-v1.observed.md](api-v1.observed.md).

- Current feature candidate `1.7.0` from the consolidated repository
  (no release tag; provenance in `api/openapi/v1/PROVENANCE.json`), URL major
  `1`, OpenAPI 3.1.0, SHA-256 `f7e61d55…c589156e`, 234 paths / 287 operations /
  126 administrative / 363 schemas. It is not published or production-qualified.
- Served publicly at `GET /api/v1/openapi.json` with
  `X-Melodee-API-Version: 1.7.0` and `ETag: "openapi-1.7.0"`.
- Public-share pagination uses opaque composite string cursors; a metadata open
  starts a bounded playback-authorization window reported as
  `playbackExpiresAtMillis`.
- The CLI checks the major/version at runtime and the gate checks artifact drift.
- The live harness also compares the served bytes with the vendored artifact;
  recorded qualification used the `v1.0.0` baseline and re-qualification against
  this pin is pending.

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
- browser Auth UI/OAuth/passkey ceremonies remain browser-owned. The 1.7.0
  transport permits scoped automation credentials on catalog, favorite,
  playback-report, reporting, operations, provider, catalog-administration and
  listener routes. Account, storage, report-snapshot creation, review bulk-delete
  and authentication-mail routes require an interactive session.

## Drift policy

Additive changes within major 1 are accepted by ignoring unknown response fields;
a different major or an older contract version is rejected. The reviewed
development-era `1.6.x` pins and the never-published `v1.0.0` baseline are history;
the client never selects the numerically highest visible contract version. A
contract refresh must run `make contracts-generate` (re-vendor, regenerate the
operation catalog and provenance), update `scripts/check-openapi.py` expectations
and `src/contract.rs` only through that generation step, update the prose in this
directory and `api-v1.observed.md`, and rerun unit, contract and live tests. Do
not hand-edit the artifact or publish a generated substitute.
