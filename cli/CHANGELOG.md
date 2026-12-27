# Changelog

## [Unreleased]

## 2026.12.16 — Artist alias management, ingestion diagnostics, and contract 1.21.0 (2026-12-27)

### Added

- Added `melodee admin catalog artist alias-list`, `alias-update`, and `alias-delete` subcommands to list, edit, and remove administrative Artist aliases (`ADR-0024`, `ADR-0098`).

### Changed

- Updated `melodee metadata inspect` (`shared/melodee-metadata` and `cli/src/local_metadata/directory.rs`) to bind CUE `FILE` stem references (`.wav` → `.flac`/`.mp3`) onto discovered audio tracks, map vinyl side+track filename prefixes (`A1`–`L30`) to sequential track numbers, unify edition/punctuation equivalence, support unescaped inner CUE quotes, and decode Latin-1/CP1252 CUE sheets with standalone lowercase accented tokens (`ADR-0090`, `ADR-0094`, `ADR-0097`).
- Pinned the vendored OpenAPI contract to `1.21.0` (`320` paths, `390` operations, `219` administrative operations, `528` schemas) and added Artist alias subcommands for `admin catalog` (`ADR-0016`, `ADR-0024`, `ADR-0098`).

## 2026.12.15 — Agent catalog ergonomics and contract 1.20.2 (2026-12-26)

### Added

- Added `melodee admin catalog artist inspect <ARTIST_OR_UUID> [--include-curation-cards] [--max-releases N]` to resolve an Artist by UUID or search name and return Artist metadata, Artist aliases, Releases with per-Release aliases, and optional Curation cards in one call (`ADR-0024`, `ADR-0098`, `ADR-0106`).
- Added `--if-missing` to `melodee admin catalog artist alias` and `melodee admin catalog release alias-add` (returning `status: "already_exists"` on HTTP 409 instead of failing), and added `melodee admin catalog alias-apply --file <PATH_OR_-> [--dry-run] [--yes]` for previewed, deduplicated batch Artist and Release alias creation (`ADR-0098`).
- Wired `melodee admin curation confirm-candidate` and `reject-candidate` with `--release-id` (plus optional `--reason` on reject) and `--data-file` support (`ADR-0106`).

## 2026.12.14 — Curations, Acclaim, PAT ergonomics, and contract 1.20.0 (2026-12-25)

### Added

- Added Personal Access Token (PAT) ergonomics (`melodee auth whoami`, authenticated `melodee auth status --verify` against `/api/v1/auth/principal`, `melodee auth revoke-self --yes`, and PAT docs/help updates) and full CLI coverage for all remaining CLI-applicable `/api/v1` endpoints (`melodee auth contacts`, `melodee account`, `melodee artwork owner`, `melodee chart`, `melodee server catalog-stats`, `melodee artist relationships`, `melodee track random`/`stream`, `melodee playback presence-set`/`presence-clear`, and `--kind artist|release|track` support on `favorite` and `listener state`/`rating`/`dislike`/`pin`) (`ADR-0024`, `ADR-0030`, `ADR-0031`).
- Added `curation` owner-kind support to `melodee admin artwork upload`, `fetch`, and `owners`, added `melodee admin curation cover-upload` and `cover-fetch`, added `--cover-file`/`--cover-content-type`/`--cover-url` to `melodee admin curation apply`, and added `--apply`, `--yes`, `--cover-*`, stdin `--file -`, `--worksheet`, full metadata override flags (with auto-slugified `sourceKey` from `--source-name`), and diagnostic-gated publication to `melodee admin curation import` (`ADR-0100`, `ADR-0106`, `ADR-0107`, `ADR-0109`).
- Added `melodee admin reports acclaim` and the Curation overview, completion, appearances, missing-Artist, by-Artist, decade-genre, overlap, source, progress, acquisition-plan and view commands, plus `melodee admin curation explain`, membership-card, `confirm-candidate`/`reject-candidate`, reconcile/recalculate and saved-view commands (`ADR-0106`–`ADR-0109`).
- Curation source create/update bodies accept an optional `refreshScheduleId`, including an empty value to clear the binding (`ADR-0107`).
- Added `melodee admin curation` commands for URL/paste/file imports, import preview/apply/cancel, Curation list/show/update/archive/restore/export, edition activation, source management, reference preference/merge/split, entry splitting, qualification-policy preview/set and edition listing. Added `melodee admin reports curation-missing` with exact four-column CSV or JSON output (including `occurrences`, `editionIds`, and optional `limit`/`offset` paging) and `curation-completion` ignored counts (`ADR-0106`–`ADR-0109`).

### Fixed

- Added `image/webp` support to `melodee admin accounts avatar-upload` and `avatar-show` (`ADR-0049`).
- `melodee admin reports acclaim` honors `--limit` when boundary ties are not requested (`ADR-0106`, `ADR-0109`).

## 2026.12.12 — MusicBrainz mirror, server logs, and contract 1.18.0 (2026-12-22)

### Changed

- Re-pinned the vendored OpenAPI contract to `1.18.0` (`274` paths, `336`
  operations, `165` administrative operations) and updated `melodee admin
  coverage` for the additive MusicBrainz mirror (`ADR-0104`) and unified server
  log (`GET /api/v1/admin/logs`) operations (`ADR-0016`).
- Updated `zip` dependency to `9.10.0`.

## 2026.12.11 — artwork manager and configurable artwork size (2026-12-22)

### Added

- New `admin artwork` subcommands expose durable searches (`searches`,
  `search-show`, `find`, `preview`), scheduled nightly preview/run, provider
  readiness, Artist artwork totals, purpose lock/unlock, revision restore,
  proposed identity evidence, exclusion list/revoke and queued review-only
  alternatives search/status/preview/select (ADR-0016, ADR-0100).

### Changed

- `admin artwork upload` and `admin accounts avatar-upload` now validate the
  file against the server-reported `maxArtworkBytes` from capabilities instead
  of a fixed 10 MiB constant; when an older server omits the field, the API
  remains the upper-bound authority. Help and `admin coverage` text describe the
  server-configured maximum (ADR-0101).
- The vendored contract now has 328 operations (159 administrative). `melodee
  admin coverage` reflects the additive artwork-search, provider-status, lock,
  restore and exclusion operations; existing commands and flags are unchanged
  (ADR-0016, ADR-0100). CLI user documentation now reports the current
  267-path / 328-operation / 159-administrative surface and places the new
  artwork subcommands under `Added`.

### Fixed

- Local NFO diagnostics now recognize bracketed track positions, `|`
  separators, nested XML `<track>` entries, XML headers followed by a plain tracklist and
  trailing `[mm:ss]`/`(mm:ss)`/`hh:mm:ss` durations, and no longer include those durations in reported track
  titles (ADR-0090, ADR-0094, ADR-0097).
- Local metadata diagnostics now accept legacy single-byte sidecars whose bytes
  decode identically in CP1251 and CP1252 (labelled `CP1251/CP1252 shared`), and
  ambiguous legacy decode diagnostics name CP1251 and CP1252 with the byte
  offset and source line of the first differing byte (ADR-0094, ADR-0097).

## 2026.12.10 — offline metadata diagnostics and sidecar parsers (2026-12-19)

### Added

- `melodee admin catalog release alias-list|alias-add|alias-update|alias-delete`
  manage scoped Release aliases through the additive ADR-0098 operations
  (mutations require `--yes`), and `melodee admin ingest sidecar-inspector` /
  `sidecar-inspect FILE` expose the read-only ADR-0099 sidecar manifest and
  bounded multipart parse. `admin coverage` maps all 140 administrative
  operations to reviewed command paths.

- Local `metadata` discovery (`scan`, `inspect`, `parse-sidecar`, `parsers`)
  now supports `.pls`, `.xspf`, `.md5`, `.sha1`, `.sha256`, `.ffp`, `.lrc`,
  `.ffmeta`, and `.toc` sidecars as well as whipper, dBpoweramp, and
  CUETools/CUERipper rip logs, scene NFOs, and CTDB `.accurip` reports
  (ADR-0097).

### Added

- Local metadata diagnostics (ADR-0097) that need no server, profile, credential,
  PostgreSQL, audio or network: `--parse-sidecar`, `metadata parse-sidecar`,
  `metadata parsers list|show`, `metadata inspect|generate|validate` and
  `metadata scan --recursive --report-unsupported`. Reports include stable
  outcomes and reason codes, source locations, counts, conflicts and bounded
  verbose/explain traces. `--show-metadata` exports only the normalized v2
  contribution, and `--out` writes atomically without replacing inputs or
  existing files. The CLI source archive and image build now include the shared
  crate source without duplicating it.

## 2026.12.9 — public profiles contract and artwork re-pin (2026-12-18)

### Added

- `melodee admin artwork upload` now accepts `.webp` files, inferring
  `image/webp` from the extension (or from an explicit `--content-type
  image/webp`). Avatar uploads remain JPEG/PNG only.
- `melodee admin artwork fetch` now works against public HTTPS image URLs without
  requiring a configured provider allowlist; `MELODEE_ARTWORK_PROVIDER_HOSTS`
  remains an optional host restriction (ADR-0096). Help and documentation now
  describe this behavior.

### Changed

- Re-pinned the vendored OpenAPI contract after the additive Release
  `hasPrimaryArtwork` field. No CLI command or output changed; the generated
  operation catalog now pins the updated contract digest.
- Re-pinned the vendored OpenAPI contract after the additive public listener
  profile, catalog artwork WebP upload and artwork URL fetch description changes
  (contract `1.15.0`; 303 operations / 395 schemas; SHA-256
  `8845ba3baac4e8615f55b4a8cf24433c73d53b21eb9eaf2246f0d38ea1c949b9`) and
  regenerated the operation catalog. No new CLI command is added by this change.

## 2026.12.8 — inbound action command and contract 1.14.0 re-pin (2026-12-18)

### Added

- `melodee admin storage inbound-action --volume <id> --path <relative>
  --action retry|ignore|unignore|metadata [--reason TEXT]
  [--metadata-file FILE] [--yes]` wrapping the additive ADR-0094 inbound action
  operation. Mutating `ignore`/`metadata` actions require `--yes`; metadata JSON
  is bounded to 256 KiB and must be an object.

## 2026.12.7 — contract 1.13.0 re-pin (2026-12-16)

- Re-pinned the vendored OpenAPI contract to `1.13.0` (SHA-256
  `878a2aee90edaae99712b4a678e087bc590cd14649b8f0ebdb94dd78dbab0ae1`; 242 paths,
  296 operations, 133 administrative operations, 383 schemas) and regenerated
  the operation catalog.
- Added read-only `melodee admin storage inbound-reviews --volume <volume-id>
  [--path relative/dir] [--limit N] [--review-limit N]` for
  `GET /api/v1/admin/storage/inbound/reviews`, including local rejection of
  absolute/traversal paths and bounds outside 1..=200. The command requires both
  `admin_storage` and `admin_catalog` and never resolves or rejects reviews.

## 2026.12.4 — drop janitor follows the watcher drop (2026-12-13)

- `melodee admin drop-janitor` no longer defaults `--drop-directory` to
  `incoming`. Omitting the flag lets the API resolve the directory the volume's
  automatic-ingest watcher scans (ADR-0081, refining ADR-0067 §4.2), so a watcher
  on `complete` is actually cleaned. Pass `--drop-directory` to override the
  watcher explicitly.

## 2026.12.3 — reporting, configuration, Doctor, Artist merge and review-deletion parity (2026-12-13)

- Re-pinned the vendored contract and regenerated the operation catalog
  (234 paths, 287 operations, 126 administrative operations, 363 schemas;
  SHA-256 `37c0a8dcec2cfc7dbd627d0360a29a86a63b3f08b0f269b79618ee9a0932bac7`).
- Added the ADR-0074 Artist merge surface: read-only
  `admin catalog artist merge-preview ID --target-artist-id ID`, the one-way
  audited `admin catalog artist merge ID --target-artist-id ID --reason TEXT
  --mappings-file FILE --yes`, and the read-only `artist merges` /
  `artist merge-show` report inventory. An Artist merge has no split or undo;
  its report is distinct from the reversible Track merge journal.
  Classified `/api/v1/admin/artist-merges` as `catalog.admin.read` in the
  generated scope map so the catalog cannot drift from the API route policy.
- Added `admin configuration` (redacted read-only environment view) and
  `admin doctor` (bounded system checks), `admin reports completeness`,
  `admin reports missing-release-artwork|missing-artist-artwork`, and
  `admin catalog reviews-delete ID ... --yes`.
- Made `melodee --version` report the pinned contract from a checked literal; a
  test now fails if the displayed pin and the generated pin diverge.
- Refreshed the README, user guides and contract summaries for the 1.7.0
  surface. The CalVer version is assigned at release time.
- Track metadata editor and tag write-back parity:
- Extended `admin catalog track update` with optional sort title, comment, BPM,
  membership placement and Release-context fields.
- Added `admin catalog track tags` and `admin catalog track write-tags` for the
  additive Track tag projection and media write-back operations.

## 2026.12.2 — ADR-0063 contract 1.6.0 re-pin (2026-12-10)

- Re-pinned the vendored OpenAPI contract (SHA-256
  `6990fd53df470d09e22a5d3ae2c8d36cba4a3d6e559eabff908ee8126193c98e`; 222 paths,
  275 operations, 114 administrative operations, 331 schemas) and regenerated
  `src/generated/operations.rs` for the five additive ADR-0063 Artist
  Relationship operations.

## 2026.12.1 — contract re-pin and dependency hygiene (2026-12-09)

- Re-pinned the vendored contract to the current `1.5.1` artifact and refreshed
  the generated operation catalog, contract version/digest and release metadata.
- Updated the locked `serde` family to remove the yanked `1.0.229` pin.
- No CLI command surface was removed; additive profile and now-playing
  operations are present in the generated catalog.

## 2026.12.0 — owner-authorized initial production release (2026-12-06)

- First real Melodee release: container images are published from this
  repository to GHCR and deployed to the owner's homelab production server
  (see design/SETUP-SERVER.md). Product version tracks the API version per
  ADR-0045.

## Unreleased — dynamic playlist CLI parity (DP-08)

- Added dynamic-definition CLI parity: `--scope personal|catalog`,
  `--order`, `--max-tracks` and `--active` on create; catalog definition update;
  `playlist activate`/`deactivate`; metadata list/show filters; server-owned
  draft and saved preview; `melodee-dynamic-playlist/1` definition export;
  evaluated `melodee-playlist-snapshot/1` export (replacing the previous
  snapshot-as-definition alias); plan-based definition import; snapshot import
  through the user-state reconciliation workflow; and current-account
  `listener community-sharing show|set`.
- Historical `melodee-playlist/1` static/concert create/update/import/export
  request shapes, flags and exit codes are preserved. Dynamic definition and
  snapshot outputs are atomic private `0600` files. The generated operation
  catalog now classifies the new personal and administrative route scopes.

## Unreleased — compatibility/CLI remediation (2026-12-02)

- Re-pinned the vendored contract to the current consolidated `1.0.1` artifact
  (OpenAPI 3.1.0, SHA-256
  `78c7410db250656a53b3c038577770337dec72bc9a7e77c0c4ceba6f44ac02ac`,
  176 paths / 201 operations / 90 administrative operations / 246 schemas).
- Added real commands for every administrative operation (90/90 mapped),
  including account invitations, canonical Artist/Release/Track/credits edits,
  editing vocabulary, merge journal, owner artwork, storage asset detail and
  authentication mail diagnostics; added `artist show` and invitation
  acceptance.
- Compatibility: indexed direct identity lookups, complete Artist enumeration,
  batched Jellyfin playlist reads preserving repeated occurrences and
  normalized indexed search predicates.
- Credential storage requires Linux `systemd-creds` 256+ with a real
  encrypt/decrypt round trip and no plaintext fallback; private CA bundles are
  validated and mounted read-only through the launcher.
- Automation scope mapping now covers listener and provider scopes and the jobs
  collection.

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
  in the C4 entry above), added a gate drift check and ADR-0029 (handwritten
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
