# Melodee API core completion audit

**Date:** 2026-11-29  
**Scope:** authorized `melodee-api` implementation plus the explicitly authorized
Auth UI device-approval surface. Synthetic/disposable verification only; this is
not a production or real-corpus qualification claim.

## Implemented capabilities

- **Ingestion/normalization:** durable `Ingest` and `Normalize` handlers,
  volume-scoped `inbound/` discovery, tagged/media validation, canonical
  Artist/Release/Track resolution, duplicate/reimport reuse, storage publication,
  searchable Catalog rows, bounded cancellation and subprocess kill/reap.
- **Jobs/operations:** per-type controls, schedules, cancellation/retry/progress,
  SSE snapshots, lease heartbeat/timeout, capability-gated administration,
  integrity Probe, no-write Reconcile, Report/Cleanup/Reassess/Publish handlers.
- **CMA:** featured credits, scoped aliases, reissues/deltas, Virtual Releases,
  Various Artists, canonical Track identity, live-performance separation,
  contradictory/incomplete review, Unicode/punctuation, concurrent convergence.
- **Providers/artwork:** versioned local snapshots, cache/budget/decisions,
  artwork revisions and derivatives, optional provider host allowlist/retry/circuit,
  DecentDB export adapter and read-only CLI boundary.
- **Auth/C6:** durable sessions, device grant, absolute verification URI,
  approval details, HttpOnly cookies/CSRF/Origin checks, granular scopes
  intersected with account capabilities, logout/revocation, C6 OpenAPI coverage.
- **Auth UI:** magic-link sign-in, device-code lookup, account/client/scope/expiry
  consent, approve/deny, sign-out.

## Verification

Full gate:

```text
30 checks: 30 passed, 0 failed, 0 skipped, 0 warnings
RESULT: PASS — all checks executed and passed.
```

Counts: unit 201, API 38, ingest 10, database 57, media 6, security 5, contract 5,
soak 1, storage 10, labeled vectors 5, integration HTTP 7, scale smoke 1,
auth_flow 6, jobs_flow 5, doctests 1.

OpenAPI **1.6.0**, 102 paths / 114 operations, SHA-256
`8b1bf3f6cfbd753098e25e9e3e83fb8169c0b240c36c3a02fd0bd6917a8331f9`.

## Performance evidence

- 40K synthetic report: catalog 9 ms, two-day ingestion rollups 211 ms,
  jobs 3 ms, storage 2 ms, seed 2.5 s.
- 600K synthetic report: catalog 127 ms, rollups 2,668 ms, jobs 3 ms,
  storage 2 ms, seed 46.3 s.
- 40K footprint: 54,286,015 PostgreSQL bytes, 1,357 bytes per seeded Track.
- 40 synthetic one-second Track ingest: 25.9 s, 647 ms/Track, 92 Tracks/min,
  9.6 MB process RSS on the first run.
- Under concurrent catalog reports: 90 Tracks/min; reports 1.4 ms average,
  9.1 ms maximum; 3,528 reports during ingest.
- 200 ranged streams at concurrency 16: 535 ms, zero failures (post-ingest).
- 100 covers / 300 variants: cold 0.28 ms/variant direct, 46.6 ms HTTP cold;
  warm 0.26 ms direct, 41.2 ms HTTP warm.
- Process CPU: 370 ms over 26.6 s for the 40-Track run, excluding ffmpeg and
  PostgreSQL.

All synthetic; full details and limits in
[performance-2026-11-29.md](performance-2026-11-29.md).

## Remaining external/authorization blockers

1. **Real DecentDB/MusicBrainz qualification:** a real supported `.ddb` file or
   export, its schema/version, dataset licence and conversion view. Only a fake
   CLI and JSON fixture are available here.
2. **Provider qualification:** approved MusicBrainz/artwork provider credentials,
   terms, attribution, rate limits and real endpoints. No external charges were
   incurred.
3. **Real media/corpus:** representative audio, 40K/600K media, NAS/NFS mounts,
   sustained memory/CPU and mixed streaming/cover/worker workloads.
4. **Clients and security:** real browser/device approval, Android/Meloamp
   adaptation, supported platform matrix and independent S3-05 review.
5. **Admin UI:** separate sibling application; not authorized for modification in
   this goal.
6. **ImportState:** blocked by S4 user-state eligibility; no bypass added.
7. **CLI adoption:** `melodee-cli` must re-pin OpenAPI 1.6.0 and implement the new
   enqueue/report surfaces; this repository must not modify it.

## Recommended next actions

1. Have the CLI owner vendor 1.6.0 and run its contract/live checks.
2. Supply a real DecentDB file/export plus licence approval, then run the adapter
   against it.
3. Authorize a representative-media/40K environment and provider credentials.
4. Close S3-05 and client qualification before any production claim.
5. Only then start S4 listener-state work (`ImportState`).
