# Security verification

This file records executed security evidence for the corrective working tree.
It is not a penetration test or an independent acceptance decision.

## Storage containment (DATA-16, NEW-07)

- `Volume::open_object`/`read_object` resolve every parent component through a
  no-follow descriptor chain and verify the opened inode against the no-follow
  stat. Streaming, public-share streaming, Jellyfin/OpenSubsonic streaming,
  artwork, passkey protected keys and probe verification all use that boundary.
- `VerifiedSource` walks from the trusted release root with
  `libc::O_NOFOLLOW` and `O_DIRECTORY`, then keeps the verified descriptor alive
  through probing, hashing, publication and fingerprinting. No production caller
  uses the old lexical `object_path`; it is compiled out of release builds.
- `api_v1::stream_refuses_an_object_directory_replaced_by_a_symlink` plants a
  symlink for an intermediate object directory and asserts the HTTP response is
  not `200` and does not contain the outside marker; normal playback resumes
  after restoration.
- `storage` suite: 20/20 pass, including symlinked parent/file, concurrent shard
  replacement, mount loss, read-only staging, abrupt termination and reclamation.
- `ingest::source` tests reject final and intermediate symlinks and a replaced
  file while accepting a valid nested media path.

ARM64 runtime execution was not available. Because the code now uses
`libc::O_NOFOLLOW`, the x86_64-only hardcoded constant cannot silently become
`O_LARGEFILE`; actual aarch64 execution remains a platform-qualification note.

## Authorization and authentication

- The authentication middleware checks the administrative capability before any
  request-body extractor runs, so an ordinary account cannot distinguish a valid
  body from an invalid one (403 before 415/422).
- `security::every_published_admin_operation_is_behaviorally_authorized` derives
  every `/api/v1/admin/` operation from the authoritative OpenAPI artifact and
  exercises anonymous, ordinary, fully authorized interactive and fully scoped
  automation credentials. It also fails when an operation lacks a scope,
  interactive-only classification or capability gate. Result: PASS (8/8 security
  tests).
- `security::sensitive_admin_mutations_require_recent_interactive_proof` proves a
  fresh session passes, a 10-minute-old session gets
  `reauthentication_required`, and an automation token cannot satisfy step-up.
- Account, storage and mail-diagnostics administration are interactive-only; job
  operations scopes no longer delegate them.
- `GET /api/v1/auth/principal` intersects account capabilities with the
  credential's scopes. A limited token from an account holding
  `admin_jobs/admin_accounts/admin_storage` advertises only `admin_jobs`, cannot
  reach account or storage administration, and still reaches metrics.
- Native listener state, ratings, dislikes, genres, autoplay, listening stats and
  MQL read/validate/execute are explicitly scoped; positive and negative cases
  pass.
- Cookie refresh additionally requires the double-submit CSRF token; missing,
  wrong and valid proofs are tested. The Admin UI sends the header on refresh.
- SEC-07 lost-response: both applications in one real browser context, browser
  refresh aborted before the API, upstream transaction committed out-of-band and
  its response discarded, retry with the consumed cookie rejected as replay and
  the family revoked. Web Locks enabled/disabled both 8/8; no second grant.
- One-time recovery, device token, magic link, passkey and invitation
  finalization commit consumption, revocation and issuance in one transaction;
  the old restore helpers are removed. Rollback and concurrent single-redemption
  tests pass.

## Retired contacts and last usable path

- `usable_paths`, unlink, contact retirement, passkey revocation, notification,
  admin account counts, invitations and bootstrap all filter
  `retired_at IS NULL`.
- Contact retirement, identity unlinking and passkey revocation take the same
  per-account advisory lock and enforce the last-path invariant inside the
  transaction. Two concurrent removals admit exactly one.
- A retired-only installation is not considered to have a durable sign-in path.

## Anonymous admission and provider bounds

- Admission budgets apply to magic-link/recovery request, device code, passkey
  start, Google start, Google token, device token, invitation accept and
  bootstrap.
- Forwarding headers are trusted only when the immediate peer is inside an
  explicitly configured `MELODEE_TRUSTED_PROXIES` CIDR; the rightmost non-proxy
  hop becomes the source. Spoofing from an untrusted peer is ignored.
- Device attempt reservation holds a per-account advisory lock; 25 concurrent
  reservations admit exactly 10.
- JWKS fetches use a shared client with a 5 s timeout, release the cache lock
  across I/O, coalesce concurrent refreshes and enforce a 45 s forced-refresh
  cooldown. Twenty concurrent forged key ids cause at most two fetches; genuine
  rotation is discovered after the cooldown.

## Private artwork and credential boundaries

- An active share alone no longer authorizes the global playlist-artwork route.
  Anonymous and unrelated accounts receive 404; the owner receives
  `private, no-store` on both 200 and conditional 304.
- Test-credential parsing, seeding and environment names are compiled only under
  `debug_assertions`. `cargo build --release --locked --bin melodee-api` succeeds
  and `strings` finds zero occurrences of `MELODEE_ALLOW_TEST_CREDENTIALS` or
  `MELODEE_TEST_AUTOMATION`.
- `MELODEE_DEBUG_ADMIN` stderr diagnostics are removed from production store
  paths; the API access log carries the same `x-request-id` echoed to the edge.

## Vulnerability reporting (PROD-35)

`python3 scripts/security-route.py check` was executed and returned:

```text
PASS: private vulnerability reporting is enabled for melodee-project/melodee
      private report form: https://github.com/melodee-project/melodee/security/advisories/new
```

`SECURITY.md` was updated to the verified enabled state. This session did not
change any GitHub setting.

## Security gates executed

- API full gate: 35/35, including unit, database, ingest, API, security, media,
  soak, failure-recovery, object-ownership, dependency and advisory checks.
- Admin UI and Auth UI gates: PASS (format, lint, typecheck, contract, versions,
  secrets, licences, dependency audit, unit tests, production build).
- CLI gate: 17/17, including live `systemd-creds` round-trip tests and dependency
  policy/advisories.
- Edge: real nginx 1.29.2 validates routing, redirects, 404, HSTS, request-id
  correlation and rate limits.
