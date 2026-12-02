# Sustained resource qualification — 1000-cycle run

**Process:** `target/debug/soak_benchmark` (PID 2240228), disposable PostgreSQL
and temporary local volume. This is the benchmark process hosting the real
pipeline, not a separately spawned HTTP server; the HTTP router is in-process.

- Cycles: 1000
- Wall time: 1,893,383 ms (**31.6 minutes**)
- Start RSS: **9,508 KiB**
- Final RSS: **11,500 KiB**
- Peak RSS: **12,264 KiB**
- Threads: 25 throughout
- FDs: 13 (cycle 1) → 17 (cycle 251) → 12 (cycle 1000)
- Idle PostgreSQL connections: 2 → 6 → 2
- No cycle failed; the process exited normally.

The RSS trend rises ~1 MB per 250 cycles early and ~0.7 MB over the final 250,
with a final sample **below** the observed peak. This is consistent with allocator
retention/working-set growth and does not demonstrate an unbounded leak, but 31.6
minutes is not a 24-hour proof. PostgreSQL RSS/CPU, child PIDs, PSS, cgroup totals
and swap were not sampled by this harness. Long-duration/container runs remain
qualification work.

Command:

```bash
bash scripts/dev-db.sh exec env MELODEE_ALLOW_SOAK=1 MELODEE_SOAK_CYCLES=1000 \
  cargo run --quiet --bin soak_benchmark
```
