# Sustained memory and resource soak

Disposable PostgreSQL + temporary local volume, generated one-second media,
single process. Not an endurance or production qualification.

| Run | Cycles | Wall | Start RSS | Final RSS | Peak RSS | FDs | Threads | Pool |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| A | 10 | 17.5 s | 9,276 KiB | 9,620 KiB | 9,620 KiB | 13 | 25 | 2 |
| B | 30 | 52.3 s | 9,184 KiB | 9,772 KiB | 9,772 KiB | 13→14 | 25 | 2→3 |

Each cycle ingests one Track, normalizes one WAV, and executes catalog/job
reports. RSS growth is small and flattens; FDs/pool stabilized after the first
few cycles, and threads did not grow.

## Interpretation

- This is evidence against an obvious unbounded leak over the tested window.
- It does **not** prove absence of a leak. Allocator retention, PostgreSQL shared
  buffers, ffmpeg child RSS/CPU, PSS, swap, container limits and multi-hour
  endurance are not measured here.
- A dedicated long-duration environment is required for production qualification.
- Harness: `MELODEE_ALLOW_SOAK=1 MELODEE_SOAK_CYCLES=N` (max 100); disposable
  database and temporary media only.
