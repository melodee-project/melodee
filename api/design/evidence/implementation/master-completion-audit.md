# Master completion audit — melodee-api

**Purpose:** this is the durable, authoritative completion ledger for the
authorized completion goal. It is updated throughout the session and is the first
file to read when resuming.

**Starting state:** committed HEAD `a2865c5` (clean working tree), OpenAPI 1.7.0,
121 operations including 68 administrative operations (owner-observed reference).

**Current candidate:** working tree on top of `61d4bb3` (repository-server commit;
the agent never commits), OpenAPI **1.8.0**, **159 paths / 183 operations / 76 administrative
operations**, artifact SHA-256
`95ef6337e5167d46989d2ada9ac82481e40fa85f7dfdd51914991e43d7ae05b0`.

Three independent dimensions are tracked for every row. `VERIFIED` always means
implementation **and** automated verification; real-world qualification is a
separate column.

| Dimension | Meaning |
|---|---|
| Impl | Source, schema, migration and contract exist |
| Auto | Deterministic tests and the full precheck gate prove the behavior |
| Real | Proven against the actual resource (real corpus, NAS, provider, device, client, production-like deployment) |

## 1. Outcome summary

**COMPLETE — AUTHORIZED IMPLEMENTATION VERIFIED.** Only genuine external
qualification and the explicitly held production activities (S6-04/S6-05) remain.

* S0–S3 and the Phase A auth remediation are implemented and automatically verified
  in this candidate; earlier S0 qualification labels are retained historically.
* S4 (C1–C6) and S5 (D1–D5) are fully implemented and verified for the
  independently executable scope: MQL, playlists, listener state/genres,
  user-state portability, history/charts, the vertical proof, OpenSubsonic and
  Jellyfin adapters, public sharing, notifications/job audit and the disposable
  deployment candidate.
* S6 E1 (40K/150K/600K synthetic), E2 (separate-process resources and ingestion),
  E3 (synthetic reconciliation plus owner runbook) and E4 (consolidated external
  package) are complete for the disposable scope. Real-library qualification,
  named clients, real providers/Google/SMTP/Telegram, hardware passkeys, an
  independent security review and production-like restore/upgrade remain external
  and are recorded in the ledger. S6-04/S6-05 stay HOLD.
* Final audit reconciled the stale C4, D1, D2, D4, E1–E3, migration-range and
  contract-count entries in this ledger.

`design/evidence/implementation/auth-phase-a-1.8.md` records the Phase A evidence
and the still-open external qualification.

## 2. Phase A — authentication remediation (authorized, implemented)

| ID | Requirement | Impl | Auto | Real | Evidence / blocker |
|---|---|---|---|---|---|
| A1 | Browser session establishment for magic link, passkey, Google, recovery, refresh, logout; `HttpOnly` + CSRF; no browser bearer in JSON/URL/storage | DONE | VERIFIED | Browser-only cookies exercised in-process; no real reverse proxy | ADR 0009, `docs/browser-sessions.md`, `session_issue.rs`, `tests/api_v1.rs` boundary tests |
| A1 | Secure native behavior retained and separated | DONE | VERIFIED | CLI/Android not re-run against 1.8.0 | `NativeSession`, `NativeRefresh`, native Google exchange; downstream handoff |
| A2/PG-01 | Cookie-based passkey sign-in (no browser bearer) | DONE | VERIFIED | Virtual authenticator only | `passkeys::sign_in_finish`, boundary test |
| A2/PG-02 | Typed passkey request/response/error contracts | DONE | VERIFIED | — | OpenAPI `Passkey*`, `SessionResponse`, live schema validation test |
| A2/PG-03 | Credential metadata (label, created, last used) | DONE | VERIFIED | — | migration `0048`, `PasskeySummary`, label update test |
| A2/PG-04 | Genuine passkey recent-auth step-up | DONE | VERIFIED | Hardware passkey not run | step-up start/finish, durable `reauthenticate`, stale-session test |
| A2/PG-05 | Remove protected-object identifiers from public DTOs | DONE | VERIFIED | — | `PasskeySummary` has no `objectId`/`credentialId`; asserted in test |
| A2/PG-06 | Storage prerequisite + capability reporting | DONE | VERIFIED | — | `protectedStorageWritable`, `docs/browser-sessions.md`, bootstrap guide |
| A2/PG-07 | RP/origin configuration discovery | DONE | VERIFIED | Real browser origin not re-run | `GET /auth/capabilities` publishes `rpId`/`origin` |
| A2/PG-08 | One-time flow-cookie cleanup | DONE | VERIFIED | — | `expired_cookie` on passkey sign-in and Google callbacks |
| A2 | Cross-account isolation, replay, invalid signature, challenge expiry, origin/RP mismatch, revocation, last-path guard | DONE | VERIFIED | — | existing passkey/security suites plus new step-up replay test |
| A3 | Atomic rotation, one winner, replay family revocation, expiry, disable/revocation, ambiguity, bounded recovery, playback continuity, CSRF/origin, automation separation | DONE | VERIFIED | Physical device playback open | refresh lifecycle/expiry/concurrent tests, browser refresh test |
| A4 | Google link/unlink, browser auth, **native Google sign-in**, verified contact, session inventory/revocation, recovery, disablement, capability assignment, scoped automation, recent auth | DONE | VERIFIED (local JWKS fixture) | Live Google credentials absent | `/auth/google/sign-in/nonce|token`, admin accounts API, existing linking/recovery tests |
| A5 | Fresh-installation bootstrap (no manual rows, no hardcoded creds, no permanent insecure endpoint, interrupted-run recovery, repeated-init guard) | DONE | VERIFIED | Operator procedure not exercised on production-like host | `migrations/0049`, `store::bootstrap`, `bootstrap_cli`, `POST /auth/bootstrap`, `docs/bootstrap.md` |
| A6 | Internal security review + negative tests + package refresh | DONE (self-review only) | VERIFIED negative tests; **independent review pending** | Independent reviewer absent | `docs/s3-05-review-package.md` addendum; tests below |

## 3. Phase B — core backend deficiencies (S0–S3)

Largely pre-existing and verified at packet scope. This candidate adds one
security fix and one administrative gap fill.

| ID | Requirement | Impl | Auto | Real | Evidence / blocker |
|---|---|---|---|---|---|
| B1 | Canonical Artist/Release/Track identity, duplicates, concurrency, compilations/remasters, credits, Virtual Releases, preferred asset, locks, providers, artwork, storage, resource bounds, reporting, jobs | DONE | VERIFIED synthetic | Real corpus/NAS/providers absent | S0–S3 packet records; `final-completion-audit-1.7.md` |
| B2 | Administrative search/detail/edit, review evidence, merge/split, artwork, job inventory, inbound, storage inventory, provider status, notifications, settings, reports | MOSTLY DONE | VERIFIED | Admin UI not integrated | Admin inventory 74 operations |
| B3 | Automation credentials of a disabled account stop working | DONE | VERIFIED | — | `automation::authenticate` joins account status; lifecycle test |
| B4 | Account lifecycle: list/detail, enable/disable, capability grant/revoke, cross-account session revocation, self/last-admin guards | DONE | VERIFIED | — | `migrations` unchanged, `store/accounts.rs`, `admin_accounts.rs`, lifecycle test |
| B5 | Metadata correction/editorial locks, provider caching/limits/circuit, AI-assisted duplicate resolution | DONE synthetic | VERIFIED synthetic | DecentDB artefacts/credentials absent | S2 records; AIR boundary advisory only |

## 4. Phase C — S4 listener state, MQL and playlists (COMPLETED)

| ID | Requirement | Impl | Auto | Real | Blocker / next action |
|---|---|---|---|---|---|
| C1 | MQL: versioned grammar, typed field registry, validation, parameterized SQL, bounded complexity, authorization-aware fields, deterministic pagination | DONE | VERIFIED | — | `src/mql/*`, `docs/mql.md`, 6 parser + 8 compiler unit tests, end-to-end API test |
| C2 | Static/dynamic/concert playlists, ordered entry identity, repeats, sections, import modes, revisions, exports, merge/split interaction, optional artwork | DONE | VERIFIED | — | migration `0052`, `store::playlists`, playlist API, integration test covering all modes |
| C3 | Canonical favorites/ratings/dislikes/preferences/genres, ID3 128 baseline + Christmas extension, exclusions affecting autoplay only | DONE | VERIFIED | — | migration `0051`, `src/genres.rs`, `store::listener`, listener API test, seed/Rust drift test |
| C4 | User-state portability (sources, digests, dry run, conflicts, revision-bound apply, resumable execution, idempotency, `ImportState`) | DONE | VERIFIED | Real historical export apply is HOLD (S6-04) | migration `0053`, `store::portability`, API, durable handler; `tests/api_v1.rs` portability tests |
| C5 | Listening history, qualifying plays, recent Tracks, charts, timezone/range reports, privacy, bounded generation | DONE | VERIFIED | Historical data absent | migration-free (existing indexes); `store::history`, history/stats API, integration test |
| C6 | Disposable vertical proof (multi-release Track → prefs → playlists → export/import → reconcile → play → correction → state survives) | DONE | VERIFIED disposable | — | `s4_vertical_proof_preserves_listener_state_across_releases_import_and_replacement`; evidence record |

## 5. Phase D — S5 compatibility and operations (COMPLETED)

| ID | Requirement | Impl | Auto | Real | Blocker / next action |
|---|---|---|---|---|---|
| D1 | OpenSubsonic adapter over shared services; auth; JSON/XML; capability matrix | DONE (core matrix) | VERIFIED disposable | Named clients untested | `/rest` adapter, `docs/compatibility-opensubsonic.md`, integration test |
| D2 | Jellyfin music adapter over shared services | DONE (music subset) | VERIFIED disposable | Named clients untested | `/System`,`/Users`,`/Items`,`/Audio`,`/Sessions`,`/Playlists` adapter, `docs/compatibility-jellyfin.md`, integration test |
| D3 | Public sharing backend: opaque revocable shares, expiry, bounded access, no private catalog/history | DONE | VERIFIED | — | migration `0054`, `store::shares`, `/shares` and `/public/shares/*`, integration test; downstream recipient page remains external |
| D4 | Notifications (in-app, SMTP, Telegram): config, subscriptions, severity, aggregation, dedupe, retries, status, test delivery; audit every job type | DONE | VERIFIED disposable | Real SMTP/Telegram and device delivery external | migration `0055`, `notify::publish/fanout`, inbox/subscription API, email worker, recovery notice, job audit test |
| D5 | Container-first deployment, retention, backup/restore, upgrade/rollback, observability | DONE disposable | VERIFIED disposable | Image publication, multi-arch, production-like restore open | `Dockerfile`, `docker-compose.yml`, `deploy/*`, `melodee-api migrate`, metrics, retention, 29-row backup/restore, `docs/deployment.md`, `docs/licenses.md` |

## 6. Phases E — S6 readiness

| ID | Requirement | Impl | Auto | Real | Blocker / next action |
|---|---|---|---|---|---|
| E1 | 40K/150K/600K benchmarks for new features | DONE synthetic | VERIFIED | Real library absent | `listener_benchmark`, `docs/benchmarks.md`, `scale-1.8.md`; Jellyfin/search and report-index fixes measured |
| E2 | Ingestion/resource qualification (RSS/PSS/CPU/FD/children) | DONE disposable | VERIFIED separate process | Real media/NAS/endurance absent | `scripts/resource_probe.py`, `resources-1.8.md`, ingest/soak/storage/jobs suites |
| E3 | Synthetic migration rehearsal + owner runbooks | DONE synthetic | VERIFIED | Real-library apply HOLD (S6-04) | S4 vertical proof, portability tests (duplicates/conflicts/unresolved/interrupted job), 29-row backup/restore, `docs/migration-runbook.md` |
| E4 | External qualification package | DONE | — | — | `external-qualification-ledger.md` |
| S6-04/05 | Historical apply and cutover | HOLD | — | — | Explicit owner authorization required |

## 7. Contract and documentation

| ID | Requirement | State |
|---|---|---|
| K1 | Concrete schemas for added/changed operations | DONE for every added/changed native operation |
| K2 | SHA-256 provenance and accurate counts | DONE (`PROVENANCE.json`: 1.8.0, 159 paths, 183 operations, 76 administrative) |
| K3 | Machine-readable contract diff + migration guide | DONE (`openapi-diff-1.7.0-to-1.8.0.{json,md}`, `docs/downstream-handoff.md`) |
| K4 | Reproducible drift checks | DONE (`every_published_operation_is_mounted_in_the_router`, `every_mounted_native_operation_is_published`, schema validation tests) |
| K5 | Downstream handoff for CLI/Auth UI/Admin UI/Android/Meloamp | DONE for 1.8.0 |
| K6 | Synchronised status/README/CHANGELOG/docs | DONE for this candidate |

## 8. Definition-of-done checklist for this candidate

| Item | State |
|---|---|
| Formatting, clippy, build | PASS (see final gate verdict) |
| Unit, doctests, all suites | PASS (see final gate verdict) |
| Database/media/ingest/API suites | PASS on disposable PostgreSQL |
| Contract tests and drift checks | PASS |
| Security regressions for the new surface | PASS (automated); independent review **pending** |
| Migrations `0048`–`0057` | Applied and checksum-verified on disposable DB |
| Documentation and manifest | Updated |
| Real-world qualification | **Not claimed** |

## 9. Remaining work, in dependency order

| # | Work | Actual blocker | Owner action | Next step |
|---|---|---|---|---|
| 1 | C1–C6, D1–D5, E1–E4 implementation | — | — | DONE (external qualification separate) |
| 2 | Independent security review (SEC-01/02) | Reviewer absent | Commission review | Provide review package + diff |
| 3 | Real-media/NAS/provider/Google/SMTP/Telegram/passkey/device/scale qualification | Real resources absent | Supply environment | Follow `external-qualification-ledger.md` |
| 4 | Named OpenSubsonic/Jellyfin client qualification | Devices/clients absent | Install and test | COMPAT-01/02 procedures |
| 5 | Container publication, multi-arch, SBOM, licence decision | Release authorization / licensing decision | Decide and authorize | DEPLOY-01/LIC-01 |
| 6 | Production-like restore, upgrade and endurance | Staging/infra absent | Provide staging | RESTORE-01/UPGR-01 |
| 7 | S6-04/S6-05 historical apply/cutover | Explicit owner authorization | Authorize separately | HOLD |

## 10. External qualification ledger

See [`external-qualification-ledger.md`](external-qualification-ledger.md). It now
consolidates every remaining external item with prerequisites, procedures,
acceptance criteria and owner actions, including real Google/SMTP/Telegram,
browser/passkeys, media/scale, NAS/NFS, DecentDB, providers, named compatibility
clients, container/licensing, restore/upgrade and the independent security review.

## 11. Resume cursor

* **Last completed checkpoint:** Phase A, the complete S4 (C1–C6), S5 (D1–D5) and
  S6 E1–E4 implementation/evidence; OpenAPI 1.8.0 (159 paths / 183 operations / 76
  administrative). Evidence: `deployment-1.8.md`, `notifications-1.8.md`,
  `compatibility-1.8.md`, `compatibility-jellyfin-1.8.md`, `scale-1.8.md`,
  `resources-1.8.md`, `external-qualification-ledger.md`. The complete unfiltered
  precheck gate passed on the final tree; the verbatim verdict is quoted in the
  session report and is not restated here to avoid invalidating it with a later
  edit.
* **Next eligible work:** final completeness audit of remaining accepted
  requirements and the external qualification handoff. No independently executable
  implementation packet is known to remain; confirm during the final audit, then
  leave the candidate for the repository server. S6-04/05 stay HOLD.
* **Repository:** `main` at `61d4bb3` plus this uncommitted candidate. The agent
  does not commit; hand off to the repository-server workflow.
* **Do not** start S6-04/S6-05 or publish/deploy anything.
