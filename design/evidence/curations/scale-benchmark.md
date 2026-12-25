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
| Global Acclaim, 50-row first page | 100 | 213.122 | 242.114 | ≤ 300 ms | Met |
| Consolidated missing report, 50-row first page | 100 | 375.837 | 414.380 | ≤ 500 ms | Met |
| Curation detail | 100 | 2.851 | 3.472 | ≤ 300 ms | Met |
| 37-card Release | 100 | 4.957 | 10.358 | ≤ 300 ms | Met |
| Selected Acclaim over 20 Curations | 100 | 471.677 | 517.155 | ≤ 1,000 ms | Met |

These figures are the final local run on the same host and workload. The
pre-optimization run produced 5847/6015 ms for global, 2154/2179 ms for missing
and 1066/1084 ms for selected. The global route now limits the page, computes the
total separately and uses one aggregate status lookup; selected moved below the
1 s target. The consolidated missing report reads the maintained per-Curation
aggregate and exposes a bounded first page (`limit`/`offset`) with a separate
total; its 50-row first page runs in 0.42 s p95. The CSV export streams rows with
bounded buffers. The JSON report materializes the page it returns, so callers
should bound it with `limit`/`offset`; the default remains unbounded for
backward compatibility.

## Query plans

Recorded with `EXPLAIN (ANALYZE, BUFFERS)` inside the test:

- The summary-only global query executes in about 22 ms at 100,000 global
  summaries. The route's page limit and aggregate status lookup keep its measured
  p95 at about 0.25 s.
- The consolidated missing page query reads 100,000 rows of
  `curation_missing_summary`, groups/sorts them and applies `LIMIT 50`; the
  diagnostic plan executes in about 88 ms. The remaining route time covers the
  edition-id aggregation, the separate total count and response serialization.
- The selected-20 aggregate over 10,000 contributions executes in about 10.7 ms;
  the route time is dominated by the surrounding report processing and rank
  calculation.

## Background ingest burst

Alongside the scaled reads, the test dropped 12 tagged synthetic MP3s into the
volume `inbound/incoming` tree, ran two auto-ingest watcher scans (the first
records the directory signature; the second sees it stable), then the `ingest`
job. The watcher's `curation_reconcile` job was enqueued only if required and was
not present for this burst. Twenty global Acclaim samples were taken while the
ingest ran:

| Route | Samples | p50 ms | p95 ms | Result |
|---|---:|---:|---:|---|
| Global Acclaim during background ingest | 20 | 180.890 | 196.655 | Under target |

After the burst, 12 `Burst Track` rows existed, the 550,000 `Scale Track` rows
were unchanged, and no `auto_ingest` job remained queued or running. This is the
T20 "alongside ingestion" check.

## External PostgreSQL mode

The same scale test was run against a disposable external `postgres:17`
container (`127.0.0.1:55433`, TCP connection rather than the Unix socket used by
the local run). Results:

| Route | p50 ms | p95 ms | Target | Result |
|---|---:|---:|---:|---|
| Global Acclaim, 50-row first page | 238.802 | 264.291 | ≤ 300 ms | Met |
| Consolidated missing report, 50-row first page | 375.960 | 426.750 | ≤ 500 ms | Met |
| Curation detail | 3.599 | 4.431 | ≤ 300 ms | Met |
| 37-card Release | 5.934 | 11.316 | ≤ 300 ms | Met |
| Selected Acclaim over 20 Curations | 518.275 | 562.056 | ≤ 1,000 ms | Met |

The same query plans were recorded and the same 63 MiB custom dump/restore path
ran against the external database. This is a local container, not a remote
network deployment; measured network latency was not injected.

## Backup and restore

The test took a custom-format `pg_dump` (about 63 MiB) of the populated database,
created a separate disposable restore database, ran `pg_restore --no-owner`, and
verified 550,000 rows whose title starts with `Scale Track`. The restore
database was then dropped. This verifies local backup/restore at the synthetic
scale. It verifies local and disposable external PostgreSQL container modes. The
derived-data rebuild is exercised separately (collection reconcile plus
`rebuild_scores` with summary-population assertions). It does not verify a remote
network deployment or production upgrade/rollback.

## Explicit disposition

The workload, plans, local and external route timings, backup/restore,
derived-data rebuild and background ingest burst are recorded. All measured route targets pass at the
550k-row workload: global Acclaim p95 about 0.25 s, consolidated missing 50-row
first page about 0.42 s, selected-20 about 0.51 s, detail and cards well under
their targets. The consolidated missing report's earlier on-demand measurement
was about 2.0 s p95; the maintained summary exposed the need for a bounded page,
and the paginated JSON report now meets the first-page target.

The full CSV export now streams with bounded buffers. The JSON route is paged, but
requests without `limit` still materialize their full result set. The background
ingest burst is exercised above; the watched-ingest T12 scenario is separately
verified. No performance claim beyond the numbers above is made.
