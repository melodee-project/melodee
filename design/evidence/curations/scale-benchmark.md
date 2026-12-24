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
| Global Acclaim, 50-row first page | 100 | 5491.907 | 5717.363 | ≤ 300 ms | **Missed** |
| Consolidated missing report | 100 | 1985.575 | 2046.588 | ≤ 500 ms | **Missed** |
| Curation detail | 100 | 2.262 | 2.804 | ≤ 300 ms | Met |
| 37-card Release | 100 | 4.786 | 12.505 | ≤ 300 ms | Met |
| Selected Acclaim over 20 Curations | 100 | 976.202 | 1009.687 | ≤ 1,000 ms | p50 met; p95 marginally missed |

These figures are from the finalized run at `/tmp/curation-scale3.log` on the
same host/workload. Earlier runs produced 5847/6015 ms, 2154/2179 ms and
1066/1084 ms respectively; the relative conclusion is stable.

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

## Backup and restore

The test took a custom-format `pg_dump` (about 63 MiB) of the populated database,
created a separate disposable restore database, ran `pg_restore --no-owner`, and
verified 550,000 rows whose title starts with `Scale Track`. The restore
database was then dropped. This verifies local backup/restore at the synthetic
scale. It does not verify the bundled-container or external PostgreSQL deployment
modes, a derived-data rebuild, or production upgrade/rollback.

## Explicit disposition

The workload, plans, local backup/restore and the T20 route timings are recorded.
The global Acclaim and consolidated missing review targets are not met at this
scale. The explicit disposition is **not production-qualified for those routes**:
the next change must push pagination/counts and status enrichment into SQL and
avoid computing per-row correlated status expressions for the full 100,000-row
population; the missing report needs either a maintained aggregate state or a
covering/materialized summary. The selected-20 p95 is borderline (about 1.0 s).
No such optimization was made in this implementation pass, and no performance
claim beyond the numbers above is made.

The scale test also does not cover the required bundled/external PostgreSQL
modes, a derived-data rebuild, or the background ingest burst; those remain
residual T20/S9 gaps. The watched-ingest T12 scenario is separately verified.
