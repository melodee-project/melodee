# Melodee — implementation status register

## Current feature branch — Curations, Acclaim and Accolades (unreleased)

| Work package | Status | Evidence |
|---|---|---|
| ADR-0106–ADR-0109 | ACCEPTED under direct owner authorization | `design/ADR/0106`–`0109`; `amends: []`, `supersedes: []`; migrations 0124/0125/0126 carry no `BYTEA` |
| Curation domain, schema, import, matching, reconciliation, bounded fetch and refresh | VERIFIED implementation | Curation database suite; domain expected-score tests; fetch/extraction tests; full API gate |
| Curation admin HTTP + CLI parity | VERIFIED implementation | 319 paths / 387 operations / 216 administrative / 526 schemas; CLI gate and contract check |
| Admin UI Curation surfaces | VERIFIED | Admin UI gate, 219-check overflow sweep, 146-combination axe sweep and Curation visual route rendering; 48 Playwright tests including 200% zoom/keyboard journeys |
| S9 end-to-end qualification and scale | VERIFIED | [acceptance ledger](../../design/evidence/curations/acceptance-ledger.md); all T01–T25 PASS; `make check` re-verified at the branch tip |

The feature is not released or production-qualified. The ledger records all
T01–T25 as PASS with the documented T20 caveats (forward-only migration rather
than a historical upgrade; local/container synthetic workload).

**Governing design:** 0.2.0 · **Execution guide:** 1.0  
**Initial snapshot:** 2026-11-29, seeded from the owner's pasted S0-01 implementation report. This file is mutable; it is not an acceptance certificate or the design version. Do not reinitialize it on subsequent sessions. See [EXECUTION-GUIDE.md](EXECUTION-GUIDE.md) for packet scope, dependencies, verification and authorization policy.


## Current milestone — API 1.7.0 feature candidate (2026-12-12)

| Work package | Status | Evidence |
|---|---|---|
| ADR-0071 native playback presence and unknown-duration grace | VERIFIED implementation + automated tests; **ADR Accepted 2026-12-12** | migration 0091 bounded `playback_presence`; native stream, OpenSubsonic falsey `submission` and Jellyfin start/stop tests; store grace tests |
| ADR-0072 review-queue bulk deletion with linked Track evidence | VERIFIED implementation + automated tests; **ADR Accepted 2026-12-12** | migration 0103 links review to Track/Release; `POST /admin/reviews/bulk-delete`; queue list `reasonCounts`/`openTotal`; migration 0101 open-queue indexes |
| ADR-0073 read-only configuration, System Doctor and default administrator inbox | VERIFIED implementation + automated tests; **ADR Accepted 2026-12-12** | migration 0102 backfills active administrators and invitation defaults; `GET /admin/configuration`, `GET /admin/doctor`, security-event fan-out |
| ADR-0074 administrative Artist merge with explicit Release mapping | VERIFIED implementation + automated tests; **ADR Accepted** | migration 0104 saved merge report; preview/merge/list/detail; quality-aware consolidation, state transfer and one-way hard delete with no redirect |
| Migrations 0101–0104 | FORWARD-ONLY, APPLIED in disposable test databases | 0101 review queue indexes; 0102 notification defaults; 0103 linked review Track; 0104 Artist merge report |
| OpenAPI contract 1.7.0 candidate | VERIFIED artifact + generated consumers | 234 paths / 287 operations / 126 administrative operations / 363 schemas; SHA-256 `f7e61d55f9c4efb021c4e68dbed8ccf15d0de97b321698b8505b635c589156e8`; source development revision `498505d`; `PROVENANCE.json` records `not-published` / `not-qualified` |
| Component image publication | PUBLISHED (candidate) | `api:1.7.0` image published to GHCR from `main` (publish-images run 48884134150, source `5d68cb8`) and pinned by digest in `versions.lock.json`; the OpenAPI artifact remains `not-published`, and no tagged API release or hosted CI certification exists |
| Production deployment | OWNER-AUTHORIZED 2026-12-11; QUALIFICATION OPEN | deployment authorized for the pinned candidate; production qualification and the external ledger remain open |
| ADR-0097 shared sidecar metadata engine | **IMPLEMENTED / VERIFIED (disposable ingestion)** — shared decoding, parsers and final resolution; canonical v2 staging/readback consumed by Release/Track construction; 37 source tests and 307 API library tests pass; 59 ingest and 7 auto-ingest tests pass with the disposable harness; technical CUE boundaries and source identity remain API-owned | [metadata-discovery evidence](../../design/evidence/metadata-discovery/README.md), [behavior matrix](../../design/evidence/metadata-discovery/behavior-matrix.md) |
| Production qualification | OPEN | external ledger unchanged |

The 1.7.0 candidate is owner-authorized to proceed toward deployment but is
**not production-qualified**; the OpenAPI artifact is not published, while the
candidate image is published and pinned. ADR-0071, ADR-0072 and ADR-0073 were
**Accepted** by the project owner on 2026-12-12, as was ADR-0074.

## Previous milestone — 1.0.1 independent-review remediation (verified)

| Work package | Status | Evidence |
|---|---|---|
| Independent-review remediation | VERIFIED implementation + automated verification | [remediation-1.0.1.md](evidence/implementation/remediation-1.0.1.md) |
| Scheduler admission atomicity | VERIFIED | advisory-lock admission + concurrent PostgreSQL regression |
| Blocking work / heartbeat / cancellation / shutdown | VERIFIED | blocking-pool handlers, cancellation token, short-lease and slow-subprocess regressions |
| Live storage identity and readiness | VERIFIED (local filesystem) | live marker checks, bounded readiness probe, marker/mount-loss recovery tests |
| Share pagination and one-use playback | VERIFIED | composite string cursors, limit+1, bounded playback window, concurrent-open test |
| Terminal job notification | VERIFIED | centralized runner emission, retry-exhaustion and duplicate-suppression test |
| Manual release verification | VERIFIED (local synthetic) | tag checkout + exact-commit assertion, `release-workflow` gate check |
| Publication / deployment / hosted CI | NOT ATTEMPTED | explicit authorization required |
| Production qualification | OPEN | external ledger unchanged |

1.0.0 remains the prepared baseline tag and is not moved. 1.0.1 is the
remediation candidate; its OpenAPI cursor and playback-window changes are
documented in the remediation report.

## Previous milestone — API 1.0.0 release baseline (2026-11-30)

| Work package | Status | Evidence |
|---|---|---|
| Version baseline | VERIFIED | `VERSION` 1.0.0; Cargo workspace/packages, `Cargo.lock`, runtime/CLI, OpenAPI and provenance agree; `version` precheck |
| OpenAPI release baseline | VERIFIED | OpenAPI 1.0.0, 159 paths / 183 operations / 76 administrative / 214 schemas, SHA-256 `98abbf13…`; zero functional change from 1.8.0 |
| Contract comparison | VERIFIED | [openapi-diff-1.8.0-to-1.0.0](evidence/implementation/openapi-diff-1.8.0-to-1.0.0.md) / `.json` |
| Ecosystem versioning policy | ACCEPTED | [ADR-0016](../../design/ADR/0016-ecosystem-versioning.md), decision D38 |
| Downstream handoff | PREPARED | [docs/downstream-handoff.md](../docs/downstream-handoff.md) for CLI/Auth UI/Admin UI/Android/MeloAmp |
| Release automation | PREPARED, NOT EXECUTED | `.github/workflows/release.yml`, `scripts/release-version.py`, OCI labels; no tag/image/release created |
| Implementation (S0–S5) | COMPLETE / VERIFIED for the independent scope | Preserved from the 1.8.0 candidate; see the previous milestone and master audit |
| Publication / production | NOT ATTEMPTED | Explicitly out of scope; S6-04 and S6-05 remain HOLD |
| External qualification | OPEN | [external-qualification-ledger.md](evidence/implementation/external-qualification-ledger.md) |

Durable report:
[release-baseline-1.0.0.md](evidence/implementation/release-baseline-1.0.0.md).
The prior completion verdict remains distinct from production readiness.

## Previous milestone — 1.8.0 completion candidate (2026-11-30)

| Work package | Status | Evidence |
|---|---|---|
| AUTH-A1 browser/native session boundary | VERIFIED implementation | ADR-0015, `session_issue.rs`, boundary + schema tests, handoff |
| AUTH-A2 passkey PG-01–PG-08 | VERIFIED implementation (virtual authenticator; hardware open) | step-up, metadata, flow-cookie cleanup, capability discovery |
| AUTH-A3 refresh lifecycle | VERIFIED implementation (physical playback open) | browser cookie refresh, origin check, native compatibility |
| AUTH-A4 Google/account lifecycle | VERIFIED implementation (live Google open) | native ID-token exchange with local JWKS fixture; admin accounts |
| AUTH-A5 bootstrap | VERIFIED implementation (operator run on production-like host open) | `bootstrap_cli`, migration 0049, `docs/bootstrap.md` |
| AUTH-A6 security | self-review complete; **independent review pending** | review package addendum |
| ADM-05 account lifecycle | VERIFIED | `admin_accounts`, 76 administrative operations |
| CONTRACT-02 | VERIFIED | OpenAPI 1.8.0, 159 paths / 183 operations / 76 administrative, SHA-256 provenance, bidirectional drift tests, diff |
| S4 / S5 | VERIFIED (implementation + automated) | C1–C6, D1–D5 complete; external client/provider qualification remains |
| S6 E1–E4 | VERIFIED synthetic / package | 40K/150K/600K results, resource probe, synthetic migration rehearsal, consolidated external ledger |
| S6-04/05 | HOLD | Explicit owner authorization required |

The durable ledger for the completion goal is
[MASTER-COMPLETION-AUDIT.md](evidence/implementation/master-completion-audit.md).

## Previous milestone — 1.7.0 authorized implementation (2026-11-29)

| Work package | Status | Evidence |
|---|---|---|
| ADM-01 job inventory | VERIFIED | `GET /admin/jobs`, migration 0043, API tests, indexes |
| ADM-02 asset inventory | VERIFIED synthetic | `GET /admin/storage/assets`; 40K/150K/600K p95 measured, safe-path tests |
| ADM-03 review detail | VERIFIED synthetic | `GET /admin/reviews/{id}`, evidence/prior decisions, bounded inferred catalog text matches, stale-resolution test |
| ADM-04 admin reconciliation | VERIFIED contract | 68 operations; job/asset/review/notification and inbound browse capabilities |
| AUTH-01/02 refresh | VERIFIED implementation; independent review open | ADR-0017, `/auth/refresh`, rotation/replay/expiry/concurrency tests |
| AUTH-03 continuity | PARTIAL | disposable expiry/refresh/stream test; physical devices open |
| RES-01 subprocess bounds | VERIFIED | `src/subprocess.rs`, six deterministic fixtures, all paths converted |
| SRCH-01/02 | VERIFIED synthetic | trigram + C-collation prefix indexes, 40K/150K/600K measurements |
| CMA-01 randomized | VERIFIED synthetic | reversed, parallel and seeds 7/19/42 convergence |
| RES-02 endurance | VERIFIED disposable | 1000 cycles / 31.6 min; RSS 9,508→11,500 KiB/peak 12,264; no failures; separate-process probe now in `resources-1.8.md` |
| NOTIFY-01/02 | VERIFIED fixture | queue/worker, 429/dedupe test; live Telegram open |
| STORAGE-01 | VERIFIED disposable | read-only staging and file-size write failure; true ENOSPC/mount read-only remains external |
| BACKUP-01 | VERIFIED disposable | 29-row/two-volume restore incl. listener state, playlists, history, passkey object, artwork and shares; ranged playback smoke |
| CONTRACT-01 | VERIFIED | 1.7.0, 108 paths/120 operations, diff generated |
| SEC-01 | READY (not approved) | refreshed addendum package |

## Completion dimensions

Each packet/stage is tracked on three independent axes. This register's STATUS
column records **implementation + automated verification**; the qualification
table below records outstanding real-world evidence. A packet may be VERIFIED
(implemented and deterministically tested) while its qualification item remains
open. See `AGENTS.md` "Implementation, verification and qualification".

| Axis | Meaning | Recorded where |
|---|---|---|
| Implementation | Source, schema, interfaces exist | Packet record |
| Automated verification | Deterministic suites + full gate pass | Packet record; gate verdict |
| Real-world qualification | Proven against intended real resource | Validation gates + qualification debt below |

## Qualification debt (non-blocking for implementation)

| Item | Owning packet / gate | Requirement |
|---|---|---|
| FFmpeg packaging/distribution licence | S1-02, V12/V20 | Decide before distributing an image; local execution/testing is permitted now |
| Chromaprint packaging/distribution licence and threshold calibration | S1-02/S1-04, V04/V23 | Decide before distributing an image; similarity thresholds remain unaccepted and are never automatic |
| Real synthetic-media corpus breadth | S1-02, V12 | More encodings/malformed cases; licence-clean fixtures |
| NAS/NFS and container mount behaviour | S2-02, V11 | Supported test mounts, remount/race tests |
| Optional provider terms and credentials | S2-03, V10 | Only blocks that adapter's activation |
| Google OIDC / passkeys / real devices | S3, V06/V07 | Credentials and hardware; local test IdP/browser authenticator used meanwhile |
| Independent security review | S3-05, V06–V07 | Required before production exposure |
| SMTP/Telegram real delivery | S5-04 | Controlled local endpoints used meanwhile; external send needs authorization |
| Multi-instance session coordination and external sign-in | S3-01/S3-02, V06 | Sessions are persisted in PostgreSQL; multi-instance behavior and real sign-in remain external |
| 40K/600K datasets | S2-08, S6-01 | Generated on demand; never committed |
| Hosted CI, multi-arch, restore rehearsal | V20/V17, S5-05 | Deployment qualification |
| Real historical exports and cutover | S6-02/04/05 | Owner authorization required |

## Resume cursor

- **Stage:** API 1.7.0 feature candidate implemented and verified at packet scope,
  including native presence, review bulk deletion, configuration/System Doctor
  and Artist merge. ADR-0071, ADR-0072 and ADR-0073 are Accepted (2026-12-12). The
  contract is not published, deployed or production-qualified.
- **Next eligible:** repository-server
  review/commit of the 1.7.0 candidate (no commit is created by the agent),
  downstream application adoption, then the external qualification items in
  `external-qualification-ledger.md`. S6-04/05 remain HOLD.
- See
  [MASTER-COMPLETION-AUDIT.md](evidence/implementation/master-completion-audit.md)
  section 9 and the external ledger.
- **Repository:** `~/src/melodee-project/melodee`.
- **Branch/revision:** `main`; HEAD `498505d` (audited Artist merge) at the time
  of this update. Check `git log` and `git status` before layering work.
- **Working state:** S0–S5 are implemented and verified at packet scope for the
  independently executable scope. The current candidate carries the additive
  ADR-0069–ADR-0074 surfaces and migrations 0100–0104; the agent does not create
  commits, per the root `AGENTS.md`.
- **Last full gate (historical 1.0.1 candidate):** `scripts/dev-db.sh exec
  python3 scripts/do-prechecks.py` — exit 0, `33 checks: 33 passed, 0 failed, 0
  skipped, 0 warnings`, `RESULT: PASS`, including the `release-workflow` check and
  every configured PostgreSQL/API/ingest/security/soak suite. This is historical;
  rerun the gate against the final candidate before handoff.
- **Authorization:** local implementation, disposable development tests and local
  Git commits in `melodee-api` plus the three new sibling repositories when their
  packets become eligible. No push, publish, deploy, production or legacy access.
- **Last independent review:** Kimi K3.1 Pro review of the 1.0.0 baseline; the
  seven findings are remediated in 1.0.1 with deterministic regressions. S0-02–S0-04
  and merge/correction remain self-reviewed and still require independent review
  before their own gates
  close.
- **Known current constraints:** hosted CI has never run (the workflow, including
  the new `database` job, is authored but unexecuted); only x86_64 Linux is
  verified; helper tools (`nextest`, `cargo-deny`, `ruff`) are unpinned; no real
  corpus, media tooling, storage volume or authenticated client exists.

## Inherited S0-01 evidence (reported, not independently reproduced)

Expected record: `design/S0-01-BOOTSTRAP.md` in the actual repository. Expected implementation includes single bootstrap crate, Rust 1.100.1, typed environment config, text/JSON stderr logs, liveness-only `/healthz`, graceful shutdown, scoped Makefile suites, `deny.toml`, CI and safe environment examples. Check actual files; do not re-create them blindly. The reference machine is reported as Fedora 45, Ryzen 9 3900X, 24 threads.

| Check | Agent-reported result |
|---|---|
| Cold debug build | 8.38 s, 448 MB RSS; registry cache warm |
| Cold release build | 11.16 s, 471 MB RSS; 3.47 MB binary |
| Warm unit tests | 0.20 / 0.18 / 0.18 s, 10 passing |
| Doctest | 0.34 s, one passing |
| Integration / contract / scale smoke | 7 / 3 / 1 passing respectively; in-process, no DB/media; 2,000-request liveness smoke is not Catalog scale evidence |
| `make test-local` / `make check` | 0.55 s, 20 tests / 0.29 s |
| `cargo deny check` | Reported passing advisories, bans, licenses, sources |
| Runtime | Reported liveness, 404, text/JSON logs and graceful SIGTERM |
| Media suite | Explicit not-implemented exit 3, not a pass |
| Document manifest | Reported verified |

V20 is **reported partial**, not closed. Hosted CI, advertised architecture/container/MSRV qualification, actual workloads and unpinned helper review remain pending. Other S0-related gates (including V01–V07, V11, V16, V22–V23 and V25) remain open or unqualified in the supplied report. Check the real `VALIDATION.md`. No A30 or A45 completion is claimed. Future tool/media/metadata/artwork/auth dependency license review remains necessary before adoption. Do not infer completion of any other packet from the bootstrap tests.

## Work register

Status values: `REPORTED` (unverified inherited statement), `NOT_STARTED`, `IN_PROGRESS`, `BLOCKED`, `VERIFIED` (scoped packet evidence), `HOLD` (explicit operational approval). “Ready” is calculated from predecessors, actual current evidence and authorization; a NOT_STARTED packet is not necessarily ready. Full acceptance and validation closure is recorded in the governing acceptance evidence and [VALIDATION.md](VALIDATION.md), not inferred from packet labels. Use the actual guide for the complete gate details. For shorthand dependencies in the register, `Sx-01/02` means both Sx-01 and Sx-02, and a range means all packets in that range.

Update the status, revision/evidence and next cursor at every checkpoint. Keep earlier verified evidence unless invalidated by a relevant change; record scope and reverify affected tests. The initial register is seeded only with the pasted bootstrap report, not an inspection of the user's local Git repository.

### S0

| Packet | Depends on | Status | Revision / evidence / blocker |
|---|---|---|---|
| S0-01 — Bootstrap | — | VERIFIED | [Bootstrap record](S0-01-BOOTSTRAP.md) re-verified in the real tree; gate green. Two documentation gaps fixed: fenced code is no longer scanned as links, and the execution guide is integrated into `AGENTS.md`/`START-HERE.md`/`IMPLEMENTATION.md`. Hosted CI, multi-arch and helper pinning remain open (V20 partial) |
| S0-02 — Identity and relational contracts | S0-01 | VERIFIED | [Packet record](evidence/implementation/s0-02.md). Pure `melodee-domain` crate, `0001_catalog_identity` migration, repository-owned text-checksum migration runner, scoped identity resolution, 13 real-PostgreSQL tests, footprint/EXPLAIN evidence. V02/V03/V04/V05 advanced to PARTIAL, not closed. Gate: `PASS (with gaps) — 20 passed, 0 failed, 3 skipped` with the database harness; `19/0/4` without a database (suite:database listed as a gap) |
| S0-03 — Required validation and MQS | S0-02 | VERIFIED | [Packet record](evidence/implementation/s0-03.md). `quality` module: admission with three-state facts, versioned 63-bit mask registry, deterministic MQS-M/AQS rubric, explicit unknown/stale, preferred-asset decision with automatic upgrades disabled. 77 domain tests incl. 35 labelled vectors from `design/evidence/mqs-labeled-vectors.json`. V22/V23 PARTIAL, V24 open |
| S0-04 — Reporting contracts | S0-02, S0-03 | VERIFIED | [Packet record](evidence/implementation/s0-04.md). Operation/attempt/effect identity, disjoint outcomes, milestones with clock-skew handling, mergeable histograms, replay-safe capture (pure + `0002_reporting_capture`), playback event identity/qualification policy, metric dictionary v1 and privacy/cohort rules. 17 database tests, 109 domain tests. V25/V26 PARTIAL, V27 open |
| S0-05 — Storage spike | S0-02 | VERIFIED | [Packet record](evidence/implementation/s0-05.md). Marker-anchored volume identity, deterministic content paths, staged/atomic publication with digest re-verification, orphan staging recovery, owner-epoch fencing, pin/playback-aware reclaim; `0003_storage_publication` with volume/location/pin constraints. 9 storage tests + 4 database tests. V11 PARTIAL (local filesystem only) |
| S0-06 — Auth spike | S0-02, S0-05 (protected object boundary) | VERIFIED | [Packet record](evidence/implementation/s0-06.md). Digest-only opaque tokens, rotating session families with replay revocation, one-winner concurrent refresh, one-time challenges, PKCE S256; threat model and client matrix recorded. 6 integration + 13 unit tests. V06 PARTIAL (no WebAuthn/OIDC/browser/recovery/security review), V07 open |
| S0-07 — Job/resource spike | S0-02, S0-04 | VERIFIED | [Packet record](evidence/implementation/s0-07.md). Revisioned limits, atomic admission (`FOR UPDATE SKIP LOCKED`), owner-epoch fencing, lease expiry with bounded retries, pause/drain, restart-preserving leases; `0004_jobs`. 8 unit + 5 integration + 2 database tests. V16 PARTIAL |

### S1

| Packet | Depends on | Status | Revision / evidence / blocker |
|---|---|---|---|
| S1-01 — Catalog persistence | S0-02 | VERIFIED (implementation + automated verification) | [Record](evidence/implementation/s1-01.md). Catalog schema, resolver under scoped lock, credits, memberships, aliases/redirects and canonical favorites (`0005_accounts_favorites`); favorites survive asset replacement/new membership and are idempotent. 26 database tests. End-to-end ingestion proof is S1-04 by design; real-corpus qualification stays at stage/S2 |
| S1-02 — Verified media and admission | S1-01, S0-03/05 | VERIFIED (implementation + automated verification) | [Record](evidence/implementation/s1-02.md). Real `ffprobe`/`ffmpeg` inspection, decode verification, preserve-MP3 / normalize-to-320-CBR-48k policy, output re-verification and atomic publication; Chromaprint `fpcalc` evidence with file-stored payload and scalar DB reference (`0006_media_evidence`); admission mapping (`ingest::admit_media`); `suite:media` 6 tests + storage auxiliary tests. Packaging licence/corpus and similarity thresholds are qualification debt (V04/V12/V20/V23) |
| S1-03 — Work execution and source capture | S1-01, S0-04/07 | VERIFIED (implementation + automated verification) | [Record](evidence/implementation/s1-03.md). Claim → operation/attempt → milestone → single effect → epoch-fenced completion with idempotent replay and typed retry; bounded six-stage/two-axis in-process metrics and structured logs; admission mapping in capture; combined publication-before-commit crash/recovery test. Multi-process and soak accounting remain V16 |
| S1-04 — CMA + MQS ingestion | S1-01/02/03 | VERIFIED (implementation + automated verification) | [Record](evidence/implementation/s1-04.md). End-to-end Release pipeline: bounded source discovery (tags/CUE/NFO/M3U/SFV/filename with safe limits and declared precedence), conservative billing parser, lazy main-Artist/Release resolution, scoped Track identity with in-transaction recheck, exact-byte reuse before conversion, admission-gated publication, atomic Track/credits/asset/verified-location/preferred/membership commit, durable review queue (`0007_ingestion_review`), fingerprint evidence; original/reissue/delta, Virtual Release, contradiction, concurrency and featured-billing tests. Metadata enrichment/locks (S2-01), preferred-upgrade policy (V23) and fingerprint similarity thresholds remain later scope |
| S1-05 — Secured native API | S1-01/04, S0-06 | VERIFIED (implementation + automated verification; production auth flows S3) | [Record](evidence/implementation/s1-05.md). Versioned `/api/v1` browse/search/detail, account favorites, direct range streaming with strong ETag and explicit immutable asset revision, idempotent play-event contract, stable error envelope with correlation ids, bounded keyset pagination, startup database/volume wiring and config redaction. `suite:api_v1` 6 tests, database 30, listener-scoped play identity (`0008`). Limits: in-memory sessions, no login/OIDC/passkey/recovery flows, no editorial conditional writes or OpenAPI |
| S1-06 — CLI start and first vertical proof | S1-05 | VERIFIED (packet scope; synthetic disposable; real-corpus/client auth open) | [Record](evidence/implementation/s1-06.md). CLI owner completed C3 and 22/22 live checks against pinned `701bf6c`; the proof covers original/later Releases, deltas, favorites, duplicate/concurrent/crash/reporting and measurements. API review added full A05 server evidence (15+3 Virtual Release, no copies), a capability-gated explicit preferred-media switch with verified-location/audit test (no automatic upgrades), response-schema contract validation, public UUID-format coverage and corrected OpenAPI 1.6.2 provenance. Real corpus/NAS/device, client playback and production auth remain open; CLI pin must move to 1.6.2/`879b31804232…` |

### S2

| Packet | Depends on | Status | Revision / evidence / blocker |
|---|---|---|---|
| S2-01 — Identity correction and review | S1 exit | IN_PROGRESS | [Record](evidence/implementation/s2-01.md). `0009_identity_correction` field/asset locks, scoped match decisions, audited merge/split; `0013_release_revision` conditional classification correction. Capability-gated `admin_catalog` API now exposes the review queue/resolve, locks, aliases, match decisions, merge/split and classification with audit. Merge reassigns memberships/credits/assets/preferred/favorites/events; split restores the journal. Ingestion applies ordered curated alias scopes (`ingestion`, then the input source namespace) before exact-name resolution and reports ambiguous aliases without creating. Versioned alias/decision/lock export/import (dry-run, idempotent, conflict-safe; merge journals excluded) is implemented. A versioned field-by-field legacy C# Track inventory contract, a bounded no-write JSON export preview (accepted/rejected/deferred/unknown/external-id reporting) and a read-only reconciliation report (title/duration candidate sets with matched/ambiguous/unmatched outcomes, `writes:false`) are exposed for migration tooling. Remaining: actual legacy data import/reconciliation rehearsal, additional alias scopes, provider enforcement (S2-03), playlist/rating state (S4), admin UI (S2-07). Merge journals are exported as evidence and import marks them review-only (never replayed) |
| S2-02 — Multi-volume lifecycle | S1 exit | IN_PROGRESS | [Record](evidence/implementation/s2-02.md). `0010_multivolume_lifecycle`: volume priority/free-space reserve, asset lifecycle, location generations, atomic reclaim coordinated with pins/preferences, guarded references, copy→verify→switch→reclaim moves. Capability-gated `admin_storage` API lists volumes, updates status/priority/reserve with owner-epoch fencing and moves an asset between mounted volumes with audit. Queued asset moves are implemented through `0037_job_argument`, `POST /admin/storage/assets/{id}/move-jobs` and the durable `MoveHandler` (verified copy/switch/reclaim, worker audit). Remaining: NAS/NFS/container/stale-handle qualification, quarantine jobs and the full scheduled-move matrix |
| S2-03 — Metadata and artwork providers | S2-01, S2-02 | IN_PROGRESS | [Record](evidence/implementation/s2-03.md). `0011_metadata_provider`: versioned local snapshot activation with checksum and atomic replacement, normalized candidate cache with positive/negative TTL, shared fixed-window request budget, and scoped negative-decision filtering. `src/metadata.rs` validates typed candidates and never writes canonical identity. Synthetic snapshot tests cover replacement failure, cache hit, budget, expiry and decisions. Artwork is stored as revisioned files with precomputed derivatives (`0020_artwork`, S2-05); provider artwork acquisition/selection, bounded provider budgets/circuit/credential controls and the artwork administration surface are implemented under ADR-0100 (migrations 0110–0118), pending live-provider qualification. Remaining: real MusicBrainz `DecentDB` adapter/conversion, authorized provider terms/credentials, deeper enrichment jobs and live-provider qualification |
| S2-04 — Optional AIR and calibrated MQS | S2-01, S2-03 | IN_PROGRESS | [Record](evidence/implementation/s2-04.md). `0023_quality_assessment` + `src/store/quality.rs`: revisioned MQS-M/AQS persistence with policy/registry versions, nullable scores, freshness, eligibility, flags and evidence mask; ingestion records the reference assessment and combined score only when both components are current. `GET /admin/tracks/{id}/quality`; report coverage now current/partial/missing. Measured source lineage/bitrate are stored on `media_asset` and used by AQS/combined; unknown stays null. Bounded stale-policy reassessment endpoint and `ReassessHandler` job handler append fresh revisions from stored facts; handler tested through `run_once`; the binary worker loop now claims Reassess jobs. Optional AIR candidate-bound strict boundary and advisory decisions are implemented (not enabled); a deterministic reference calibration harness exposes synthetic expected decisions and automatic-upgrade safety. Remaining: labelled real-media calibration corpus/weights/margins, approved model scopes/privacy review, schedule wiring, C# inventory reconciliation, MQS query/CLI |
| S2-05 — Jobs, operations and covers | S2-02 | IN_PROGRESS | [Record](evidence/implementation/s2-05.md). `0012_operations` capabilities/audit/controls/schedules/cancel/retry/progress; capability-gated admin API and SSE; `src/jobs_runtime.rs` lease heartbeat, timeout/batch and safe-boundary cancellation. `0020_artwork` + `src/artwork.rs`: bounded image validation, 100/250/500 square JPEG derivatives, immutable revisioned public URLs with strong ETag/cache, admin upload, per-owner serialization and revision-retention pruning with shared-path protection; provider artwork fetch accepting public HTTPS image URLs by default with an optional configured host allowlist and bounded JPEG/PNG responses; derivative-cache byte-budget eviction of retired revisions with current/shared protection. The worker loop runs `Reassess`, `Cleanup`, `Report`, `Publish` (move/quarantine), integrity `Probe`, bounded no-write legacy `Reconcile`, `Ingest` (inbound discovery → canonical publication) and `Normalize` (staged audio → accepted MP3) handlers. `ImportState` remains S4-gated; physical subprocess/NFS cancellation proof remains. Guarded synthetic 100-cover rehearsal measured 300 derivative resolutions at ~0.30 ms average direct storage/service and 56/44 ms cold/warm over loopback HTTP at concurrency 16. Remaining: other handlers, prove subprocess/NFS stop, real-provider artwork qualification, real reverse-proxy/concurrent cover-grid qualification, broader private cache/quota, admin UI/role matrix |
| S2-06 — Catalog and operational reporting | S1-03, S2-02/04/05 | IN_PROGRESS | [Record](evidence/implementation/s2-06.md). `0014_reporting_rollups` + `src/store/reports.rs`: idempotent UTC-day ingestion rollups from durable effects/attempts/reviews with coverage/version/watermark, zero-filled days and bounded late-correction recomputation; live catalog/storage summaries; formula-safe CSV. Capability-gated `admin_reports` API for catalog/storage/ingestion JSON+CSV with range validation. Live provider, operations and quality/admission summaries, a scheduled `report` job materializing bounded ingestion rollups, explicit validated IANA reporting timezones (timezone-keyed buckets), immutable report snapshots with bounded retention, bounded rollup retention (Cleanup job) and formula-safe CSV for catalog/storage/quality/jobs/providers and per-response `Server-Timing` report cost added; quality reports assessment coverage/currentness from V24 MQS persistence, including explicitly missing assessments. Guarded synthetic 40K and 600K rehearsals measured catalog 9/105 ms and two-day ingestion rollups from 40K/600K effects at 206/2,765 ms on the reference host. Remaining: AIR/MQS scopes (S2-03/S2-04), contention/privacy measurements, large exports, CLI/Admin UI |
| S2-07 — Admin UI and CLI management | S2-01/05/06, secured native API | EXTERNAL (sibling repositories) | Native API surface verified; Admin UI/CLI implementation belongs to those repositories |
| S2-08 — 40K qualification | S2-01–07 | EXTERNAL (real library) | Synthetic 40K/150K/600K verified; real-library 40K qualification requires owner media/storage |

### S3

| Packet | Depends on | Status | Revision / evidence / blocker |
|---|---|---|---|
| S3-01 — Auth engine qualification | S0-06, S1-05 | IN_PROGRESS | [Record](evidence/implementation/s3-01.md). `0015` durable digest-only sessions/families (one-winner rotation, replay revocation, expiry); `0016` scoped automation credentials with route/method allowlist; `0017` verified contacts + one-time bound magic links with fixed-window budgets and public request/confirm endpoints; `0018` public contact enrollment/verification (`POST/GET /auth/contacts`, public `/verify`) distinguished by purpose. `0021` email recovery revokes existing sessions before issuing a fresh one with an audit event. Tests cover rotation/replay, digest-only storage, scope allow/deny, magic-link one-time/binding/expiry/budget, non-enumeration, enroll→verify→sign-in, step-up, session/device listing/revocation, cleanup and recovery. `0022_auth_external_identity` + `src/auth/linking.rs` store validated provider identities with unique active subjects, usable-path counting and last-path-safe unlink; list/unlink API exposed. SMTP delivery is implemented (STARTTLS/implicit TLS, redacted secret, loopback-only plaintext, controlled local relay test); Google ID-token verification/linking plus browser authorization-code/PKCE linking and sign-in for already-linked identities (state/nonce/cookie verifier, no email joining/account creation) are implemented. WebAuthn registration, assertion and public discoverable passkey sign-in are implemented end-to-end with passkey-auth (durable state, protected COSE keys, counter/backup persistence, synthetic Ed25519 API test). Remaining: optional operator AAGUID allowlist implemented; FIDO MDS/attestation-chain policy, auth UI, real Google/cookie deployment testing and independent security review remain. Protected passkey public-key objects + credential registry (digest/path references, list/revoke API, last-path guard) and expired Google nonce/flow cleanup are implemented; successful magic-link, recovery and Google sign-ins record compact `auth.login` events |
| S3-02 — Separate auth UI | S3-01 | IN_PROGRESS | [Record](evidence/implementation/s3-02.md). Sibling `melodee-auth-ui` implements magic-link sign-in, device-code lookup, account/client/scope/expiry display, explicit consent and approve/deny; 3 UI tests and build pass. Uses HttpOnly session cookie + CSRF double-submit + same-origin check, CSP/security headers; no browser/device qualification or independent review |
| S3-03 — Native/CLI authorization flow | S3-01/02, S1-06 | IN_PROGRESS (CLI C4 complete against disposable API) | [Record](evidence/implementation/s3-03.md). Device grant (code/approval details/approve/deny/token), digest-only codes, absolute `{publicBase}/auth/device` URI, polling interval, one-time scoped credential and self-revocation. CLI C4 at `50f36c4` reports 25/25 live checks, systemd-creds storage and remote self-revocation. Granular C6 scopes (`reporting.read`, `operations.read/write`, `catalog.admin.read/write`) intersect account capabilities; OpenAPI 1.6.2 has C6 request/response schemas. Remaining: production browser approval, supported platform/device matrix, HttpOnly-cookie hardening, independent S3-05 review |
| S3-04 — Retained Android and Meloamp adaptation | S3-01/02, S1-05 | EXTERNAL (sibling repositories/devices) | Backend contracts available; clients are adapted outside this repository |
| S3-05 — Security/client exit | S3-01–04 | EXTERNAL (independent review + real clients) | Review package refreshed; independent review remains mandatory |

### S4

| Packet | Depends on | Status | Revision / evidence / blocker |
|---|---|---|---|
| S4-01 — MQL and Dynamic Playlists | S1-05, S2-06, qualified auth scope | VERIFIED | `src/mql/*`, field registry, parser/compiler + API tests, `docs/mql.md`; account scope server-injected and bounded |
| S4-02 — Static/concert playlists and genres | S4-01 | VERIFIED | Migration `0052`, `store::playlists`, playlist API, genre registry/seed drift test; repeated occurrences and import modes tested |
| S4-03 — User-state portability | S1-01/03, S4-02 | VERIFIED | Migration `0053`, `store::portability`, preview/apply/unresolved API, durable `ImportState`; synthetic conflicts/unresolved/interruption tests. Real export apply is HOLD |
| S4-04 — Native scrobbling, charts and listening reports | S1-03/05, S4-03 | VERIFIED | `store::history`, `/history`, `/history/recent`, `/stats/listening`; qualification, timezone and bounds tested; 40K/150K/600K measured |
| S4-05 — Listener-state and query exit | S4-01–04, relevant S3 client work | VERIFIED (backend) | Disposable S4 vertical proof covers multi-release identity, prefs, playlists, export/import, correction and state survival. Real-device/client qualification external |

### S5

| Packet | Depends on | Status | Revision / evidence / blocker |
|---|---|---|---|
| S5-01 — OpenSubsonic adapter | S3 exit, S4 exit | VERIFIED (core matrix) | `/rest` adapter over shared services, revocable digest credentials, JSON/XML, capability matrix, integration test. Named clients untested |
| S5-02 — Jellyfin adapter | S3 exit, S4 exit | VERIFIED (music subset) | Music-only `/System`,`/Users`,`/Items`,`/Audio`,`/Sessions`,`/Playlists` surface over shared services; matrix and integration test. Named clients untested |
| S5-03 — Public sharing | S3 exit, S4 exit | VERIFIED | Migration `0054`, explicit expiring digest-only shares, revocation, scope-limited ranged streaming; integration test. Recipient UI is downstream |
| S5-04 — Notifications and operations | S2-05/07, S3 exit | VERIFIED | Migration `0055`, in-app inbox/subscriptions, severity/event filtering, aggregation/dedup, SMTP/Telegram delivery status, recovery notices, job-control audit. Real providers external |
| S5-05 — Deployment, retention and recovery | S2 exit, S3 exit, S4 exit, S5-01–04 | VERIFIED (disposable) | Non-root image, compose/proxy examples, migrate preflight, metrics, retention, 29-row backup/restore, upgrade/rollback docs. Publication/production restore external |

### S6

| Packet | Depends on | Status | Revision / evidence / blocker |
|---|---|---|---|
| S6-01 — 600K qualification | S2/S3/S4/S5 exits | VERIFIED (synthetic) | `listener_benchmark` 40K/150K/600K MQL/playlist/history/charts/export/adapter results in `scale-1.8.md`; Jellyfin search and report-index regressions fixed. Real-library 600K external |
| S6-02 — Migration tooling/rehearsal | S5 exit | VERIFIED (synthetic) | Portability/vertical proof covers duplicates, conflicts, unresolved refs, repeated entries and interrupted job; backup/restore rehearsal and owner runbook. Real apply/import is HOLD |
| S6-03 — Release candidate evidence | S6-01/02 | VERIFIED (candidate) | Full gate, OpenAPI provenance/diff, contract/security tests and evidence records; independent review and production qualification remain mandatory external gates |
| S6-04 — Authorized historical ingest and state apply | S6-03 + explicit owner authorization | HOLD | Requires specific owner authorization; do not proceed automatically |
| S6-05 — Authorized final cutover | S6-04 + separate explicit owner approval | HOLD | Requires specific owner authorization; do not proceed automatically |

## Gate coverage and known limitations

The root `AGENTS.md` requires the gate to cover every workspace member and to make
filtered runs unambiguous. Applied in this candidate:

| Item | State | Evidence |
|---|---|---|
| Workspace coverage | **Fixed** — `build`, `clippy`, unit tests, doctests and dependency metadata use `--workspace --locked`; the `melodee-domain` integration suite is required (`suite:labeled_vectors`) and `suite:ingest`/`suite:api_v1` are configured with the database suite | Gate output: unit runs 201 tests; database 57; labelled vectors 5; ingest 10, API 38, security 5 and soak 1 with a disposable database |
| Empty/ignored required tests | **Fixed** — a required suite or unit run that executes zero tests fails | `run_test` zero-test guard; doctest count guard |
| Verdict ambiguity | **Fixed** — human output distinguishes `FAST PASS` / `FILTERED PASS` from full `PASS`; JSON adds `mode`, `full_gate`, `completion_eligible`, `selected_checks`, `reduced_coverage` | `render_summary`, JSON payload |
| Gate self-tests | **Open** — no isolated synthetic tests of the gate itself (success/failure/missing tool/timeout/cleanup/malformed manifest) | Owner: repository tooling; due before the gate is relied on for a release-blocking gate (S2 exit at the latest) |
| Static SQL scan vs live schema | **Open** — `database-rule` scans SQL text and one schema test introspects `information_schema`; no application write-path or disguised-payload review | Owner: S1-02/S1-03 (media admission and job capture); keep expanding with each persistence packet |
| Secret scanning depth | **Open** — hygiene scans the first 8 KiB of text files | Owner: S5 deployment hardening; due before any public exposure |
| Bounded execution/cleanup | **Partial** — per-check timeouts and streamed progress exist; subprocess-tree cleanup on timeout is not proven | Owner: S0-07 job/resource spike |
| Read-only `CARGO_HOME` advisory check | **Fixed for that environment** — `advisories` detects an unwritable cargo home and runs `cargo-deny` against a temporary overlay with a writable advisory lock/checkout; normal writable homes are untouched | `check_advisories`, verified on this host; gate output records the overlay note |
| Manifest scope | **By design** — `MANIFEST.sha256` covers the released design baseline, not packet evidence; intentional baseline edits refresh only the affected entry | `AGENTS.md`, `design/DOCUMENT-VALIDATION.md` |

These are recorded limitations, not pass claims. A packet whose verification
depends on an open item above must repair it first or record a blocker.

## S0-07 resume plan (written by the S0-06 session)

Read `architecture/05-jobs-and-operations.md`, ADR-0012, V16 and A41–A43. It is the
last S0 packet and must remain a spike with tests:

1. Pure contract (`crates/melodee-domain/src/jobs/`): logical job, attempt,
   lease with ownership epoch, state machine (`queued → admitted → running →
   succeeded|failed|cancelled|drained`), per-type and resource permits
   (`cpu`, `subprocess`, `io`, `network`) with atomic admission semantics, pause
   and drain.
2. In-process scheduler model with deterministic tests: competing workers for the
   last permit; limit reduction at the admission boundary; pause at zero; lease
   expiry and stale-commit fencing; cancellation at safe boundaries; retry
   classification (transient/permanent).
3. PostgreSQL contract (`migrations/0004_jobs.sql`): job/attempt/lease/limit rows
   with unique claim constraints, owner epoch, expiry and reason codes; binary-free.
4. Failure tests: lease expiry while I/O continues, stale worker results rejected,
   restart reconstructing reservations, duplicate effects prevented by S0-04's
   effect key. No real broker, no FFmpeg, no network.

Do not claim multi-process/scale qualification from the in-process model; record
it in V16 as partial and keep S2-05 (per-type operational controls) and S6-01
(soak) as the closing evidence. Then assemble the S0 exit record before S1-01.

## S0-05 resume plan (written by the S0-04 session)

Start from the committed tree after S0-04 (`4cb000e`). Read
`architecture/03-storage-and-media.md` (publication, pins, reclaim), ADR-0009,
V04/V11/V12 and A26–A33 before writing code. The packet is a **spike with
tests**, not production storage.

Scope to implement and prove with a disposable local directory (no real media,
no NAS dependency required to begin):

1. `migrations/0003_storage_publication.sql` (binary-free): `storage_volume`
   (public id, kind, mount path, filesystem identity, last seen, status
   `active|locked|missing`), `asset_location` (asset, volume, deterministic
   relative path, size, publication state `staged|published|verified|failed`,
   generation/owner epoch, unique `(volume_id, relative_path)` and per-asset
   generation), `asset_pin` (reason, owner, expiry, unique pin key).
2. `src/storage/` in `melodee-api` (filesystem work does not belong in the pure
   domain crate): deterministic content-addressed relative path from
   `(digest_algorithm, digest, format)`; staged write in a per-volume hidden
   staging directory; `fsync` file and parent directory; `rename` into place;
   refuse publication when the configured mount identity does not match the
   recorded one (no local fallback); orphan-staging recovery; inventory
   reconciliation for "object written, DB commit lost".
3. Fencing and reclaim: publication must carry the current volume owner epoch;
   a stale epoch may not publish, switch or unlink. Reclaim requires no live
   pin and no active playback pin, must verify the physical generation before
   unlink, and records only verified bytes.
4. Tests (new `tests/storage.rs` suite, needs no PostgreSQL; add to the gate as
   a required suite): atomic publish visible only after rename; interrupted
   staging leaves no visible asset; missing/mismatched mount refuses writes;
   stale owner cannot publish or delete; pinned asset not reclaimed; unpinned
   reclaim verified once; deterministic path stable across retries; no bytes in
   any SQL file. A database-backed subset can extend `tests/database.rs` for
   `asset_location` constraints.
5. Evidence record `design/evidence/implementation/s0-05.md`, VALIDATION V11
   progress (PARTIAL until NAS/NFS/container behavior is proven), status update.

Do not close V11 on local-directory evidence alone; record the NAS/NFS and
container gaps explicitly. Then S0-06 (auth spike) and S0-07 (jobs/resources)
become eligible.

## Stage exit records

All stages start **OPEN**. Update each exit after validating the complete scoped criteria in `IMPLEMENTATION.md` and the execution guide. S3 may overlap S2 as specified; independent qualified work can proceed if an unrelated gate is blocked. A later production gate does not close merely because its prerequisite spike is complete.

| Stage | Status | Exit evidence / remaining gates |
|---|---|---|
| S1 | PARTIAL exit | [S1 exit record](evidence/implementation/s1-exit.md): S1-01–S1-06 verified at packet scope; S1-06 CLI proof plus corrected server A04/A05 evidence (full 15+3 Virtual Release and explicit preferred switch). Real-corpus/NAS/device, client playback and production auth qualification remain; A04/A05/A08/A11/A25–A27/A55–A59/A66–A68 covered synthetically |
| S0 | PARTIAL exit | [S0 exit record](evidence/implementation/s0-exit.md): all seven packets verified; exit criteria met except real media/storage/client evidence. V02–V06, V11, V16, V20, V22–V23, V25–V26 partial; V01/V07/V08–V10/V12–V15/V17–V19/V21/V24/V27 open. S1-01 in progress |
| S1 | OPEN | Canonical ingestion-to-playback proof pending |
| S2 | OPEN | S2-01, S2-02, S2-03, S2-04 (assessment persistence), S2-05 and S2-06 in progress; 40K rehearsal and management scope pending |
| S3 | OPEN | Security/client qualification pending |
| S4 | OPEN | MQL and listener-state qualification pending |
| S5 | OPEN | Compatibility/sharing/operational readiness pending |
| S6 | OPEN | Full-scale qualification and explicitly authorized cutover pending |

## Session handoff log

Keep this log compact: one entry per material checkpoint or session. Link to individual evidence records rather than copying full terminal logs. Supersede outdated cursors and blockers. Do not record private data or credentials here.

| Date/session | Packet | Result / exact resume action |
|---|---|---|
| 2026-12-04 | S2-05 owner artwork/thumbnails | Owner artwork route now serves embedded Artist/Release placeholders for valid owners with no art (404 only for unknown owners/private playlists); stable owner URLs revalidate at five minutes. OpenSubsonic/Jellyfin cover ids are requestable owner ids, sizes map to 100/250/500, and missing covers redirect to the placeholder. Admin Releases and Artists lists/inspectors render artwork thumbnails. Evidence in [s2-05](evidence/implementation/s2-05.md); full API/Admin gates recorded in the handoff. |
| 2026-11-29 initial | S0-01 | Pasted report states locally verified and uncommitted; inspect actual tree, confirm relevant checks, checkpoint as authorized, then start S0-02. |
| 2026-11-29 session 2 | S0-01 | Re-verified in the actual worktree: bootstrap record matched the tree, gate ran. Fixed the docs-link false positive and integrated the execution guide into `AGENTS.md` with cross-links. Status → VERIFIED. |
| 2026-12-01 session 16 | Concurrent quality-assessment fix | Found and fixed a real concurrent-ingestion defect (`quality_assessment_current_track` duplicate): the retire+insert sequence is now advisory-locked per Track; parallel original/reissue test passed 5 consecutive runs. |
| 2026-12-01 session 15 | Provider evidence/final audit | Added provider-boundary evidence and the final completion audit; outcome is partially complete with explicit external qualification blockers. |
| 2026-12-01 session 14 | Readiness/runbook | Added dependency-aware `/readyz` (DB + writable storage) with 200/503 tests and an operations runbook covering liveness, startup/shutdown, backup/restore, workers and known Telegram/metrics gaps. |
| 2026-12-01 session 13 | Storage failure matrix | Added unavailable-target move regression (no partial state, source remains verified) and documented locked/missing/staging/path failure coverage; NAS/ENOSPC/retry-after-recovery gaps remain. |
| 2026-12-01 session 12 | Reversed-order CMA convergence | Reissue-first/original-second ingestion now converges on the same Release and corrects `original_year` to the earliest observed original; regression added. |
| 2026-12-01 session 11 | Qualification/handoff/S4 docs | Added the Q1–Q6 Real Library Qualification Program, S4 readiness assessment, 1.6.2 downstream handoff/corrective diff and reconciled root README claims. |
| 2026-12-01 session 10 | Backup/restore rehearsal | Added a disposable pg_dump/pg_restore + volume fixture; canonical/asset/location rows and media digest matched after restore. Production PITR/encryption/NAS remains external. |
| 2026-12-01 session 9 | Streaming during ingest | Extended the ingest benchmark to stream published Tracks during a second ingest; 2,208 requests in 11.9 s, avg 19.9 ms/max 46.6 ms, zero failures. Real-media/NAS contention remains external. |
| 2026-12-01 session 8 | Sustained resource soak | Added a 100-cycle configurable ingest/normalize/report soak; 30 cycles measured RSS 9.2→9.8 MB, stable threads/FDs and bounded pool. Longer endurance/PG/child/container measurement remains external. |
| 2026-12-01 session 7 | Search API benchmark | Added published-search benchmark for 40K/150K/600K metadata-only catalogs; 600K common-term p50 494 ms and 200 concurrent requests 12.6 s with zero failures. High-frequency leading-LIKE scans remain a performance risk. |
| 2026-12-01 session 6 | CMA LIVE identity | Live-classified ingest now appends uppercase `(LIVE)` before Track resolution, preserving distinct studio/live identities; ingest regression added. |
| 2026-12-01 session 5 | Ingestion resilience | Added corrupt/empty/missing-source and Unicode path/title regressions; documented covered failure modes and explicit ENOSPC/read-only/PG-restart gaps. |
| 2026-12-01 session 4 | Security assessment/S3-05 package | Documented verified controls, confirmed long-lived playback refresh gap, subprocess-output bound risk and independent-review boundary; assembled the S3-05 reviewer package. No independent approval claimed. |
| 2026-12-01 session 3 | Admin fixture coverage | Added failed-job retry and asset-lock lifecycle fixtures; documented the full disposable fixture matrix covering the CLI's nine gaps across existing tests. |
| 2026-12-01 session 2 | Contract inventory reconciliation | Generated a deterministic 62-operation administrative inventory and 1.6.0→1.6.2 diff; reconciled CLI 60 (1.5.4) + two new enqueue operations = 62, with no reproducible 64-operation artifact. |
| 2026-12-01 session 1 | P0 API remediation | Fixed schedule retirement (no 500, history retained), unified 8-scope contract registry, documented report range/timezone and raw artwork upload/variant contracts. OpenAPI 1.6.2; API/contract regressions added. |
| 2026-11-30 session 113 | Core completion audit | Recorded [the final audit](evidence/implementation/core-completion-audit.md): implemented capabilities, gate counts, synthetic performance, exact external/authorization blockers and next actions. |
| 2026-11-30 session 112 | Process CPU measurement | Ingest benchmark records process CPU; 40-Track run measured 370 ms over 26.6 s, explicitly excluding ffmpeg/PostgreSQL CPU. |
| 2026-11-30 session 111 | Concurrent streaming measurement | Added a loopback ranged-stream mode; 200 requests at concurrency 16 completed in 535 ms with zero failures (post-ingest). Streaming during ingest remains unmeasured. |
| 2026-11-30 session 110 | Ingest/background contention measurement | Extended the ingest benchmark with concurrent catalog-report reads; 40 Tracks measured 90/min under load, reports averaged 1.4 ms/max 9.1 ms. Streaming/cover/worker-pool contention remains. |
| 2026-11-30 session 109 | DecentDB CLI adapter | Added a read-only `DecentDbAdapter` that invokes `decentdb exec` with bound parameters/timeout against the documented candidate view; fake-executable fixture verifies the boundary. Real DecentDB schema/data qualification remains. |
| 2026-11-30 session 108 | Subprocess cancellation | ffprobe/ffmpeg calls now observe the job cancellation predicate and are killed/reaped; pipeline/Normalize map subprocess cancellation to the cancelled outcome. Unit test forces cancellation. |
| 2026-11-30 session 107 | Pipeline cancellation boundary | Added a cancellable ingest entry point checked before discovery and each Track; the job maps cancellation to the durable cancelled outcome. Database test verifies cancellation publishes no Release. |
| 2026-11-30 session 106 | Subprocess lifecycle bound | Media probe/decode/normalize subprocesses now have explicit timeouts with kill/reap; unit test forces a timeout. Job-level cancellation remains boundary-based. |
| 2026-11-30 session 105 | Ingest cancellation/idempotent replay | Ingest/Normalize observe cancellation at safe entry/boundary points; API test replays the same inbound Release and verifies no duplicate Release/Track/asset rows. Search-key plan timing recorded. |
| 2026-11-30 session 104 | CMA regression map + cover measurement | Added a canonical invariant test map and current 100-cover local measurement; no production/reverse-proxy claim. |
| 2026-11-30 session 103 | Ingest performance benchmark | Added a bounded synthetic ingest/normalize benchmark; 40 one-second Tracks measured 92 Tracks/min, 647 ms/Track, 9.6 MB RSS, 23.7 s for 20 WAV→MP3 conversions. Synthetic limits documented. |
| 2026-11-30 session 102 | Provider/performance/handoff evidence | Added a documented DecentDB export adapter boundary with validated fixture tests, recorded current 40K/600K synthetic report and 40K footprint measurements, and published downstream 1.6.2 handoff guidance. |
| 2026-11-30 session 101 | Admin ingest/normalize enqueue | Added capability-gated `POST /admin/jobs/ingest` and `/normalize` with safe-path validation, audit, and OpenAPI 1.6.2 schemas. |
| 2026-11-30 session 100 | Ingest/Normalize handlers | Added `IngestHandler` (volume-scoped inbound discovery, canonical pipeline, audit/progress) and `NormalizeHandler` (staged WAV → accepted MP3, profile verification); API tests cover end-to-end inbound-to-playable and normalization. ImportState remains S4-gated. |
| 2026-11-29 session 99 | Authorized-scope completion audit | Recorded [the audit](evidence/implementation/authorized-completion-audit.md): authorized API/Auth-UI implementation and C6 contract are complete and gated; Admin UI, real qualifications, external clients/review and three externally-fed job handlers remain outside executable scope. |
| 2026-11-29 session 98 | C6 correction import validation | The C6 contract test now exports corrections and submits them to a dry-run import, validating the import report against OpenAPI. No writes. |
| 2026-11-29 session 97 | S2-05 reconcile handler | Added bounded no-write `ReconcileHandler` for inline legacy rows, audit summary and worker registration; API test verifies no Catalog writes. Ingest/Normalize/ImportState remain. |
| 2026-11-29 session 96 | C6 job event stream contract | Documented the SSE job-progress response and `once=true` query. OpenAPI 1.6.2; no behavior change. |
| 2026-11-29 session 95 | C6 report CSV contract | Documented `format=json|csv` and `text/csv` responses for all report reads; no behavior change. OpenAPI 1.6.2. |
| 2026-11-29 session 94 | C6 legacy import contract | Added legacy export/preview/reconcile/inventory schemas and live reconcile validation. OpenAPI 1.6.2; no behavior change. |
| 2026-11-29 session 93 | C6 correction export contract | Added versioned correction document/import-report schemas (aliases, decisions, field/asset locks, merge evidence) and live export validation. OpenAPI 1.6.2; no behavior change. |
| 2026-11-29 session 92 | Interactive logout | Added `POST /auth/logout` (session-only): revokes the session family, records `auth.logout`, clears session/CSRF cookies; API test verifies cookie and bearer invalidation. Auth UI sign-out added. |
| 2026-11-29 session 91 | Security headers | Base router now sends nosniff, no-referrer, frame-deny and restrictive CSP on health/API responses; contract test asserts. Browser/CSP qualification remains. |
| 2026-11-29 session 90 | S3-03/C6 scopes + Auth UI | Added granular `reporting.read`, `operations.read/write`, `catalog.admin.read/write` scopes with route mapping and account-capability intersection; added device approval details, absolute `{publicBase}/auth/device` URI, C6 OpenAPI schemas and response/authorization/revocation tests. Created the sibling Auth UI with magic-link sign-in and explicit device consent; build passes. Acknowledged CLI C4 at 50f36c4. Production cookie/browser/security qualification remains. |
| 2026-11-29 session 89 | S3-03 device login audit | Device-token issuance now records `auth.login` with `method=device`; API test asserts one event. Auth UI/CLI C4 storage and security review remain. |
| 2026-11-29 session 88 | S2-05 integrity probe | Added `ProbeHandler` for `action: verify` jobs: digest/size verification, audit, and quarantine on mismatch. API test corrupts bytes and verifies quarantine; healthy path succeeds. Large-file/scheduled qualification remains. |
| 2026-11-29 session 87 | S2-02 quarantine jobs | Extended the storage lifecycle job handler to accept `quarantine`/`release-quarantine` payload actions (audited); API test runs both through the durable worker. Direct admin endpoints remain. |
| 2026-11-29 session 86 | S2-06 provider circuit report | Provider report now includes `circuits` and `openCircuits`, and provider CSV includes both metrics. API assertion covers the empty state. |
| 2026-11-29 session 85 | S2-05 scheduled move | Added an API test that schedules a `publish` move payload, materializes the due occurrence and executes `MoveHandler`, verifying the asset moves to the second volume. Real NAS/NFS/recurring qualification remains. |
| 2026-11-29 session 84 | S2-02 asset quarantine | Added `0040_asset_quarantine`, audited admin quarantine/release endpoints and playback filtering. Quarantined assets retain locations/bytes but are unplayable until release; API test covers both transitions. OpenAPI 1.6.2. |
| 2026-11-29 session 83 | S2-05 scheduled payloads | Added bounded schedule payloads (`0039_job_schedule_payload`), copied into `job_argument` when an occurrence is enqueued; API schedule bodies accept `payload` and DTOs expose `hasPayload`. Database test verifies the copy. API test now schedules a move payload, materializes it and runs `MoveHandler`; real NAS/NFS and recurring operational qualification remain. |
| 2026-11-29 session 82 | S2-03 circuit admin | Added `GET /admin/providers/circuits` and `DELETE /admin/providers/circuits/{host}` under `admin_catalog`, with audit and API test. OpenAPI additively advances to 1.6.2 (96 paths/108 operations). |
| 2026-11-29 session 81 | OpenAPI gate hardening | Gate now validates every schema `$ref` target, documented path parameters for each template and at least one 2xx response per operation, in addition to versioning/operationIds/security/required paths. |
| 2026-11-29 session 80 | Contract route coverage | Added a contract test that walks every published OpenAPI path/method, fills path parameters, exercises the mounted router and fails on 404/405. Lazy-pool waits are bounded so it stays fast. This complements the live-response JSON-Schema test. |
| 2026-11-29 session 79 | S2-03 provider circuit | Added persistent `provider_circuit` metadata: five consecutive failures open a host for five minutes, fetches are refused before network while open, and success resets it. Database test covers open/cooldown/reset. Real-provider terms/coverage remain. |
| 2026-11-29 session 78 | S2-03 provider DNS hardening | Provider artwork resolution now rejects private/loopback/link-local/unspecified/multicast results unless the allowlisted host is an explicit loopback test host, and pins the resolved address into the request client (DNS-rebinding limit). Added address-policy unit test. Persistent circuit state/real providers remain. |
| 2026-11-29 session 77 | S2-03 provider retry | Added bounded provider-artwork retries for 429/5xx/transport failures (max two retries, Retry-After-aware capped delay) and a 503→200 unit test. Persistent circuit state remains. |
| 2026-11-29 session 76 | S2-05 HTTP cover rehearsal | Extended `cover_benchmark` with `MELODEE_BENCH_HTTP=1`: 300 variants at loopback concurrency 16, 56.1 ms cold/43.8 ms warm, 0 failures. Direct storage remains ~0.30 ms/variant. Reverse-proxy, real-network and real-provider qualification remain. |
| 2026-11-29 session 75 | S3-03 automation self-revoke | Added `DELETE /auth/automation-tokens/self`: an automation credential can revoke only itself without a session; sessions are refused. Middleware lets this one route bypass the route-scope allowlist. API test covers revoke/immediate rejection. Device/CLI storage UX remains. |
| 2026-11-29 session 74 | S2-02 queued move | Added bounded `job_argument` payloads, capability-gated move-job enqueue, durable `MoveHandler` (volume marker open + verified copy/switch/reclaim + worker audit), and worker-loop Publish registration. API test queues and executes a move to the second volume. NAS/NFS/stale-handle and quarantine remain. |
| 2026-11-29 session 73 | S2-06 report contention | Added `MELODEE_BENCH_CONTENTION` to the guarded report benchmark. Four concurrent event-insert tasks during 40K reports: catalog 17 ms, ingestion 278 ms, contention wait 1.06 s. This is DB write contention, not report-data or mixed playback/cover qualification. |
| 2026-11-29 session 72 | S1-06 contract/acceptance review | Corrected OpenAPI `Membership.track` to `TrackRef {id,title}` (initial 1.0.1 correction; now 1.6.2 with additive move job, digest `879b31804232…`), added UUID formats and standard 401/403 responses; added JSON-Schema validation of live API responses (nested TrackRef, required/nullable fields, pagination, errors, no numeric IDs); added full 15+3 Virtual Release server test and explicit capability-gated preferred-media switch test. Reviewed CLI proof, resolved reduced-scenario/policy gaps with server evidence, and moved S1-06 to VERIFIED at packet scope. CLI pin update and real-world qualification remain. |
| 2026-11-29 session 71 | Bounded soak regression | Added `tests/soak.rs`: 200 session issue/authenticate/revoke cycles, 200 job enqueue/claim/complete cycles and 50 report queries without sleeps, bounded to 60 s (~0.8 s actual). Configured in the gate/CI. This is churn regression, not S6 endurance; full gate now reports 30/30 executed checks passed. |
| 2026-11-29 session 70 | Security regression suite | Added configured `tests/security.rs`: unauthenticated/malformed-token rejection with correlation ids, admin capability denial across surfaces, automation-scope escalation denial, public openapi/health access and bounded invalid cursors. Gate now runs `suite:security`; independent security review (S3-05) and `suite:soak` remain. |
| 2026-11-29 session 69 | S3-03 device attempt budget | Added `0036_device_attempt_budget` and a 10-per-15-minute approval/denial budget per account, returning 429; stale attempts cleaned after one day. API test exhausts the budget. Auth UI/real CLI integration remain. |
| 2026-11-29 session 68 | S2-05 100-cover rehearsal | Added guarded `cover_benchmark` publishing 100 covers/300 derivatives; reference-host direct storage/service result: seed 80 s, cold 90.4 ms total/0.30 ms avg, warm 88.8 ms/0.30 ms, 468 KiB. Not HTTP/concurrent/real-provider qualification. |
| 2026-11-29 session 67 | S2-06 600K rehearsal | Parameterized the guarded report benchmark (`MELODEE_BENCH_TRACKS`) and ran a 600K synthetic rehearsal: catalog 105 ms, two-day ingestion rollup from 600K effects 2,765 ms, jobs/storage 3/1 ms, seeding 44 s. All rows in the 24 h window. Contention/privacy/exports/CLI/UI remain. |
| 2026-11-29 session 66 | S1-06 OpenAPI completeness | Expanded the published OpenAPI artifact from the native-client subset to every implemented versioned route (91 paths/103 operations): admin jobs/reviews/locks/storage/quality/legacy/reports/corrections/artworks, auth sessions/contacts/magic links/recovery/passkeys/Google/device. Gate and served-artifact contract validation still pass. |
| 2026-11-29 session 65 | S2-06 40K report rehearsal | Added guarded `report_benchmark` binary seeding 40K Tracks/events/ingestion effects and timing reports. Reference-host synthetic result: catalog 9 ms, two-day ingestion rollup from 40K effects 206 ms, jobs 2 ms, storage 2 ms. Documented limits (synthetic/warm/no contention/not 600K/CLI/UI). |
| 2026-11-29 session 64 | S3-01 AAGUID policy | Added `MELODEE_WEBAUTHN_ALLOWED_AAGUIDS` (32-hex, normalized) and enforcement at registration finish: non-allowlisted authenticators are rejected before storage. Config unit test and API rejection test. FIDO MDS/attestation-chain policy, auth UI and security review remain. |
| 2026-11-29 session 63 | S2-06 report timing | Added `Server-Timing: report;desc=<domain>;dur=<ms>` to catalog/storage/quality/provider/job JSON and CSV reports, with API assertion. This makes per-request cost observable; representative 40K/600K measurement and CLI/Admin surfaces remain. |
| 2026-11-29 session 62 | S2-01 legacy reconciliation | Added read-only `POST /admin/legacy/reconcile`: validated export rows are matched to canonical Tracks by normalized title plus optional duration tolerance, reporting matched/ambiguous/unmatched candidates and `writes:false`. API test verifies candidates and unchanged Track count. Actual protected-export import/rehearsal remains. |
| 2026-11-29 session 61 | S3-03 device deny/cleanup | Added recent-session device-code denial, terminal `access_denied` polling and 30-day post-expiry cleanup in the Cleanup handler; API/DB tests cover denial and cleanup. Auth UI/real CLI integration remain. |
| 2026-11-29 session 60 | S3-03 device authorization | Added `0035_device_authorization` and API-side headless device grant: registered public client id, digest-only device/user codes, scoped request, recent-session approval, polling interval, one-time normal automation credential. API test covers pending/approve/token/replay. Auth UI, real CLI C4 integration, device matrix and security review remain. |
| 2026-11-29 session 59 | S2-05 artwork cache budget | Added `POST /admin/artworks/prune-cache` and distinct-byte cache accounting: retired-revision variants are evicted oldest-first until `maxBytes`, current revisions/source rows are protected, and files are removed only when unreferenced. API test covers budget pruning and current serving. Broader storage quota/private-cache policy remains. |
| 2026-11-29 session 58 | S2-05 provider artwork | Added opt-in provider artwork acquisition (`MELODEE_ARTWORK_PROVIDER_HOSTS`, admin fetch endpoint): explicit host allowlist, HTTPS/loopback only, redirects disabled, 10 MiB bound, JPEG/PNG content types, normal validation/derivatives. API test serves a local image and rejects non-allowlisted hosts. Real-provider terms/coverage, private cache/quota and cover-grid qualification remain. |
| 2026-11-29 session 57 | S3-01 Passkey sign-in | Added `0034_passkey_sign_in_ceremony`, public discoverable sign-in start/finish with cookie-bound state, global credential resolution, assertion/user-handle verification, counter update, durable session and login event. Extended the synthetic Ed25519 API test through passkey sign-in. Attestation policy, auth UI and security review remain. |
| 2026-11-29 session 56 | S3-01 WebAuthn finish | Implemented register/authenticate finish ceremonies with passkey-auth: registration verifies/stores COSE keys as protected files and credential metadata; assertions reconstruct/verify and persist counter/backup state. Added a synthetic Ed25519 end-to-end API test. Unauthenticated passkey sign-in, attestation policy and auth UI remain. |
| 2026-11-29 session 55 | S1-06 authorization/OpenAPI | Updated S1-06 from HOLD to IN_PROGRESS after explicit cross-repository authorization (CLI C0–C2B verified independently). Published/served authoritative OpenAPI 3.1 artifact with gate + served-artifact contract validation and versioning docs; added explicitly guarded disposable scoped CLI test credential (config + DB tests). This unblocks initial C3 without weakening normal auth; full CLI auth remains S3-03/C4. No melodee-cli changes. |
| 2026-11-29 session 54 | S3-01 WebAuthn start | Added passkey-auth 0.3.2 (MIT/Apache), WebAuthn RP config, `0033_passkey_ceremony` durable state, and register/authenticate start endpoints returning browser-ready challenges. API test covers challenge shape/state/no-passkey conflict. Finish/verification ceremonies, credential field persistence and full tests remain. |
| 2026-11-29 session 53 | S3-01 login audit/cleanup | Successful magic-link, recovery and Google sign-in flows now record compact `auth.login` events; cleanup also removes expired Google flow rows. API tests assert login events for magic-link/recovery. Remaining auth gaps unchanged. |
| 2026-11-29 session 52 | S3-01 Google sign-in | Added `0032_google_sign_in_flow` and public sign-in start/callback for already-linked Google identities: state/nonce/PKCE, exchange/verification, identity lookup and durable session issuance; unlinked subjects are refused. Controlled flow test covers link then sign-in. Account creation/email joining, real Google, auth UI and security review remain. |
| 2026-11-29 session 51 | S3-01 Google OAuth flow | Added `0031_google_flow`, authorization-code/PKCE S256 start/callback, cookie-held verifier, one-time state/nonce digests and code exchange. Controlled JWKS/token test exercises exchange/verification/replay rejection. Account creation/sign-in, real Google, auth UI and security review remain. |
| 2026-11-29 session 50 | S2-06 CSV parity | Added `?format=csv` to catalog/storage/quality/jobs/provider reports with flattened metric/key/value rows and formula-safe cells; catalog CSV API test. S2-06 remains IN_PROGRESS for CLI/Admin surfaces and measured cost. |
| 2026-11-29 session 49 | S3-01 passkey API | Added session-only passkey list/revoke endpoints with recent-auth and a last-usable-path 409; usable-path counting now includes passkeys. Cleanup removes expired Google nonces. Tests cover path counting and nonce cleanup. WebAuthn registration/assertion validation and OAuth browser flow remain. |
| 2026-11-29 session 48 | S3-01 Google linking | Added `0030_google_nonce`, Google settings, RS256/JWKS/issuer/audience/expiry/nonce verification, account-bound one-time nonces and authenticated `/auth/google/nonce` + `/link` endpoints. Local JWKS unit test and DB nonce test cover signature/claims/one-time/expiry. Browser OAuth flow, unauthenticated sign-in/account creation and real Google testing remain. |
| 2026-11-29 session 47 | S2-04 asset lineage | Added `0029_asset_lineage`, ingestion-derived source lineage/bitrate on `media_asset`, AQS/combined use, and reassessment reading stored lineage. API test confirms available AQS/combined for a verified WAV source. Transcode/known-lossy detection and real calibration remain. |
| 2026-11-29 session 46 | S2-01 legacy preview | Added `src/legacy_import.rs` and `POST /admin/legacy/preview`: bounded JSON export validation with accepted/rejected rows, stable reasons, provider ids, deferred/unknown fields and `writes:false`. Unit/API tests cover the contract. Actual protected-export reconciliation rehearsal remains. |
| 2026-11-29 session 45 | S2-01 alias scopes | Generalized alias resolution to ordered scopes; ingestion consults `ingestion` then `source_namespace`, first unique scope wins and ambiguity stops fallback. DB test covers ordered precedence, isolation and ambiguity. S2-01 remains IN_PROGRESS for legacy import/rehearsal, alias policy review and provider enforcement. |
| 2026-11-29 session 44 | S2-01 merge policy | Extended correction export with merge-journal entries and a no-replay import policy: merges are validated but reported skipped/review-only. Admin API test exports a reversed merge, imports it and verifies identities are unchanged. S2-01 remains IN_PROGRESS for actual legacy import/rehearsal, extra alias scopes and provider enforcement. |
| 2026-11-29 session 43 | S2-01 legacy inventory | Added versioned `src/legacy.rs` mapping for every architecture 09 §7.1 C# Track property to native ownership/disposition/constraints, exposed via `GET /admin/legacy/track-fields`, with unit/API completeness tests. This is a mapping contract; actual legacy import/reconciliation rehearsal remains A65 migration work. |
| 2026-11-29 session 42 | S2-04 calibration harness | Added `src/calibration.rs` and `GET /admin/quality/calibration`: deterministic synthetic reference cases for metadata scores/contradiction, unknown-lineage null AQS and no automatic upgrade; report labels evidence as synthetic and fails prechecks on drift. API/unit tests assert zero failures/automatic upgrades. Real labelled calibration remains open. |
| 2026-11-29 session 41 | S3-01 passkey objects | Added `0028_auth_passkey` and `src/auth/passkey.rs`: protected public-key files referenced by digest/path, credential registry with opaque ids/transports/AAGUID/backup/sign-count/revocation, duplicate/foreign-object guards and protected-object reads. DB test covers store/register/list/read/revoke and reference-only storage. WebAuthn validation/API remain. |
| 2026-11-29 session 40 | S2-06 timezone | Added `0027_report_timezone` and IANA-aware ingestion rollup recompute/read: timezone is part of the rollup key, validated via PostgreSQL, grouped with `AT TIME ZONE`, default UTC; API query and invalid-zone rejection. Reporting test compares UTC/local totals and rejects an unknown zone. S2-06 remains IN_PROGRESS for CLI/Admin/performance and other domains' timezone policy. |
| 2026-11-29 session 39 | S2-06 snapshots | Added `0026_report_snapshot` and capture/list/read APIs for immutable catalog/storage/quality/jobs/provider snapshots (bounded JSONB metadata), plus 730-day snapshot cleanup in the Cleanup handler. API test captures/lists/reads a catalog snapshot; cleanup test verifies old snapshot removal. S2-06 remains IN_PROGRESS for timezone/privacy policy, CLI/Admin surfaces and measured cost. |
| 2026-11-29 session 38 | S2-06 report job | Added `0025_report_job` (job/control/schedule kind), `ReportHandler` recomputing 1–90 days of ingestion rollups, binary worker registration and a DB test for materialized coverage. S2-06 remains IN_PROGRESS for snapshots/timezone/CLI/Admin/performance. |
| 2026-11-29 session 37 | S2-04 AIR boundary | Added `0024_air_decision` and `src/air.rs`: strict candidate-bound JSON schema, timeout/validation/client errors, accept/reject/abstain, advisory persistence with model/evidence refs and no identity/deletion effect. Synthetic tests and DB test cover rejection of wrong candidate/extra fields/bad confidence/timeout and evidence-only recording. AIR remains disabled; calibration and approved provider scopes open. |
| 2026-11-29 session 36 | S3-01 SMTP | Added typed SMTP settings, redacted password, lettre/rustls delivery, startup wiring and purpose-specific confirmation links. Remote plaintext is refused; local relay test asserts token/link delivery. Dependency licences recorded (lettre MIT, CDLA webpki-roots, 0BSD quoted_printable); `.cargo/config.toml` disables ccache for read-only builds. Remaining: OIDC/WebAuthn, protected objects, auth UI, real relay qualification, security review. |
| 2026-11-29 session 35 | S2-06 retention | Extended Cleanup/retention: provider-cache purge and report-rollup deletion older than 730 days (bounded 30–3650) through the Cleanup handler; test inserts a year-2000 rollup and verifies removal. S2-06 remains IN_PROGRESS for scheduled rollups/snapshots, timezone/CLI/Admin and performance. |
| 2026-11-29 session 34 | S2-05 cleanup handler | Added `CleanupHandler` for expired auth metadata and registered Cleanup in the binary worker loop after Reassess. Database test runs a Cleanup job and verifies expired sessions/budgets are removed. S2-05 remains IN_PROGRESS for other job kinds, physical cancellation proof, provider artwork/cache and cover-grid qualification. |
| 2026-11-29 session 33 | S2-05 worker loop | Added `claim_next_kind`/`run_once_kind` filtering and started a binary worker loop that claims only `Reassess` jobs with `ReassessHandler`, 30 s lease, idle/error backoff and shutdown abort. Database test proves unrelated jobs are not consumed. S2-05 remains IN_PROGRESS for other handlers and physical cancellation proof. |
| 2026-11-29 session 32 | S2-04 reassess handler | Added `src/job_handlers.rs` `ReassessHandler` using the durable runner batch/timeout/cancellation contract and progress reporting. Reporting test enqueues a `Reassess` job, runs it through `run_once` and verifies a third assessment revision. The binary worker loop is still pending. |
| 2026-11-29 session 31 | S2-04 reassessment | Added bounded stale-policy assessment reassessment from stored Track/credits/membership/artwork/asset facts and `POST /admin/quality/reassess`. AQS/combined remain null while lineage is unknown. API test marks policy drift, reassesses and verifies revision 2. S2-04 remains IN_PROGRESS for AIR, calibration, scheduled sweep, C# inventory and MQS query. |
| 2026-11-29 session 30 | S2-04 assessment persistence | Added `0023_quality_assessment`, `src/store/quality.rs`, ingestion-time reference MQS-M/AQS persistence and `GET /admin/tracks/{id}/quality`. AQS/combined remain null with unknown lineage; quality report coverage is computed. API test asserts persisted scores/flags. S2-04 remains IN_PROGRESS for AIR, calibration, reassessment, C# inventory and MQS query. |
| 2026-11-29 session 29 | S2-06 quality | Added `GET /api/v1/admin/reports/quality`: review state/reason counts, oldest open age, attempt/effect outcomes, generation instant and explicit `assessmentCoverage: missing`. Reporting test records an open review and asserts the report; no MQS is claimed. S2-06 remains IN_PROGRESS for MQS/AIR persistence, retained rollups, timezone/CLI/Admin/performance. |
| 2026-11-29 session 28 | S2-01 export/import | Added versioned correction export/import for aliases, decisions, field locks and asset locks: dry-run, schema/bounds validation, natural-key idempotency, conflict reporting without overwrite, importer-actor audit. Merge journals are excluded. API test covers export, dry-run, replay, new rows, conflicting lock and unsupported schema. S2-01 remains IN_PROGRESS for legacy field inventory, extra scopes, provider enforcement and playlist/rating state. |
| 2026-11-29 session 27 | S2-05 artwork cache | Added per-owner artwork advisory locking and `POST /admin/artworks/prune`: retain the last N revisions, delete older derivative rows and remove files only when no variant still references the path; audit counts. Test uses two distinct images, prunes revision 1, confirms 404/current-serve and shared-path safety. S2-05 remains IN_PROGRESS for provider artwork, private cache/quota, cover-grid qualification and real handlers. |
| 2026-11-29 session 26 | S2-06 provider/jobs | Extended reporting with live provider summaries (snapshot status/provider, cache/negative/expired, budget windows) and operations summaries (job state/kind, last-24h attempts, oldest queue age, retries/failures/cancel requests). Added capability-gated endpoints; reporting test asserts completed Probe job and zero-cache provider coverage. S2-06 remains IN_PROGRESS for quality/AIR scopes, retained rollups, timezone/CLI/Admin/performance. |
| 2026-11-29 session 25 | S3-01 identities | Added `0022_auth_external_identity` and `src/auth/linking.rs`: validated-assertion linking, unique active issuer/subject, compact events, usable-path count and serialized unlink that refuses to remove the last sign-in path. Session-only list/unlink API with recent auth, cross-account 404 and last-path 409. Tests cover idempotence, conflict, last-path guard and API behavior. Provider assertion validation/callbacks remain. |
| 2026-11-29 session 24 | S3-01 recovery | Added `0021_auth_recovery` and public one-time email recovery: non-enumerating request, purpose-separated link/budget, session-family revocation, audit event and fresh session. API test covers delivery, old-session revocation, fresh use, replay and unknown-address response. S3-01 remains IN_PROGRESS for SMTP, linking, OIDC/passkeys and security review. |
| 2026-11-29 session 23 | S2-01 aliases | Added scoped Artist resolution (`resolve_or_create_artist_scoped`) with precedence external identity → unique curated alias → exact name → create; ingestion uses scope `ingestion`. Ambiguous scoped aliases create nothing; other scopes are not consulted. Database test covers reuse, no global fallback, scope isolation and ambiguity. S2-01 remains IN_PROGRESS for decision/legacy import/export, extra scopes, provider enforcement and playlist/rating state. |
| 2026-11-29 session 22 | S2-05 artwork | Added `0020_artwork` and `src/artwork.rs`: bounded image validation, 100/250/500 square JPEG derivatives with recipe v1, immutable revisioned public URLs and strong ETag/cache, admin upload with 10 MiB limit, revision replacement. API test exercises real PNG cropping, variants, 304, revision replacement and invalid input. S2-05 remains IN_PROGRESS for provider artwork, cache/eviction policy, burst qualification and real handlers. |
| 2026-11-29 session 21 | S3-01 devices | Added `0019_auth_events`, session/device listing and account-scoped revocation, other-device logout, compact auth events and conservative expired-metadata cleanup. Tests cover listing/current flag, remote revoke, caller preservation, audit rows, cross-account 404 and cleanup retaining live sessions. S3-01 remains IN_PROGRESS for SMTP, recovery/linking, OIDC/passkeys and security review. |
| 2026-11-29 session 20 | S3-01 step-up | Added recent-authentication step-up (`session_issued_at`, five-minute reference window, `403 reauthentication_required`, automation never satisfies it) for automation-token minting and contact enrollment. API test ages a session, observes both denials and proves fresh sign-in restores the action. S3-01 remains IN_PROGRESS for SMTP, recovery/linking, OIDC/passkeys and security review. |
| 2026-11-29 session 19 | S3-01 contacts | Added `0018_auth_contact_verification` and public contact enrollment/verification: session-only enroll/list, purpose-separated one-time `verify_contact` links, atomic verification, another-account conflict and public verify endpoint. Test covers enroll→verify→sign-in, replay and conflict. S3-01 remains IN_PROGRESS for SMTP, recovery/linking, OIDC/passkeys and security review. |
| 2026-11-29 session 18 | S3-01 magic link | Added `0017_auth_magic_link` and `src/auth/magic_link.rs`: verified contacts, one-time digest-only bound links, fixed-window budgets and public request/confirm endpoints with non-enumerating responses and injected delivery. Confirm issues a durable session. Tests cover one-time/binding/expiry/budget, unknown-address non-enumeration, captured delivery, session use and replay. Remaining: public contact verification, SMTP sender, recovery/linking, OIDC/passkeys, security review. |
| 2026-11-29 session 17 | S3-01 automation | Added `0016_auth_automation` and `src/auth/automation.rs`: digest-only scoped automation credentials with a controlled scope vocabulary, issue/authenticate/list/revoke and session-only management API. Middleware maps automation requests to a required scope; administration/minting are denied to automation tokens. API test covers read/write scope enforcement, admin denial, play reporting, listing and revocation. S3-01 remains IN_PROGRESS for enrollment/providers/recovery/security review. |
| 2026-11-29 session 16 | S3-01 | Added `0015_auth_sessions` and `src/auth/durable.rs`: persistent digest-only session families with issue/authenticate/rotate/revoke, replay-triggered family revocation and distinct expiry failures. Migrated native API middleware to durable sessions; database tests cover rotation/replay/revocation/expiry and every API test now uses persistence. S3-01 remains IN_PROGRESS for enrollment/magic links/Google/passkeys/recovery/linking, scoped automation tokens, protected objects and security review. |
| 2026-11-29 session 15 | S2-02 admin | Added capability-gated `admin_storage` volume list/control and asset-move endpoints with owner-epoch fencing, reserve/placement validation, copy→verify→switch→reclaim service and audit. API test covers 403, epoch conflict, a real move to a second mounted volume and location generations. S2-02 remains IN_PROGRESS for NAS/container qualification and scheduled/quarantined moves. |
| 2026-11-29 session 14 | S2-06 | Added `0014_reporting_rollups`, `src/store/reports.rs` and capability-gated report API: idempotent UTC-day ingestion rollups with coverage/version/watermark and late-correction replacement; live catalog/storage summaries; bounded JSON/CSV. API test covers capability isolation, counts from a real effect, repeated reads, a late correction, CSV and range validation. S2-06 remains IN_PROGRESS for quality/AIR/provider scopes, scheduled/retained rollups, timezone policy and CLI/Admin/performance. |
| 2026-11-29 session 13 | S2-05 runtime/SSE | Added `src/jobs_runtime.rs` (claim, lease heartbeat, per-type timeout/batch, cancellation observation, fenced success/failure/cancel recording, deferred-cancellation reporting) and `GET /admin/jobs/{id}/events` SSE snapshots with a `once` mode. Tests cover success/batch/progress, transient/permanent failure, cancellation, timeout and one-shot SSE. S2-05 remains IN_PROGRESS for real handler registration, proven physical subprocess/NFS cancellation and cover variants. |
| 2026-11-29 session 12 | S2-01 admin | Added `0013_release_revision` and `src/http/api/admin_catalog.rs`: capability-gated review queue/resolve, Track/Release/Artist field and asset locks, aliases, scoped match decisions, audited merge/split, and conditional Release classification correction honoring locks/revisions. Release DTOs expose revision/classification; API test covers 403, resolution, locks, stale/lock conflicts, merge/split, decisions and aliases. S2-01 stays IN_PROGRESS for ingestion alias application, decision/legacy export/import and playlist/rating state. |
| 2026-11-29 session 11 | S2-05 | Added `0012_operations` and `src/store/operations.rs`: capabilities/audit, per-type job controls, coalesced interval schedules with occurrence/dedupe idempotency, cancellation/retry and progress snapshots; `claim_next` honors pause/control caps/priority. Added capability-gated admin API for controls, schedules, run-due, job snapshot/cancel/retry/progress with revision conflicts. Tests cover capability enforcement, pause/claim, schedule coalescing/idempotency and cancel/retry/progress. S2-05 remains IN_PROGRESS for worker safe-boundary enforcement, SSE and covers. |
| 2026-11-29 session 10 | S2-03 | Added `0011_metadata_provider` and `src/metadata.rs`: validated versioned local snapshots with checksum-verified atomic activation, normalized positive/negative cache, shared fixed-window request budget, and scoped negative/accept decision filtering. Synthetic snapshot/cache/budget tests pass. S2-03 remains IN_PROGRESS for the real `DecentDB` adapter/conversion, authorized external provider terms/credentials, artwork, coalescing/circuit state and enrichment jobs. |
| 2026-11-29 session 9 | S2-02 | Added `0010_multivolume_lifecycle` and `src/storage_lifecycle.rs`: volume priority/free-space reserve, free-space probing, priority placement, asset lifecycle `available/reclaiming/reclaimed`, location `retired` generations, atomic reclaim claim coordinated with pins/preferred references, guarded new pin/preferred acquisition, and recoverable copy→verify→switch→reclaim moves. Local tests prove move ordering, old-generation reclamation, pin/preferred refusal and one-shot asset reclamation. S2-02 remains IN_PROGRESS for NAS/container qualification, admin controls and scheduled move/quarantine jobs. |
| 2026-11-29 session 8 | S2-01 | Added `0009_identity_correction` and `src/store/correction.rs`: active field/asset locks, scoped match decisions, audited Track merge with redirect/retirement and journaled split, plus tested review resolution. Merge preserves memberships (including intentional repeats), favorites across accounts, assets, preferred references, credits and listening events; split restores journaled state and coalesced credits. S2-01 remains IN_PROGRESS for credit-alias/classification workflows, admin surface/roles and provider enforcement. Next: admin/role model (S2-07/S3) or S2-02 multi-volume. |
| 2026-11-29 session 7 | S1-05 + S1 exit | Implemented the secured native API v1: bearer-authenticated versioned browse/search/detail, account favorites, direct range streaming with strong ETag and explicit immutable asset revision, idempotent play events, stable error envelope with `X-Request-Id`, bounded keyset paging, startup database/volume wiring and redacted `MELODEE_DATABASE_URL`. Corrected play-event identity to include the listener (`0008_listening_event_scope`). `suite:api_v1` 6 tests; S1-05 → VERIFIED at packet scope. Wrote the S1 exit record as PARTIAL: S1-01–S1-05 verified, S1-06 HOLD for explicit sibling-repository authorization. Next: obtain that authorization or start S2-01/S2-02 using the in-repo evidence. |
| 2026-11-29 session 6 | S1-04 | Added bounded source discovery (embedded tags via `ffprobe`; CUE/NFO/M3U/SFV parsers with safe limits and declared field precedence; filename inference; contradictory required evidence refuses conversion). Wired complete descriptions into the pipeline and added tagged-directory + contradiction + featured-billing integration tests; ingest suite 9/9. S1-04 → VERIFIED at packet scope. Next exact action: S1-05 secured native API (versioned browse/search/stream/favorite/play-event contract). |
| 2026-11-29 session 5 | S1-02/S1-03/S1-04 | Implemented Chromaprint fingerprint evidence (file-stored payload + `0006_media_evidence`), admission mapping in capture, bounded stage metrics/logging, and the publication-before-commit crash test. S1-02/S1-03 → VERIFIED. Implemented the S1-04 Release pipeline: conservative billing parser, lazy identity resolution, exact-byte reuse, admission-gated publication, atomic Track/credits/asset/location/preferred/membership commit, `0007_ingestion_review`, and `suite:ingest` (6 tests incl. original/reissue/delta/Virtual Release, review, concurrency, fingerprint, capture effect). Fixed gate advisories for a read-only CARGO_HOME. S1-04 remains IN_PROGRESS: tag/NFO/CUE extraction and metadata reconciliation/locks next. |
| 2026-11-29 session 4 | S0 exit + S1-01 | Wrote the S0 exit record (PARTIAL, limits explicit) and added accounts + canonical Track favorites with idempotent store paths and 2 database tests. S1-01 IN_PROGRESS. Next exact action: exercise resolution/favorites through the S1 ingestion path, then S1-02 after closing V12. |
| 2026-11-29 session 4 | S0-07 | Implemented and verified at spike scope: revisioned limits, atomic durable claim with `SKIP LOCKED`, epoch fencing, lease expiry/retry, pause/drain, restart reconstruction. 8 unit + 5 integration + 2 database tests. V16 PARTIAL. Next exact action: write the S0 exit record and start S1-01 (catalog persistence). |
| 2026-11-29 session 3 | S0-06 | Implemented and verified at spike scope: digest-only tokens, session rotation with family replay revocation, one-winner concurrent refresh, one-time challenges, PKCE S256, plus a written threat model and client matrix. V06 PARTIAL, V07 open. Next exact action: start S0-07 (jobs/resources). |
| 2026-11-29 session 3 | S0-05 | Implemented and verified: storage spike (marker identity, atomic publication, digest verification, staging recovery, fencing, pin-aware reclaim) + storage schema and tests. V11 PARTIAL (local filesystem only; NAS/container unproven). Next exact action: start S0-06 auth spike with a threat model and library review, or S0-07 job/resource spike; both eligible. |
| 2026-11-29 session 3 | Gate/policy | Owner edited `AGENTS.md` (commit 09c8cac): full unfiltered gate is completion evidence; repository server creates commits. Refreshed only the intentional `AGENTS.md` manifest entry, hardened the gate for workspace coverage/locked resolution/zero-test detection/filtered verdicts, and reconciled this guide. No commit created by the agent. |
| 2026-11-29 session 2 | S0-04 | Implemented and verified: reporting grain/effect identity, milestones, histograms, replay-safe capture (pure + migration 0002), playback event identity/qualification and metric dictionary v1. 17 database tests, 109 domain tests. Status → VERIFIED; V25/V26 PARTIAL. Next exact action: start S0-05 (storage spike: volumes, deterministic refs, atomic publication, fencing, pins). |
| 2026-11-29 session 2 | S0-03 | Implemented and verified: admission/registry/rubric/preferred-selection contracts plus an executable labelled-vector corpus (77 domain tests). Status → VERIFIED; V22/V23 PARTIAL. Next exact action: start S0-04 (metric dictionary and capture contracts), then S0-05 (storage spike). |
| 2026-11-29 session 2 | S0-02 | Implemented and verified: domain crate (38 unit tests), migration + repository-owned runner, catalog store paths, 13 database tests on a disposable cluster, footprint/EXPLAIN evidence, gate extensions (`migrations`, `layering`, configured `suite:database`). Status → VERIFIED; V02–V05 PARTIAL. Next exact action: start S0-03 (`architecture/09-mqs.md` §3–§7, V22–V24, A55–A63). |

## Dynamic Playlist implementation (2026-12-05)

The Dynamic Playlist feature is implemented additively against the accepted
ADR-0005 and ADR-0020–ADR-0023 decisions:

- migrations 0079–0082 add definition metadata, bounded evaluation headers/items,
  community consent/privacy epoch and interchange plan/mapping/receipt storage;
- `src/playlist/` provides typed validation, centralized resource authority,
  lifecycle operations, bounded evaluation sessions, interchange and export;
- native/admin routes, generated contract 1.2.0 and consumers are wired;
- OpenSubsonic/Jellyfin adapters reuse the shared service for policy-backed
  dynamic definitions and reject membership mutation.

Automated evidence lives in `tests/dynamic_playlists.rs` (new required
disposable-database suite), `tests/api_v1.rs` and co-located unit tests. The
as-built ADR-0019 baseline is retained as historical evidence; the additive
`community.has_rating` field and registry metadata are recorded in user
documentation rather than rewriting that accepted record.

Remaining external qualification: real retained Android/MeloAmp devices, the
owner's corpus, and production-scale DP-09 benchmarks. None of those is claimed
here.

## External PostgreSQL deployment mode (2026-12-06)

Under ADR-0044, the API adds a read-only `db preflight --role
migration|runtime` command. It validates the real configured server version,
connectivity, role attributes, schema/migration permissions, `pg_trgm`
availability, TLS use and runtime DML grants without writing. `/readyz` bounds
its database probe so a temporarily unavailable external server reports `503`
instead of holding the request open; liveness stays independent. The same API
image, schema and migrations remain authoritative in both bundled and external
modes.

Automated evidence: `scripts/external_db_test.py` against disposable PostgreSQL
17 and 18 (preflight, fresh migrations, grants, readiness, bootstrap completion,
restart, dump, restore and an incompatible-client refusal); the complete
`tests/database.rs` and `tests/api_v1.rs` suites on both majors; and the
distribution unit/gate coverage. Production qualification against an owner-managed
server, server-level PITR and real data-size restore timing remain operational
responsibilities, not claimed here.

## Now Playing presence (2026-12-09)

Additive implementation of the approved parity gap GAP-LSN-001 within the
reporting architecture of ADR-0014 and the private-listener-state boundary of
ADR-0011. Migration 0091 adds bounded `playback_presence` keyed by account and
device. An authenticated native stream request refreshes presence (protocol
`native_api`) without recording a play, OpenSubsonic `scrobble` with
`submission=false` and Jellyfin `POST /Sessions/Playing` write operational
presence; a completed scrobble, Jellyfin `POST /Sessions/Playing/Stopped`, a
retired Track or the duration/grace window ends it. A Track whose preferred asset
has no verified duration (duration `0`) is still reported: its window falls back
to the last observation plus the two-minute grace rather than being hidden.
`GET /api/v1/admin/now-playing` is instance-wide and gated by `admin_reports`;
OpenSubsonic `getNowPlaying` returns only the caller's own sessions. Listening
history (`listening_event`) remains authoritative and is created only by a
qualified completed event, never by a stream or a presence report.

Automated evidence:
`tests/api_v1.rs::now_playing_uses_scrobble_presence_for_all_accounts_and_devices`,
`tests/api_v1.rs::native_stream_records_now_playing_presence_without_a_play_fact`,
the focused Jellyfin playback test, the `store::now_playing` grace-window tests
(including unknown duration) and the API precheck gate. The previously recorded
ingest-test blocker was corrected in 1.5.1:
`tests/ingest.rs::occupied_membership_slot_with_a_different_title_variant_auto_resolves_as_addition`
now asserts the ADR-0056 auto-resolution and passes; no known failing ingest case
remains.

## Account profile (2026-12-09)

`GET /api/v1/profile` is the authenticated account's own profile and
`GET /api/v1/admin/accounts/{account_id}/profile` is the `admin_accounts` view
of any account. Both return the same read-only aggregate: account lifecycle
metadata, all-time favorite/rating/dislike/pin counts, qualified-play totals,
a bounded 30-day statistics window, recent plays, interactive session families,
compatibility credentials and now-playing presence. Contact addresses, token
digests and credential secrets are excluded.

The self route is interactive-only; the route policy denies automation
credentials because the aggregate includes session and credential labels. The
administrator route is capability-gated and interactive-only, consistent with
the existing `/api/v1/admin/accounts` family. The Admin UI self view is
`/settings/profile`; the administrator view is
`/access/accounts/{account_id}/profile`. The Admin UI access boundary still
requires at least one administrative capability, so a non-administrator can use
the self API through another client but cannot enter the administration shell.

## Source-format coverage (2026-12-13)

ADR-0077 adds `aac`, `aif`/`aifc`/`aiff`, `alac`, `ape`, `dff`, `m4b`, `mka`,
`oga` and `wma` to the shared accepted-source list and normalizes every accepted
non-MP3 source to the stored MP3 320 kbps CBR / 48 kHz profile. DFF/DST is
treated as DSD, ALAC/APE/AIFF PCM/WMA Lossless lineage is corrected, more than
two channels are downmixed to stereo, WMA Voice is rejected as non-music content,
long-form subprocess bounds scale with duration under hard caps, and VOB/video
remains outside the audio list with a disjointness test. WavPack (ADR-0076) is
verified only; no WavPack implementation was rewritten.

Status: **VERIFIED implementation + automated tests** against synthetic disposable
media/database resources; the full gate result is recorded with the change.
APE, DST-compressed DFF, WMA Lossless and long-form M4B timing remain manual
qualification items. Evidence:
[source-format-coverage.md](evidence/implementation/source-format-coverage.md).

## Configurable artwork source-image limit (2026-12-22)

ADR-0101 adds the validated per-server `MELODEE_ARTWORK_MAX_BYTES` setting
(1–536870912 bytes, default 52428800 = 50 MiB) for catalog artwork uploads,
account avatars, manual artwork URL fetches and provider candidate downloads.
The API route body limits use the configured value, the capabilities response
advertises the effective value as additive `maxArtworkBytes`, and the bundled
edge derives its API request bound from the same setting. Decoded dimension and
pixel limits remain unchanged and no migration is added.

Status: **VERIFIED implementation + targeted automated tests** against
synthetic disposable resources; the full component/repository gate result is
recorded with the change. Admin UI and CLI consume the advertised value and
defer to the API when an older server omits it.
