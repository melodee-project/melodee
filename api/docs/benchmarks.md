# Synthetic benchmarks

These are disposable, synthetic measurements — not production capacity claims and
not real-media qualification. They never touch production databases or music.

## Commands

```bash
# Existing surfaces: search, reports, ingestion, cover art, storage faults, soak
MELODEE_ALLOW_BENCH=1 MELODEE_BENCH_TRACKS=40000 \
  cargo run --release --locked --bin search_benchmark
MELODEE_ALLOW_BENCH=1 MELODEE_BENCH_TRACKS=40000 \
  cargo run --release --locked --bin report_benchmark
MELODEE_ALLOW_BENCH=1 MELODEE_TEST_DATABASE_URL=… \
  cargo run --release --locked --bin ingest_benchmark
MELODEE_ALLOW_SOAK=1 MELODEE_SOAK_CYCLES=10 \
  cargo run --release --locked --bin soak_benchmark

# S4/S5/S6 listener, playlist, history and compatibility surfaces
MELODEE_ALLOW_BENCH=1 MELODEE_BENCH_TRACKS=40000 MELODEE_BENCH_ITERATIONS=20 \
  cargo run --release --locked --bin listener_benchmark
MELODEE_ALLOW_BENCH=1 MELODEE_BENCH_TRACKS=150000 MELODEE_BENCH_ITERATIONS=5 \
  cargo run --release --locked --bin listener_benchmark
MELODEE_ALLOW_BENCH=1 MELODEE_BENCH_TRACKS=600000 MELODEE_BENCH_ITERATIONS=1 \
  cargo run --release --locked --bin listener_benchmark
```

`listener_benchmark` creates a uniquely named `melodee_test*` database, seeds
Artists/Releases/Tracks, a static playlist with repeated occurrences, a dynamic
MQL playlist, favorites, ratings and 90 days of qualified listening events, then
measures the real loopback HTTP endpoints. It prints a JSON record containing
p50/p95/p99 latency, failures, response bytes, database size, table/index sizes,
query plans and an 80-request mixed concurrent workload. `MELODEE_BENCH_KEEP=1`
keeps the database for inspection.

The server runs **inside the benchmark process**, so its RSS includes the harness,
HTTP client and seed buffers. Do not report that RSS as production API memory. For
separate-process measurement use `python3 scripts/resource_probe.py` (see
`design/evidence/implementation/resources-1.8.md`).

## Latest synthetic results (America/Chicago, 2026-11-30)

| Scenario (p50/p95/p99 ms) | 40K | 150K | 600K |
|---|---|---|---|
| MQL favorite filter | 2.2 / 2.4 / 3.1 | 7.8 / 7.8 / 7.8 | 30.8 / 30.8 / 30.8 |
| MQL artist filter | 1.6 / 1.8 / 2.0 | 1.0 | 1.3 |
| Static playlist (200 entries) | 1.3 / 1.5 / 2.1 | 2.2 | 2.3 |
| Dynamic playlist (MQL) | 2.0 / 2.1 / 2.2 | 7.0 | 27.0 |
| History page (50) | 1.3 / 1.5 / 2.4 | 5.3 | 1.0 |
| Charts (90 days, 25) | 218 / 223 / 224 | 819 | 4398 |
| User-state export | 87 / 96 / 96 | 346 | 1724 |
| OpenSubsonic `search3` | 43 / 47 / 50 | 147 | 185 |
| Jellyfin `Items` search | 215 / 221 / 223 | 668 | 9.5 |
| 80 mixed requests / 8 concurrent | 234 ms, 0 failed | 561 ms, 0 failed | 2359 ms, 0 failed |
| Database size | 52 MB | 141 MB | 511 MB |
| Seed time | 1.75 s | 6.7 s | 29.2 s |

Notes:

* The 600K Jellyfin number is **after** the ordering fix (previously 11,222 ms for
  the same query): searching without an album parent now orders by canonical Track
  title instead of sorting the whole matching set by Release/title/position.
* Migration `0057` adds a covering listener-report index; history at 600K fell from
  ~26 ms to ~1 ms. Charts remain ~4.4 s at 600K because the report scans the
  qualified-event slice for totals, distinct counts, day buckets and three charts.
  It is bounded, linear and did not fail; a single-pass materialized CTE is the
  documented next optimization if measured budgets require it.
* `user_state_export` is bounded but intentionally returns the whole account state;
  90 MB at 600K is expected. Streaming the export is a future option.
* No request failed in any measured size.
