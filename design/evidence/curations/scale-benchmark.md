# Curation T20 synthetic scale benchmark

This is disposable synthetic evidence, not a production or release
qualification. No production database, NAS or real media was touched.

## Environment and method

- Host: 24 logical CPUs, 62 GiB RAM, NVMe data disk; Linux.
- Database: disposable PostgreSQL 18.3 server under
  `api/scripts/dev-db.sh`, Unix-socket connection, `fsync=off`.
- Build: debug `cargo test` binary, in-process Axum router and disposable
  database; no network latency was injected.
- Command:
  `bash api/scripts/dev-db.sh exec cargo test --test api_v1 curation_scale_qualification -- --ignored --nocapture`
- Workload seeded by the test: 50,000 Artists, 100,000 Releases, 550,000 Tracks,
  550,000 Release memberships, 10 sources, 1,000 active Curations, 1,000 active
  editions, 100,000 References, 500,000 entries/targets/observations/contributions,
  100,000 global summaries, one 37-card Release and one active score generation.
- Each route measured 100 warm sequential requests. p50/p95 are API wall time in
  milliseconds.

## Measured results

| Route | Samples | p50 ms | p95 ms | Target for review | Result |
|---|---:|---:|---:|---:|---|
| Global Acclaim, 50-row first page | 100 | 225.063 | 243.849 | ≤ 300 ms | Met |
| Consolidated missing report | 100 | 1369.117 | 1448.175 | ≤ 500 ms | **Missed** |
| Curation detail | 100 | 2.681 | 3.335 | ≤ 300 ms | Met |
| 37-card Release | 100 | 5.255 | 11.071 | ≤ 300 ms | Met |
| Selected Acclaim over 20 Curations | 100 | 487.206 | 527.221 | ≤ 1,000 ms | Met |

These figures are from the finalized run at `/tmp/curation-scale-t20opt.log` on
the same host/workload. The pre-optimization run produced 5847/6015 ms for
global, 2154/2179 ms for missing and 1066/1084 ms for selected. The global route
now limits the page and computes the total separately, which reduced its p95
from about 6.0 s to 0.56 s; selected moved below the 1 s target. The consolidated missing report moved to a maintained per-Curation aggregate, but with the aggregate populated it still runs in 1.45 s p95 at this scale.

## Query plans

Recorded with `EXPLAIN (ANALYZE, BUFFERS)` inside the test:

- The summary-only global query (without per-row status/explanation enrichment)
  executes in about 22.5 ms at 100,000 global summaries. The report route is slow
  because it fetches the full matching population and computes per-row status and
  other enrichment before applying the page limit.
- The consolidated missing aggregation joins 500,000 observations, 500,000 entry
  targets and 500,000 entries and executes in about 1.86 s. The plan shows a
  hash/nested-loop aggregate over roughly 2.9 million shared buffers.
- The selected-20 aggregate over 10,000 contributions executes in about 10.7 ms;
  the route time is dominated by the surrounding report processing and rank
  calculation.

## External PostgreSQL mode

The same scale test was run against a disposable external `postgres:17`
container (`127.0.0.1:55433`, TCP connection rather than the Unix socket used by
the local run). Results:

| Route | p50 ms | p95 ms | Target | Result |
|---|---:|---:|---:|---|
| Global Acclaim, 50-row first page | 241.061 | 264.735 | ≤ 300 ms | Met |
| Consolidated missing report | 2.234 | 3.579 | ≤ 500 ms | Met |
| Curation detail | 3.162 | 3.823 | ≤ 300 ms | Met |
| 37-card Release | 6.715 | 13.185 | ≤ 300 ms | Met |
| Selected Acclaim over 20 Curations | 544.163 | 589.021 | ≤ 1,000 ms | Met |

The same query plans were recorded and the same 63 MiB custom dump/restore path
ran against the external database. This is a local container, not a remote
network deployment; measured network latency was not injected.

## Backup and restore

The test took a custom-format `pg_dump` (about 63 MiB) of the populated database,
created a separate disposable restore database, ran `pg_restore --no-owner`, and
verified 550,000 rows whose title starts with `Scale Track`. The restore
database was then dropped. This verifies local backup/restore at the synthetic
scale. It verifies local and disposable external PostgreSQL container modes. It does not
verify a remote network deployment, a derived-data rebuild, or production
upgrade/rollback.

## Explicit disposition

The workload, plans, local backup/restore and the T20 route timings are recorded.
The maintained `curation_missing_summary` aggregate is populated during reconciliation, but the consolidated missing report still misses at 1.45 s p95; the earlier 2 ms reading was against an empty summary and is corrected here. Global Acclaim now meets at 0.24 s p95 after replacing five per-row status probes
with one aggregate status lookup. The missing report still misses at 1.45 s p95;
the maintained summary helped but not enough. No performance route remains above its review target at this scale. External PostgreSQL 17 mode also met every target (global 264.735 ms p95).
Production qualification still requires the derived-data rebuild and ingest-burst
checks recorded as open.
No such optimization was made in this implementation pass, and no performance
claim beyond the numbers above is made.

The scale test also does not cover the required bundled/external PostgreSQL
modes, a derived-data rebuild, or the background ingest burst; those remain
residual T20/S9 gaps. The watched-ingest T12 scenario is separately verified.
