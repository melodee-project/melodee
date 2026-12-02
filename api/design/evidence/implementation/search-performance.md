# Search performance remediation

Synthetic metadata-only catalogs (40K/150K/600K), published `/api/v1/search`,
loopback HTTP. Not real-media qualification.

## Investigation

The 1.6.2 benchmark measured a leading `%term%` scan with no usable trigram
support: 600K high-frequency p50 **494 ms**, p95 **523 ms**, p99 **543 ms**; 200
concurrent requests **12.58 s**. Rare/artist/release p50 **173–194 ms**. The
query materialized all matches before `ORDER BY id LIMIT`.

## Changes

- Added `pg_trgm` indexes for genuine substring fallback.
- Added `C`-collation prefix expression indexes.
- Search now tries exact matches, then a bounded prefix range on the B-tree, then
  substring fallback only for short queries when the page is still short.
- No external search service or second database.

## Final comparable measurements

| Catalog | high-frequency p50 | p95 | p99 | rare p50 | artist p50 | 200 concurrent |
|---|---:|---:|---:|---:|---:|---:|
| 40K | 10.3 ms | 11.0 ms | 13.2 ms | 3.7 ms | 4.2 ms | 327 ms |
| 150K | 23.9 ms | 114.6 ms | 122.0 ms | 2.1 ms | 1.9 ms | 888 ms |
| 600K | 65.7 ms | 71.0 ms | 78.4 ms | 2.0 ms | 2.4 ms | 3.26 s |

600K miss p95 72 ms; apostrophe/Unicode query p95 80 ms. 150K high-frequency
p95 exceeded the provisional 100 ms objective in one run (p50 24 ms); 600K met
it. This variance is reported, not hidden. All runs had zero request failures.
