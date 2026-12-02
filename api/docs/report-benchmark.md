# 40K synthetic report benchmark

`src/bin/report_benchmark.rs` seeds a disposable database named `melodee_test*`
with 40,000 Tracks, 40,000 listening events, 40,000 ingestion operations/attempts
and effects, then times the report queries. It refuses to run unless
`MELODEE_ALLOW_BENCH=1` is set and the URL contains `melodee_test`.

```bash
bash scripts/dev-db.sh exec env MELODEE_ALLOW_BENCH=1 \
  cargo run --quiet --bin report_benchmark
```

Measured on the reference host on 2026-11-29 (synthetic data, warm PostgreSQL
cache after seeding; not a production or representative-corpus claim):

```json
{"scope":"synthetic_40k_disposable","tracks":40000,"seedMs":2615,
 "catalogMs":9,"ingestionDays":2,"ingestionMs":206,
 "jobsMs":2,"storageMs":2,
 "ingestionTotals":{"ingestion.assetsCreated":40000,
 "ingestion.attempts":40000,"ingestion.committedEffects":40000,
 "ingestion.membershipsAdded":40000,"ingestion.metadataFieldsUpdated":40000,
 "ingestion.tracksCreated":40000}}
```

The 40K ingestion figure recomputes the two-day rollup from 40,000 effects, not
just reading a prebuilt rollup.

A 600K run is selectable with `MELODEE_BENCH_TRACKS=600000` (all 600,000
Tracks/events/effects are distributed over the 24-hour window):

```json
{"scope":"synthetic_disposable","requestedTracks":600000,"tracks":600000,
 "seedMs":44093,"catalogMs":105,"ingestionDays":2,"ingestionMs":2765,
 "jobsMs":3,"storageMs":1,
 "ingestionTotals":{"ingestion.committedEffects":600000,
 "ingestion.attempts":600000,"ingestion.tracksCreated":600000}}
```

A writing-contention mode is selectable with `MELODEE_BENCH_CONTENTION=4`
(40K base tracks; four tasks insert 40K listening events each while reports run):

```json
{"scope":"synthetic_disposable","requestedTracks":40000,"tracks":40000,
 "catalogMs":17,"ingestionMs":278,"contentionWorkers":4,
 "contentionWaitMs":1061,"jobsMs":3,"storageMs":2}
```

This exercises PostgreSQL write contention during report queries; it does not
make the ingestion report read those events, and it is not playback/ingestion/
cover concurrency or a mixed workload budget. Large CSV exports, privacy
small-cohort review, MQL and CLI/Admin parity remain qualification work.
