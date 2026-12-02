# Published search API benchmark

`src/bin/search_benchmark.rs` starts the real in-process API router, issues
authenticated requests to `GET /api/v1/search`, and measures synthetic
metadata-only catalogs. Requires `MELODEE_ALLOW_BENCH=1` and a `melodee_test*`
database.

```bash
bash scripts/dev-db.sh exec env MELODEE_ALLOW_BENCH=1 \
  MELODEE_BENCH_TRACKS=600000 cargo run --quiet --bin search_benchmark
```

Each query gets one cold request and 40 warm requests; 200 high-frequency
requests run at concurrency 16. Synthetic metadata is not real-media search
quality or production latency.

## Final 1.7.0 measurements

| Catalog | high-frequency p50 / p95 / p99 | rare p50 | artist p50 | 200 concurrent |
|---|---:|---:|---:|---:|
| 40K | 10.3 / 11.0 / 13.2 ms | 3.7 ms | 4.2 ms | 327 ms |
| 150K | 23.9 / 114.6 / 122.0 ms | 2.1 ms | 1.9 ms | 888 ms |
| 600K | 65.7 / 71.0 / 78.4 ms | 2.0 ms | 2.4 ms | 3.26 s |

600K miss p95 72 ms; apostrophe/Unicode p95 80 ms. Zero request failures.
The 150K high-frequency p95 exceeded the provisional 100 ms objective in this run
despite a 24 ms p50; this variance is reported rather than omitted.

Before remediation (1.6.2): 600K high-frequency p50 494 ms, p95 523 ms, p99
543 ms; 200 concurrent 12.58 s. See
[search-performance.md](../design/evidence/implementation/search-performance.md).
