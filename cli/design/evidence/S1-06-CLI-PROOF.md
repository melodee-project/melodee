# S1-06 CLI-owned flagship proof report

**For:** the upstream `melodee-api` owner (joint S1-06 acceptance).
**Status:** CLI-owned proof complete for the synthetic disposable scenario. C4
native device authentication is implemented and recorded separately in
[C4-AUTH](C4-AUTH.md); production browser approval remains upstream-pending.

## Reproduction

```bash
# From the CLI repository root, with the pinned upstream checkout available:
python3 scripts/c3/live.py
```

The harness archives the committed upstream revision, builds the real API binary,
creates an isolated PostgreSQL cluster, applies migrations, seeds synthetic media
through the upstream ingestion pipeline, starts the API with the documented
disposable credential, drives the compiled CLI over HTTP only, runs four upstream
S1-06 server tests, and cleans up. Sanitized result:
[C3-LIVE-REPORT.json](C3-LIVE-REPORT.json).

## Acceptance mapping

| # | Requirement | CLI-owned evidence | Result |
|---|---|---|---|
| 1 | Ingest original ten-Track Release and record canonical IDs through the CLI | `release show` reports 10 distinct Track ids; `track show` reads one | PASS |
| 2 | Favorite selected canonical Tracks | `favorite add/list/show`, repeated add, explicit remove/non-favorite remove | PASS |
| 3 | Ingest equivalent later Release with three eligible studio additions | Upstream pipeline seeds 10 originals + 3 additions; effects reuse 10 tracks, create 3 | PASS |
| 4 | Original IDs and favorites unchanged; only eligible delta added | CLI `release show` first 10 ids byte-equal; three `isAddition=true`; favorites unchanged | PASS |
| 5 | Virtual Release referencing existing Tracks plus exclusives | CLI `release show` 12 memberships: 10 shared + 2 exclusive | PASS |
| 6 | Shared identity/favorite across memberships | Shared id inspected via `track show`; favorite true | PASS |
| 7 | Accepted preferred-media upgrade without identity/listener change | Preferred digest changes; Track id and favorite stay stable; no automatic upgrade enabled | PASS |
| 8 | Duplicate ingestion, concurrency, crash recovery, reporting capture | Duplicate effects `EquivalentReused`; concurrent CLI adds converge; upstream tests pass | PASS |
| 9 | Timing/resource/storage measurements | 111 CLI commands (C3+C4+C6), 0.006–0.592 s; DB 13.5 MB; media 0.77 MB; API ~25.1 MiB RSS | PASS |
| 10 | Unsupported operations and separation of CLI vs server proof | Listed below; server-side tests are labeled separately | PASS |

## Measurements (one run)

| Measure | Value |
|---|---|
| CLI commands measured | 111 (C3+C4+C6) |
| CLI latency | min 0.006 s, mean 0.018 s, max 0.592 s |
| Database size | 14,145,215 bytes |
| Temporary media/volume bytes | 772,457 |
| API RSS after scenario | 25,704 KiB |
| Reissue ingestion | 4.5 s (10 reused, 3 created, 3 memberships) |
| Duplicate ingestion | 2.7 s (equivalent reuse, no new identity) |

## Separately verified server-side behavior

The live harness ran upstream tests against the same disposable PostgreSQL
facility:

- `ingest::concurrent_imports_converge_on_one_identity` — 1 passed.
- `ingest::pipeline_outcome_commits_one_capture_effect` — 1 passed.
- `database::publication_recovers_across_a_crash_before_the_catalog_commit` — 1 passed.
- `api_v1::reports_cover_catalog_storage_and_idempotent_ingestion_rollups` — 1 passed.

These are **server-side** verification, not CLI commands. The CLI does not expose
crash/recovery or reporting internals.

## Unsupported through the CLI (deliberately)

- Browser/OAuth/passkey sign-in and refresh; C4 implements only the published
  device grant and OS credential storage.
- Audio download/permanent media cache.
- Playlist/MQL import/export and migration apply (C5).
- Non-admin MQS and background-worker operations not exposed by the contract.
- Direct database or Storage Volume access.

## Open issues for the API owner

- The upstream Auth UI/production verification URI is still pending; the API
  currently returns a relative approval endpoint. C4 approval was exercised with
  an authorized recent disposable test session, not the browser UI.
- The disposable C3 automation credential cannot self-revoke; C4 device
  credentials use the published self-revoke endpoint.
- Independent security review and real-provider/browser qualification remain
  S3-05/S4.
