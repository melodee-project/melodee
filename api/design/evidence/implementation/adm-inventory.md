# ADM-01–04 evidence

- ADM-01: `GET /admin/jobs` + filters/pagination; `list_jobs` store query;
  migration 0043 indexes and correlation/volume columns; API tests
  `job_inventory_filters_paginates_and_preserves_operational_fields`.
- ADM-02: `GET /admin/storage/assets`; migration 0044 indexes; safe paths and
  availability distinction; API test `storage_asset_inventory_is_safe_filterable_and_consistent`.
- ADM-03: `GET /admin/reviews/{id}`; prior decisions from audit; bounded
  `catalog_text_match` candidates (inferred, null confidence) when the subject
  text matches catalog entries; empty otherwise; stale resolution is 404.
- ADM-04: inventory has 66 admin operations; Admin UI still lacks a few
  capabilities (e.g. vendor build, no upload/staging browser); those are recorded
  in the downstream handoff rather than invented.


## Inventory performance

Synthetic metadata-only API benchmark (`src/bin/admin_inventory_benchmark.rs`),
20 warm requests each, 25-row pages:

| Tracks | assets p50/p95/p99 | jobs p50/p95/p99 | DB bytes | index bytes |
|---|---:|---:|---:|---:|
| 40K | 4.3 / 6.0 / 6.5 ms | 3.5 / 3.9 / 4.0 ms | 95.8 MB | 63.9 MB |
| 150K | 4.0 / 5.0 / 5.1 ms | 3.5 / 4.1 / 4.2 ms | 298.5 MB | 197.9 MB |
| 600K | 4.5 / 5.3 / 5.4 ms | 3.3 / 4.1 / 5.6 ms | 1.13 GB | 751 MB |

Zero failures; no synchronous filesystem stat per row. These are synthetic
metadata/SQL rows, not real-media inventory qualification.
