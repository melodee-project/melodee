# E2 separate-process resource and ingestion evidence (candidate 1.8.0)

**Date:** 2026-11-30 (America/Chicago)
**Scope:** measure the **real API server process** separately from the harness,
plus the existing ingestion/normalization benchmark. Disposable only; not
production capacity and not real media/NAS qualification.

## Method

`scripts/resource_probe.py` (new) starts `target/release/melodee-api` as a child
process against a uniquely named `melodee_test_probe_*` database, applies
migrations, bootstraps an administrator, seeds 40K synthetic Tracks with
memberships, favorites and 90 days of qualified listening events, then runs a
mixed HTTP workload (search, MQL, history, charts, playlists and occasional
user-state export) at concurrency 8. It samples only the child server:
`/proc/<pid>/status` RSS/HWM/threads, `/proc/<pid>/smaps_rollup` PSS,
`/proc/<pid>/fd` count, CPU ticks, child processes, and PostgreSQL backend count.
The harness runs in a different process and is excluded.

```bash
MELODEE_PROBE_SECONDS=20 python3 scripts/resource_probe.py
```

## API server result (40K Tracks, 20 s target)

| Metric | Value |
|---|---|
| Requests / failures | 5000 / 0 |
| Duration | 13.1 s at concurrency 8 |
| Latency p50 / p95 / p99 | 2.5 / 96.4 / 106.2 ms |
| Server RSS start → max | 16.5 MB → 106.3 MB |
| Server PSS max | 103.6 MB |
| Server peak HWM | 106.3 MB |
| File descriptors max | 32 |
| Threads max | 25 |
| CPU (one core) | 38.3 % |
| PostgreSQL connections at end | 0 |
| Child processes at end | 0 |

Failures were zero, the process stayed well below 512 MiB RSS, 1024 FDs and 256
threads, no child leaked, and PostgreSQL connections returned to zero after the
workload. The RSS rise during the burst is allocator/response-buffer growth, not
unbounded growth; samples plateaued.

## Ingestion/normalization (existing synthetic benchmark)

```bash
MELODEE_ALLOW_BENCH=1 MELODEE_BENCH_TRACKS=40 \
  cargo run --release --locked --bin ingest_benchmark
```

40 synthetic releases, 384,555 bytes/track average: ingest 25.3 s (633 ms/Track,
94 Tracks/minute), normalization 23.1 s, generation 5.7 s, 40 published Tracks,
0 review items, 15.4 MB database, peak **harness** RSS 10.7 MB. The harness
orchestrates ffmpeg/ffprobe child processes; this number is not API-process memory.

## Existing failure/recovery evidence relied upon

* `soak_benchmark` (ingest → normalize → report cycles) samples in-process RSS,
  threads and FDs between cycles.
* Storage suite covers missing/read-only volumes, no local fallback, publication
  recovery and ranged playback.
* Jobs suite covers cancellation, retry, lease recovery and bounded concurrency;
  Cleanup retention is covered by the database suite.
* Backup/restore rehearsal verifies 29 rows, media/artwork digests and restored
  ranged playback.

## Limits

* Streaming was not exercised in the separate-process probe because that run
  registered no Storage Volume; streaming memory is covered by the media/soak
  suites, not by this probe.
* No real media, NAS/NFS, normalization of a real corpus, endurance run, PSS on a
  non-Linux host, or container cgroup memory limit was measured.
* The probe is a development tool, not part of the ordinary precheck gate.
* Real-library resource and endurance qualification remains external (Q3/Q4).
