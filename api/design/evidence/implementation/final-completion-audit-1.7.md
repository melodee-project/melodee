# Final completion audit — 1.7.0 authorized implementation

> **Historical record.** This audit describes the 1.7.0 candidate. The current
> durable ledger is
> [MASTER-COMPLETION-AUDIT.md](master-completion-audit.md); the
> 1.8.0 authentication remediation is recorded in
> [auth-phase-a-1.8.md](auth-phase-a-1.8.md). Its 1.7.0 counts (107 paths/119
> operations) were stale; the committed artifact at `a2865c5` was 109/121.

**Outcome: COMPLETE — AUTHORIZED IMPLEMENTATION VERIFIED; external qualification pending.**

| ID | Status | Evidence / remaining |
|---|---|---|
| ADM-01 | VERIFIED | `GET /admin/jobs`, filters, keyset page, migration 0043, API test; index plans not separately published |
| ADM-02 | VERIFIED synthetic | `GET /admin/storage/assets`; 40K/150K/600K p95 6.0/5.0/5.3 ms; jobs p95 3.9/4.1/4.1 ms; indexes measured |
| ADM-03 | VERIFIED synthetic | review detail/evidence/prior decisions plus bounded inferred catalog text matches; provider scores/audio/provider IDs not stored |
| ADM-04 | VERIFIED contract | 68 admin operations; job/asset/review/notification and inbound browse capabilities |
| AUTH-01 | VERIFIED design | ADR 0008 |
| AUTH-02 | VERIFIED implementation | refresh endpoint, rotation/replay/disable/expiry/concurrent tests |
| AUTH-03 | PARTIAL | disposable expiry+stream recovery; physical Android/Auto open |
| RES-01 | VERIFIED | bounded helper and six deterministic fixtures; all `src/` command paths converted |
| SRCH-01 | VERIFIED | actual baseline numbers and plan analysis |
| SRCH-02 | VERIFIED synthetic | prefix/trigram indexes; 600K p95 71 ms; 150K p95 115 ms variance reported |
| CMA-01 | VERIFIED synthetic | reversed, concurrent, seeds 7/19/42 permutations and existing live/featured/virtual corpus |
| RES-02 | VERIFIED disposable | 1000 cycles / 31.6 min; RSS 9,508→11,500 KiB, peak 12,264; no failed cycles; server-process/PostgreSQL/PSS/cgroup sampling open |
| NOTIFY-01/02 | VERIFIED fixture | queue, worker, dedupe, 429/retry/local mock; live Telegram open |
| STORAGE-01 | VERIFIED disposable | read-only staging and subprocess file-size failure pass without partial publication; true ENOSPC/read-only-mount requires an authorized disposable mount |
| BACKUP-01 | VERIFIED disposable | 16-row/two-volume restore; media/artwork probe; restored API ready, search and 206 ranged playback |
| CONTRACT-01 | VERIFIED | 1.7.0, 107 paths/119 ops, diff, digest, handoff |
| SEC-01 | READY, NOT APPROVED | addendum package; independent reviewer absent |

The full precheck gate passes; this is not production or independent-security
approval.
