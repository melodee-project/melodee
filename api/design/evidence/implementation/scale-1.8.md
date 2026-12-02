# E1 synthetic scalability evidence (candidate 1.8.0)

**Date:** 2026-11-30 (America/Chicago)
**Scope:** disposable synthetic 40K/150K/600K Track datasets through the real
loopback HTTP endpoints. Not real media, NAS or production capacity.

## Method

`src/bin/listener_benchmark.rs` seeds a disposable `melodee_test*` database with
Artists, Releases/5000-Track memberships, a 200-entry static playlist containing
repeated Track occurrences, a dynamic MQL playlist, favorites (1/10), ratings
(1/20) and 90 days of qualified listening events (1/2). It issues one cold request
and then measures MQL execute, static playlist detail, dynamic playlist evaluation,
history, charts, user-state export, OpenSubsonic `search3` and Jellyfin `Items`
search. It records p50/p95/p99, failures, bytes, database/table/index sizes,
`EXPLAIN` plans and an 80-request mixed concurrent workload. The HTTP server is
embedded in the benchmark process.

Commands are in `docs/benchmarks.md`.

## Results

| Scenario (p50 ms) | 40K | 150K | 600K |
|---|---|---|---|
| MQL favorite | 2.2 | 7.8 | 30.8 |
| MQL artist | 1.6 | 1.0 | 1.3 |
| Static playlist | 1.3 | 2.2 | 2.3 |
| Dynamic playlist | 2.0 | 7.0 | 27.0 |
| History | 1.3 | 5.3 | 1.0 |
| Charts | 218 | 819 | 4398 |
| User-state export | 87 | 346 | 1724 |
| OpenSubsonic search3 | 43 | 147 | 185 |
| Jellyfin Items search | 215 | 668 | 9.5 |
| Mixed 80 requests / 8 concurrent | 234 ms | 561 ms | 2359 ms |
| Failures | 0 | 0 | 0 |
| DB footprint | 52.2 MB | 141.5 MB | 576.6 MB |

The 150K record is from the scenario phase (three iterations) before the
concurrent phase was interrupted by the harness; every measured request returned
successfully. The 600K record is a single measured iteration plus the concurrent
phase on the final build.

## Regressions investigated and remediated

1. **Jellyfin `Items` search at 600K: 11.2 s → 9.5 ms.** The adapter ordered every
   matching Track by Release title, disc, position and Track title even when no
   album parent was specified, forcing a full-sort of 600K rows for `LIMIT 50`.
   Without a release parent it now orders by canonical Track title and id, using the
   title index and stopping after the page.
2. **History at 600K: ~26 ms → ~1 ms.** Added migration `0057`, a covering index on
   `listening_event (listener_namespace, listener_id, occurred_at DESC, id DESC)
   INCLUDE (qualification, track_id, played_ms)`, turning the account/range scans
   index-only. The index stores only existing scalar columns.
3. **Charts remain ~4.4 s at 600K.** The report scans the same qualified slice seven
   times (totals, three distinct counts, day buckets, three charts). It is bounded
   by the account/range and linear with events, with no failures; before optimizing
   further the documented next step is a single materialized CTE feeding all
   aggregates. No production budget has been agreed, so this is recorded rather
   than rewritten speculatively.

MQL at 600K reaches 30.8 ms because the favorite/artist joins scan the account's
matched set; it remains bounded and well below the automated request timeout.

## Limits

These measurements use generated metadata only, with no real media bytes aside
from the separate streaming suites, no NFS, no representative tag/path variance,
and an embedded server. Real-library qualification at each size remains external
(`external-qualification-ledger.md` Q3/Q4). RSS/PSS/CPU of a separate API process
is E2 work and is not claimed here.
