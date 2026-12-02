# Changelog

## Unreleased — compatibility/CLI remediation (2026-12-02)

- Re-pinned the vendored contract to the current consolidated `1.0.1` artifact
  (no release tag; OpenAPI 3.1.0, contract `1.0.1`, URL major 1, SHA-256
  `ac886a264ca030062ed611ebb6aa88ae04eeb70ac8fcb2f64b6ca1df9abf9a8b`,
  505,260 bytes; 174 paths / 199 operations / 89 administrative operations /
  245 schemas). The operation catalog was regenerated. Thirteen newly published
  administrative operations (account invitations, catalog editing and credits,
  merge journal, owner artworks, storage asset detail) still need CLI command
  coverage and are tracked as follow-up work.
- Aligned generated automation scopes with the API authorization table:
  `providers.read|write` for provider circuits, `operations.read|write` for the
  job collection and delivery-notification administration, and
  `listener.read|write` for playlists, MQL, history, notifications, shares and
  user-state. Added credential-store preflight (native `systemd-creds 256+`
  round trip; the packaged Debian layer rejects interactive login before any
  network request) and launcher private-CA support
  (`MELODEE_CA_FILE`/`MELODEE_CA_BUNDLE`, read-only mount, verification always
  on). See `design/evidence/PROD-CLI-QUALIFICATION.md`.
- The previous `1.0.1` pin below remains historical evidence for the earlier
  artifact; the recorded 45/45 live run used the `1.0.0` baseline.
- Verified and adopted the official upstream release tag `v1.0.0` (annotated tag
  object `ab66dfc2…`, commit `f77dba9ea1b85bece26cb72b19088f3f41087371`,
  source development revision `99148fd3…`) and vendored the exact committed
  artifact: OpenAPI 3.1.0, contract `1.0.0`, URL major 1, SHA-256
  `98abbf13982c2ee9bcfccc3a0848b0002308467edefa169c4c79e952cf462f34`,
  438,851 bytes, **159 paths / 183 operations / 76 administrative / 214 schemas**.
  The development-era 1.6.2 pin is history; the transition is a single reviewed
  re-pin with no highest-version selection or downgrade bypass.
- Regenerated the 183-operation catalog and audit evidence. The 1.6.2→1.0.0
  comparison shows zero removed operations/ids, 69 added operations and nine
  changed auth/response shapes; the previous 114 operations are a strict subset.
- Implemented C5 listener state: server-owned MQL (fields/validate/execute/
  preview), static/dynamic/concert playlists with stable occurrence ids,
  deliberate repeats, revisions, sections, moves, full order, export/snapshot and
  replay-safe create/append/replace import; independent favorite/rating/dislike;
  preferences/genre exclusions/autoplay; idempotent play reporting, qualified
  history/recent/statistics; two-phase user-state export/inspect/preview/apply,
  conflicts and unresolved reference review; public sharing and notifications.
- Adopted the actual 1.0.0 authorization boundary: the device grant issues a
  scoped 30-day **automation** credential and is never refreshed. Added a separate
  native magic-link/bootstrap **interactive session** with `rotateAtMillis`,
  single-flight rotation and one bounded 401 retry, plus session/identity/passkey/
  automation/compatibility account-security commands. The transport's
  interactive-session requirement for listener state is surfaced as
  `INTERACTIVE_SESSION_REQUIRED`, not bypassed.
- Completed C6 administration: **76/76** operations, adding account lifecycle/
  capabilities/sessions, job inventory, storage asset/inbound inventory, review
  evidence, delivery notifications, metrics and editorial Track genres; generated
  the 76-row coverage matrix. `admin jobs list` and delivery notifications are
  interactive-session-only routes in the 1.0.0 transport and are documented as
  such.
- Adopted CalVer `2026.11.0-rc.1` with `VERSION`, Cargo package/lock and
  `release/metadata.json` agreement; added `melodee version` and separate CLI/API
  contract reporting, `scripts/release-version.py`, deterministic binary/source
  packaging, checksums, five shell completions, release CI verification,
  install/upgrade/rollback docs and signing preparation. Nothing is signed or
  published.
- Live qualification against the exact v1.0.0 API: **45/45 checks PASS**, including
  C5, the 76-operation administrative surface, magic-link login through a
  loopback SMTP sink, secure storage, session refresh/logout, revocation and
  scope/capability denial. Fast suite: **142 passed, 0 failed, 1 ignored**.
  Resource check: 600,000 streamed CSV rows in ~1.06 s at ~15.8 MiB peak child
  RSS; 274 live CLI commands averaged 0.234 s.
- Hardened closed-pipe behavior for JSON/CSV/table/streamed stdout; a closed
  consumer is a normal successful exit with no diagnostic.

## Unreleased — OpenAPI 1.6.2 and remediation closure (2026-11-29)

- Re-pinned committed upstream `480eb9e`: OpenAPI `1.6.2`, 102 paths / 114
  operations / 62 administrative operations, SHA-256
  `78db671ecada66155acf852872eedf872b0985bb7681ebab0d0c4edfb9d5bea1`
  (211,898 bytes). The dirty sibling worktree was not used.
- Independently diffed 1.6.0 → 1.6.2: exactly six changed operations, three added
  schemas, zero added/removed operations, zero security-scheme or content-type
  changes outside the six. Evidence: `OPENAPI-1.6.0-TO-1.6.2.*`.
- Verified API-R01–R04 end to end: schedule retirement (204, idempotent, 404,
  history retained), shared eight-scope vocabulary with 422 unknown-scope
  rejection and read/write/least-privilege enforcement, documented ingestion
  range/timezone/DST/CSV semantics, and raw JPEG/PNG upload with limits,
  replacement, variants, ETag/304 and provider fetch.
- Removed obsolete accommodations: no expected schedule-delete 500, no
  undocumented report-parameter limitation, no generic-JSON artwork limitation.
- Added public `artwork show ID --revision N --size 100|250|500 --out FILE`
  with streamed private output, ETag reporting and conditional 304 handling.
  Device login now uses the contract-generated eight-value `AUTOMATION_SCOPES`
  rather than a hand-maintained duplicate.
- Reconciled the 93-operation defect set: 93 operations still have at least one
  schema-less 4xx/5xx response in both 1.6.0 and 1.6.2; the CLI preserves actual
  status/body/request id. Artwork variant cache headers/304 also remain
  undocumented. Evidence: `CONTRACT-AUDIT-1.6.2.md`.
- Live suite: **31/31 checks PASS** (22 C3/system + 3 C4 + 6 C6), all 62 admin
  operations positive, four upstream server tests. Fast suite **124 passed, 0
  failed, 1 ignored** across eight targets. Source packaging is deterministic
  across two `SOURCE_DATE_EPOCH=0` runs.
- Performance: 600,000-row streamed CSV median 1.08 s, 14,080 KiB median peak
  RSS, startup 0.0034–0.0045 s. A same-session baseline build measured 1.08 s /
  13,892 KiB; no material regression. See `design/evidence/C6-PERF.json`.

## Unreleased — OpenAPI 1.6.0 and complete C6 fixture coverage (2026-11-29)

- Re-pinned the exact committed upstream artifact at `185adb67…`: OpenAPI 3.1
  contract `1.6.0`, 102 paths/114 operations, SHA-256
  `8b1bf3f6cfbd753098e25e9e3e83fb8169c0b240c36c3a02fd0bd6917a8331f9`, size
  207,451 bytes. The dirty sibling worktree was not used.
- Regenerated the 114-operation catalog and implemented the two new
  capability-gated operations as `admin jobs enqueue-ingest` and
  `admin jobs enqueue-normalize`, with local path/generation validation and
  typed mock tests.
- Reconciled the administrative operation count: 60 was the 1.5.4 tag/path
  (also prefix) count; 1.6.0 adds two admin-tagged enqueue operations for 62.
  The 64 figure is 62 C6 operations plus the two auth-tagged C4 lifecycle
  operations (`logoutSession`, `selfRevokeAutomationToken`). See
  [operation count reconciliation](design/evidence/OPERATION-COUNT-RECONCILIATION.md).
- Expanded the disposable live suite with real fixtures for the nine former
  gaps: failed-job retry, second mounted volume with immediate and queued moves,
  alternate preferred asset, open-review resolution, loopback provider artwork
  fetch, provider circuit open/reset, asset lock/unlock, and native
  ingest/normalize jobs. Live result: **30/30 checks PASS** (22 C3 + 3 C4 + 5 C6);
  all 62 admin operations positive.
- Fast suite: **117 passed, 0 failed, 1 ignored** (33 unit, 15 C3 mock, 11 C6
  mock, 10 CLI, 22 CLI-extra, 7 formats, 8 legacy structural, 11 legacy verify).
- Performance re-run (3 runs): 600,000 streamed CSV rows, 14,777,797 bytes,
  1.05 s median wall (1.05–1.10), 14,092 KiB median peak child RSS
  (13,832–14,512), startup 0.0034–0.0044 s. No consistent regression; the
  previous run was 1.22 s / 14,140 KiB / 0.0039–0.0056 s.
- Re-verified the four previously reported upstream contract defects against
  committed 1.6.0: none is remediated (schedule delete 500, three-value token
  scope enum, missing report range/timezone parameters, JSON artwork upload
  declaration). Uncommitted sibling 1.6.2 work was not used. See
  [upstream defects](design/evidence/UPSTREAM-DEFECTS.md).

## Unreleased — OpenAPI 1.5.4 and C6 administration (2026-11-29)

- Re-pinned the exact committed upstream artifact at `9498dfc2…`: OpenAPI 3.1
  contract `1.5.4`, 100 paths/112 operations, SHA-256
  `a2bed335602f8d585f8ec3f7681e6831d69711a234337a880634d8c1cac3a1bd`.
- Added a deterministic generated operation catalog and gate drift check; every
  administrative operation has a tested CLI command and granular scope.
- Added C6 reports (six families, JSON/table/streamed CSV, `--out`, snapshots),
  job controls/schedules/run-due/cancel/retry/progress and SSE events, storage
  volumes/moves/quarantine, catalog locks/classification/aliases/reviews/
  corrections/legacy/quality/match/merge-split, artwork, provider circuits and
  generic `admin api OPERATION_ID`.
- Added destructive `--yes` confirmation before mutation, `SCOPE_REQUIRED` versus
  `CAPABILITY_REQUIRED` diagnostics, offline `admin coverage`, and a 60-operation
  coverage matrix with per-operation live/limitation status.
- Extended C4 to all eight granular scopes, absolute device verification URI,
  approval consent details, and C6-scoped stored credentials. No refresh endpoint
  exists, so no refresh flow was invented.
- Live disposable suite: 29/29 checks (22 C3 + 3 C4 + 4 C6), including reports/CSV,
  a real queued job and SSE, quarantine/release, merge/split, artwork and
  scope-versus-capability denial. Performance: 600,000-row streamed CSV at
  14,140 KiB peak RSS and 1.22 s on the fixture.
- Recorded upstream limitations: schedule delete after an occurrence returns 500;
  automation-token scope enum is stale at three values; report query parameters
  and raw artwork upload are under-documented; no C5 endpoints or job-list route
  is published.

## Unreleased — C4 native authentication and contract 1.1.0 (2026-11-29)

- Refreshed the pinned OpenAPI artifact byte-for-byte to upstream
  `3c542147…`, contract `1.1.0`, SHA-256 `b2e58198…db07`; added the device
  authorization and automation self-revoke operation checks.
- Aligned `Membership.track` with the corrected `TrackRef {id,title}` schema and
  added canonical-UUID validation for public path identifiers; the client still
  never consumes internal database keys.
- Added native `auth login` using `POST /auth/device/code` and
  `POST /auth/device/token`: registered public client, least-privilege scopes,
  human code/verification URI, server interval, pending/slow-down/denial/expiry,
  bounded transport retries, one-time issuance and no token output.
- Added encrypted Linux credential storage through user-scoped
  `systemd-creds` (256+), keyed by profile and server, mode 0600, with no
  plaintext fallback. Explicit environment/token-file automation remains
  supported and takes precedence; login/logout refuse mixed sources.
- Added `auth status [--verify]` and `auth logout [--local-only]`; logout uses
  `DELETE /auth/automation-tokens/self`, distinguishes remote revocation from
  local removal, and retains the local credential when the server is unavailable.
- Extended the live harness with real device approval via an authorized recent
  disposable session, profile isolation, read-scope denial, denial, interruption,
  pending/slow-down, replay rejection and self-revocation. The relative
  verification URI/browser UI and production auth qualification remain pending.
- C4 evidence: [design/evidence/C4-AUTH.md](design/evidence/C4-AUTH.md).

## Unreleased — C3 secured client (2026-11-29)

- Pinned upstream OpenAPI 3.1 contract (initially `1.0.0`; refreshed to `1.1.0`
  in the C4 entry above), added a gate drift check and ADR 0006 (handwritten
  typed client).
- Added `server status|capabilities`, global `search`, Artist/Release/Track
  listing and inspection, and favorite list/show/add/remove with bounded
  pagination, typed DTOs, server error/correlation preservation, additive-field
  tolerance (including liveness), and URL/query encoding tests.
- Added disposable scoped automation-token input through
  `MELODEE_AUTOMATION_TOKEN` or a private `--token-file`; non-loopback HTTP is
  refused for authenticated operations; tokens are never accepted as CLI values,
  config, URLs or output. Production auth remains C4.
- Added a reproducible real-service harness (`scripts/c3/live.py`) that builds a
  clean upstream API, isolated PostgreSQL/Storage Volume/synthetic media, drives
  the compiled CLI over HTTP, runs four upstream S1-06 server tests, measures
  resources and cleans up. Result: 22 checks PASS; report and flagship acceptance
  mapping committed.
- Recorded the initial upstream `Membership.track` schema/serialization mismatch
  (corrected by upstream 1.0.1/1.1.0) and the disposable credential's inability
  to self-revoke through the API (superseded by the C4 self-revoke endpoint).

## Unreleased — verification and C2B (2026-11-29)

- Added the authoritative schema-1 `legacy verify` command: manifest
  checksum/count/schema verification, evidence relationship checks, and a
  deterministic redacted preparation report. Synthetic fixtures cover repeat,
  Unicode, quoted titles, missing/contradictory evidence and failure windows.
- Qualified `legacy verify` read-only against the authoritative export (exit 0,
  0 problems, 12,908 KiB peak RSS); no apply, canonical resolution or credential
  import.
- Reworked legacy ZIP handling: single-root or flat layout, central-directory
  duplicate detection, stricter path/type/expansion bounds, no extraction.
- Expanded C1/C2A acceptance coverage (config locking/symlinks/secrets, liveness
  MIME/redirect/timeout/size/base path, output/CSV/terminal safety, draft bounds).
- Hardened `do-prechecks.py`: locked metadata, compiler-warning failures,
  dependency licence/ban/source policy and RustSec advisories; CI installs pinned
  `cargo-deny 0.20.2`.
- Added `sha2` for manifest verification, upgraded `zip` 2.6.1 → 9.9.0 to fix
  RUSTSEC-2026-0547/0548, and reviewed the resulting lock/licence/advisory graph
  (no ignored advisory).
- Corrected the bootstrap evidence, status ledger, acceptance matrix and user
  docs; added the observed [API v1 dossier](contracts/api-v1.observed.md) and
  exact [C3 blockers](design/evidence/C3-BLOCKERS.md). At that checkpoint no
  secured client was implemented; the C3 section above supersedes that state.

## 0.1.0 — starter candidate (2026-11-29)

- Separate Rust CLI foundation with profile configuration, bounded liveness, diagnostics, local capabilities, JSON/table/CSV reports and completion commands.
- Provisional static/dynamic Playlist and concert draft validation; bounded legacy JSON/NDJSON/ZIP structural inspection; historical MQL wrapper inspection.
- Upstream CMA 0.2.0 and S1-04 implementation ledger alignment; API-owned contract boundary; PRD, SPEC, work packets, ADRs, acceptance, evidence, and user docs.
- No secured API integration, migration apply or production qualification; the initial bootstrap environment could not compile or run the gate.
