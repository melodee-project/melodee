# Sustained ingest/normalize/report soak

`src/bin/soak_benchmark.rs` runs repeated cycles against a disposable database and
temporary local volume:

1. generate a one-second MP3 and ingest one Track;
2. normalize a one-second WAV to the accepted MP3 profile;
3. run catalog and job reports;
4. sample process RSS, peak RSS, thread count, open FDs and pool size.

```bash
bash scripts/dev-db.sh exec env MELODEE_ALLOW_SOAK=1 \
  MELODEE_SOAK_CYCLES=30 cargo run --quiet --bin soak_benchmark
```

Measured on 2026-11-29:

- 10 cycles / 17.5 s: RSS 9,276 → 9,620 KiB; FDs 13; threads 25.
- 30 cycles / 52.3 s: RSS 9,184 → 9,772 KiB; FDs 13 → 14; pool 2 → 3;
  threads 25 throughout.

This is not proof of no leak. RSS growth is small and plateaus, but allocator
retention, PostgreSQL shared buffers, ffmpeg child RSS/CPU, container limits,
swap, PSS and multi-hour endurance require a dedicated environment. The harness
caps at 100 cycles and must not run against production.


## 1000-cycle / 31.6-minute disposable run

- Cycles: 1000; wall 1,893,383 ms
- RSS 9,508 → 11,500 KiB; peak 12,264 KiB
- Threads 25; FDs 13 → 17 → 12; pool 2 → 6 → 2
- No failed cycles.

The harness hosts the pipeline in the benchmark process; PostgreSQL/child/cgroup
resource sampling and 24-hour endurance remain open.
