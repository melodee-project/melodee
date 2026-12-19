# Security hardening assessment and S3-05 readiness

**Status:** self-assessment only. This is **not** independent S3-05 approval.

## Scope and evidence

The review covers the native API and Auth UI boundaries: magic links, durable
sessions, device authorization, cookies/CSRF, automation scopes, administrative
capabilities, provider/artwork fetching, uploads, path handling, subprocesses and
audit/log surfaces.

Automated evidence:

- full precheck gate (30 checks);
- API suite (39 tests), security suite (5), contract suite (7), ingest (10),
  media (6), storage (10), database (57);
- auth-flow (6) and jobs-flow (5) suites;
- disposable provider/artwork/circuit tests;
- subprocess timeout/cancellation unit tests;
- cookie/CSRF/origin unit and API tests.

## Controls verified

| Area | Control | Evidence |
|---|---|---|
| Sessions | digest-only durable families, one-winner rotation, replay revokes family, absolute expiry | `tests/database.rs`, `src/auth/durable.rs` |
| Magic links | one-time token, contact verification, fixed-window budget, non-enumerating response | API auth-flow tests |
| Device grant | digest-only codes, expiry, polling interval, approve/deny race checks, one-time credential | API device tests |
| Browser cookies | HttpOnly session, readable CSRF, SameSite=Lax, optional Secure | `src/http/api/cookies.rs` tests, API cookie test |
| CSRF/origin | matching CSRF plus same-origin `Origin` for cookie mutations | API magic-link test |
| Scopes/capabilities | intersection of credential scope and account capability; no blanket admin | `tests/security.rs` |
| Self-revocation | automation credential revokes only itself; session family logout | API tests |
| Provider SSRF | Public HTTPS by default with optional host allowlist, explicit loopback test allowlist, private-address rejection, DNS pinning, circuit | `tests/api_v1.rs` provider tests |
| Uploads | 10 MiB body bound; catalog artwork accepts JPEG/PNG/WebP while avatars and provider fetch stay JPEG/PNG; 12k dimension/80MP bound; failed uploads leave no rows | API artwork tests |
| Paths | volume-root containment, no traversal/symlink escape for ingest/move/artwork | storage/ingest tests |
| Subprocesses | probe/decode/normalize timeouts and cancellation kill/reap children | media unit tests |
| Scopes contract | OpenAPI scope enum equals runtime registry | contract test |
| Secrets | no raw tokens in API responses except one-time issue; digest storage; no binary DB payloads | database-rule + tests |

## Confirmed gaps / risks

1. **Long-lived playback authentication is not satisfied.**
   - A durable session has a short rotation window (`rotate_at`, 15 minutes in
     the current issuance policy) and a 30-day absolute cap. There is **no
     published refresh operation**.
   - After the rotation window, `authenticate` returns `RotationExpired`; a
     client cannot silently renew while playing. This conflicts with the
     approved Android Auto/locked-phone continuous-play expectation.
   - Required architectural decision: native refresh-token grant with atomic
     rotated family, replay detection, client binding and documented recovery
     after a lost refresh response. Proposed contract additions must be approved
     before implementation; this assessment does **not** invent or enable them.
   - Historical note (2026-12-05): this gap was addressed by the accepted
     [ADR-0017](../../../../design/ADR/0017-session-refresh.md), which adds the
     refresh operation and a 90-day family window. The 30-day figure above
     describes the state at the time of this assessment, not current policy.
2. **Subprocess output is captured before size validation.**
   - DecentDB/media helpers bound input and timeout, but stdout/stderr are read
     into memory by `wait_with_output`; a hostile/buggy tool could emit a large
     stream. A future hardening increment should stream/cap child output.
3. **No production CSP/header review for the Auth UI.**
   - The UI ships a CSP meta policy and `_headers`, but no independent browser/CSP
     review or real-device approval.
4. **No general request-rate limiter.**
   - Auth endpoints have fixed-window budgets; ordinary API requests rely on
     reverse-proxy limits. Production deployment must enforce bounded concurrency.
5. **No independent security review.**
   - This document is self-assessment; S3-05 remains open.

## Test commands

```bash
bash scripts/dev-db.sh run --test security
bash scripts/dev-db.sh run --test api_v1
cargo test --locked --lib media::subprocess_tests
cargo test --locked --lib http::api::cookies::tests
bash scripts/dev-db.sh exec python3 scripts/do-prechecks.py --no-color
```

## S3-05 review package

The independent reviewer should receive:

- this document;
- `design/architecture/06-auth-and-security.md`;
- OpenAPI `1.6.2` and its provenance;
- source/test tree at the candidate revision;
- gate output;
- disposable DB/media/provider fixture instructions (`docs/development.md`,
  `docs/admin-fixtures.md`, `docs/decentdb-adapter.md`);
- Auth UI README and build/test output;
- explicit acceptance of limitations: no real device/provider/production
  credentials, no independent approval yet.
