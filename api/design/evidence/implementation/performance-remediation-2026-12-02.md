# Performance and resource remediation evidence (DATA-21…DATA-28)

**Date:** 2026-12-02 (America/Chicago)
**Branch:** `work/audit-remediation-102` at `ab00bdb` (working tree also carried
unrelated in-flight changes from other agents; the files listed below are the
performance candidate).
**Scope:** synthetic metadata on a disposable PostgreSQL cluster. These are
engineering measurements and agreed *engineering budgets*, **not** a production,
real-media, NAS, 40K-media or 24-hour endurance qualification.

## Host, software and corpus

| Fact | Value |
|---|---|
| Host | AMD Ryzen 9 3900X, 12 cores / 24 threads, 62 GiB RAM, NVMe (`/home`) |
| Kernel / OS | Linux 6.x, Fedora-family, cgroup v2 (benchmarks not cgroup-isolated) |
| PostgreSQL | 18.3, disposable cluster, port 55550, `fsync=off`, `shared_buffers=1GB`, `work_mem=64MB` |
| Rust | rustc 1.100.1, API 1.0.1, release profile (`cargo build --release --locked`) |
| FFmpeg | 9.0.2 (libmp3lame, generated one-second fixtures) |
| Corpus | synthetic Tracks/Releases/Artists/memberships; 90→365 days of synthetic qualified events for one account |
| Database | disposable `melodee_test*` names only; dropped after each run |

Every benchmark seeds its own database, runs `ANALYZE`, and samples one operation
at a time. Runs were **sequential**. Load average (`/proc/loadavg`, 1-minute) is
recorded for each measured set; runs taken while the host was above ~4 were
discarded and rerun. The 550K random baseline and 550K search-after runs below
are marked with their start load; the 550K chart/export row started at load 6.16
and is therefore a conservative (contended) number.

Commands (each from `api/`, release binaries):

```bash
MELODEE_TEST_DATABASE_URL=postgres://melodee@127.0.0.1:55550/melodee_test_root \
MELODEE_ALLOW_BENCH=1 MELODEE_BENCH_TRACKS=<40000|150000|550000> \
MELODEE_BENCH_ITERATIONS=10 MELODEE_BENCH_RANDOM_ROUNDS=50 \
  target/release/listener_benchmark

MELODEE_ALLOW_BENCH=1 MELODEE_BENCH_TRACKS=<n> target/release/search_benchmark
MELODEE_ALLOW_BENCH=1 MELODEE_BENCH_TRACKS=<n> target/release/report_benchmark
```

The report benchmark consumes the supplied database directly; it was recreated
between sizes. All other benchmarks create a unique `melodee_test_*` database and
drop it (or keep it with `MELODEE_BENCH_KEEP=1`).

## Agreed budgets (engineering, at 550K synthetic Tracks)

| Surface | Budget |
|---|---|
| Random songs (OpenSubsonic, page 50) | p95 ≤ 300 ms; no duplicate rows; uniform decile histogram |
| Random albums (page 50) | p95 ≤ 50 ms |
| Native search, rare/prefix/Unicode/miss | p95 ≤ 50 ms |
| Native search, broad common first page | p95 ≤ 100 ms |
| Native search, 200 requests at concurrency 16 | ≤ 2 s wall |
| Ingestion report, repeat read within freshness | p95 ≤ 100 ms |
| Ingestion report, first materialization (366 d) | ≤ 3 s at 550K |
| Listening charts p95, 2 d / 30 d / 365 d | ≤ 150 / 300 / 2000 ms; body ≤ 512 KiB |
| Whole-state export | ≤ 128 MiB, ≤ 3 s, peak delta ≤ 256 MiB at 550K |
| Authentication read | measured, not targeted: 1 SELECT + BEGIN/COMMIT per request |

---

## DATA-21 — full-catalog random selection: VERIFIED_FIXED

**Defect demonstrated.** `getRandomSongs` ran
`SONG_SELECT … ORDER BY random() LIMIT n`, so PostgreSQL hydrated the wide
projection (LATERAL membership, Release, Artist, artwork, favorite, rating joins)
for every Track before the top-N sort. At 550K the plan showed a 550,000-row
`Seq Scan` plus 40,000/550,000 per-row index probes and took **9,520 ms p50**
(9,984 ms p95). `getAlbumList2?type=random` did the same over Releases with
per-Release `song_count`/duration aggregates: **347 ms p50**.

**Fix** (`api/src/compat/subsonic.rs`): sample the 8-byte internal identities
first (`SELECT id FROM track WHERE retired_at IS NULL ORDER BY random() LIMIT n`,
and the Release equivalent with OFFSET), then hydrate exactly that page with
`t.id = ANY($2)`/`r.id = ANY($1)`. Eligibility (`retired_at IS NULL`), account
authorization, uniform inclusion probability and random page order are preserved;
no row can duplicate because identities are unique.

| Size | Random songs before p50/p95 | Random songs after p50/p95 | Random albums before | Random albums after |
|---:|---:|---:|---:|---:|
| 40K | 292.7 / 297.6 ms | 12.2 / 12.9 ms | 3.37 / 3.68 ms | 0.76 / 1.52 ms |
| 150K | not rerun (defect is same shape) | 29.1 / 31.7 ms | not rerun | 0.49 / 0.51 ms |
| 550K | **9,520 / 9,984 ms** | **105.4 / 148.2 ms** | 347.5 / 356.4 ms | 1.36 / 2.26 ms |

550K plans (actual, `EXPLAIN (ANALYZE, BUFFERS)`):

```text
-- identity selection: 115.8 ms, 8,461 buffers (Seq Scan + top-N heapsort of 8-byte ids)
Limit  (actual time=115.752..115.757 rows=50)
  ->  Sort  (Sort Key: (random()); Sort Method: top-N heapsort  Memory: 28kB)
        ->  Seq Scan on track (actual rows=550000) Filter: (retired_at IS NULL)
-- page hydration: 2.0 ms, 707 buffers, no per-catalog-row join
Sort  (actual time=2.037..2.041 rows=50)
```

Sampling checks at 550K: 500 draws over 50 requests, 500 unique ids, **0
duplicate ids inside a response**, decile histogram
`[55,32,50,60,35,53,50,55,57,53]` (expected 50/decile, max deviation 18 ≈ 2.5σ).
At 40K: `[49,52,42,50,48,51,54,47,54,53]`, 0 duplicates. Result filters and
authorization were exercised through the real adapter with an API key; the
catalog is only active Tracks/Releases.

**Remaining limit:** the identity selection still scans the Track index/heap to
sort 550K keys (≈116 ms). This is deliberately retained: `TABLESAMPLE` would
change exact-uniformity and eligibility semantics. At 550K the measured p95 is
within the 300 ms budget.

## DATA-22 — native multi-query search: VERIFIED_FIXED

**Defect demonstrated.** The production cursor path (`search_page`) ranked all
matches in one `OR` predicate. For a broad common term that is a full-catalog
scan even though one 25-row page is returned. At 550K the Track branch was a
parallel sequential scan of 550K rows plus a 22.6 MiB quicksort:
**303 ms statement execution, 285 ms p50 / 294 ms p95**, and 200 requests at
concurrency 16 took **16.9 s** (~12 req/s).

**Fix** (`api/src/store/query.rs`): the *first* page now follows the existing
bounded exact → prefix → substring sequence. Exact and prefix use the normalized
B-tree range and stop at the page limit; substring is only attempted when the
page is still short. Continuation pages keep the existing deterministic
rank/key/id cursor query, so cursor semantics are unchanged (the targeted
`track_filters_sort_and_search_continuation_cover_the_full_catalog` test passes).

| Query (550K) | Before p50/p95/p99 | After p50/p95/p99 |
|---|---:|---:|
| `Search Track` (broad common) | 284.9 / 294.0 / 308.9 ms | **1.59 / 1.90 / 2.08 ms** |
| `Search Track 275000` (prefix/rare) | 1.11 / 1.18 / 1.20 ms | 1.29 / 1.98 / 2.17 ms |
| `Love Song` (common word) | 7.22 / 7.48 / 7.63 ms | 1.45 / 2.57 / 2.98 ms |
| `Café Münchén` (Unicode) | 7.04 / 8.41 / 9.18 ms | 1.46 / 2.27 / 3.04 ms |
| `zzzz-no-result` (miss) | 6.88 / 8.07 / 8.66 ms | 6.81 / 9.36 / 13.45 ms |
| 200 requests @ concurrency 16 | 16,930 ms | **82.6 ms** |

150K after: broad 1.52 / 2.44 ms p50/p95; 200@16 = 71.1 ms. 40K after: broad
5.01 / 6.92 ms; 200@16 = 169.4 ms (small corpus, fixed overhead dominates).
Empty, blank and >200-character terms return HTTP 400 without a scan. The
substring branch still uses the trigram index and was measured at 6–7 ms for
Unicode/rare terms. Plan regression was checked on prefix (8.2 ms), Unicode
(6.2 ms) and substring (303 ms, the pre-fix defect) shapes.

**Remaining limit:** a page request for a mid-string term that matches a large
fraction of titles still has to rank those matches; only the first page has the
bounded fast path. Measured broad-prefix/common cases are within budget.

## DATA-23 — ingestion reporting rollups: VERIFIED_FIXED

**Defect demonstrated.** `store::reports::ingestion_report` called
`recompute_ingestion` unconditionally on every read. At 550K a 2/30/366-day read
recomputed the rollup from the ingestion tables in **2.4 s** every time, even when
nothing changed.

**Fix** (`api/src/store/reports.rs`): reads now check whether the requested range
is fully materialized (one coverage row per day), has the current dictionary
version, and was computed within `REPORT_FRESHNESS_MS = 30 s`; only then is the
durable rollup served without recomputation. The freshness window is the explicit
policy and also bounds visibility of a source transaction that was in flight when
the rollup was computed. The response still carries `generatedAt` and
`sourceWatermark`.

| Size | Window | First read (recompute) | Repeat read | Explicit recompute |
|---:|---:|---:|---:|---:|
| 40K | 2 / 30 / 366 d | 242 / 223 / 225 ms | 33 / 31 / 33 ms | 198 / 192 / 212 ms |
| 150K | 2 / 30 / 366 d | 735 / 698 / 699 ms | 33 / 31 / 33 ms | 672 / 664 / 659 ms |
| 550K | 2 / 30 / 366 d | 2397 / 2474 / 2420 ms | **33 / 34 / 34 ms** | 2391 / 2404 / 2404 ms |

Repeat reads are ~70× cheaper at 550K and constant across the window. A new
regression test (`ingestion_report_reuses_fresh_rollup_and_refreshes_after_aging`
in `api/tests/soak.rs`) proves the unchanged read does not recompute, then ages
the rollup and inserts a late effect and asserts the recompute includes it.
Reports remain numerically correct under retry/late-event semantics; the API
matrix is unchanged.

**Remaining limit:** freshness is a 30 s bound, not event-driven invalidation.
Any change after a materialization is visible within 30 s (and immediately when
that source timestamp overtakes the rollup).

## DATA-24 — listening charts budgets: VERIFIED_COMPLETE

Measured over one account with 365 days of qualified synthetic events; 10
requests per window after one warm request. Actual numbers (550K row started at
load 6.16, so pessimistic):

| Size | 2-day p50/p95 | 30-day p50/p95 | 365-day p50/p95 | 2d/30d/365d bytes |
|---:|---:|---:|---:|---:|
| 40K | 40.4 / 47.6 ms | 48.6 / 54.1 ms | 149.7 / 177.0 ms | 40/55/243 KB |
| 150K | 41.6 / 63.2 ms | 83.1 / 84.2 ms | 597.6 / 600.6 ms | 59/75/266 KB |
| 550K | 66.5 / 73.0 ms | 198.2 / 208.5 ms | **1471 / 1660 ms** | 59/75/270 KB |

All three windows meet the agreed p95 budgets (150 / 300 / 2000 ms) and the
512 KiB body budget. The 365-day plan is a parallel sequential scan of the
account's 275K events (40 ms for the totals branch); the remaining six bounded
aggregates are what make the annual report ~1.5 s. Totals/distinct counts are
computed from the same qualified-event predicate and were compared across
repeated reads.

**Remaining limit:** a 365-day report is not instantaneous; if the UI promises
sub-500 ms for annual charts it must call this asynchronously. No UI change was
made in this packet. The 80-request mixed workload in the listener benchmark
included charts with zero failures, but a per-endpoint p95 under that mix was not
isolated.

## DATA-25 — whole-state export: PARTIALLY_RESOLVED

Bounds and round-trip are verified; cancelled/disconnected export release is not
instrumented, so the acceptance case is not fully closed.

Measured the real `/api/v1/user-state/export` response over loopback, resetting
the kernel high-water mark immediately before one export. The process includes
the harness, router and client, so the delta is an upper bound on server-side
allocation.

| Size | Export bytes | Time | Peak RSS delta | Peak RSS (whole process) |
|---:|---:|---:|---:|---:|
| 40K | 6,021,252 | 86 ms | 2.7 MiB | 60 MiB |
| 150K | 22,535,253 | 391 ms | 75.7 MiB | 205 MiB |
| 550K | **82,695,253** | **1,466 ms** | **185.0 MiB** | 360 MiB |

This is linear in account state (550K: 55K favorites, 27.5K ratings, 275K
events) and meets the agreed ≤128 MiB / ≤3 s / ≤256 MiB-delta budgets. Snapshot
semantics were not changed; the existing portability round-trip test is listed in
the verification section below. FD count stayed at 18 and returned to baseline
after the response.

**Remaining limit:** generation still materializes the document (`fetch_all` per
state category) before serialization; a *larger-than-550K* account would scale
memory at roughly 2.2× the payload. Streaming export remains the follow-up if the
agreed account-size bound is exceeded. Cancellation/disconnect release is the one
unclosed acceptance case: it was not instrumented in this synthetic run. The
handler is a single request future, so a dropped connection drops the future, but
that is not a measured leak proof.

## DATA-26 — authentication read transaction: VERIFIED_COMPLETE, NO CHANGE

Measured before any change with `pg_stat_statements` preloaded on the disposable
cluster:

- 2,000 direct `durable::authenticate` calls: p50 **0.191 ms**, p95 **0.317 ms**,
  p99 0.432 ms; exactly 2,000 authentication SELECT statements.
- 200 ordinary authenticated `GET /api/v1/history?limit=1` requests:
  **1 authentication SELECT, 1 BEGIN and 1 COMMIT per request** (200 each);
  p50 0.617 ms, p95 0.767 ms for the whole request.
- The transaction is a single `SELECT` with joins across `auth_session`,
  `auth_session_family` and `account` (no per-row work); its purpose is to read a
  consistent session/family/account state and to detect a rotated token for
  replay revocation.

No source change was made: the measured overhead is sub-millisecond and the
transaction carries a security purpose. Existing replay/revoke/rotation tests
remain the correctness gate; the bounded soak repeats 200 issue/authenticate/
revoke cycles without failure.

## DATA-27 — comparable library/resource matrix: PARTIALLY_RESOLVED

All rows below are the **same host, same release build, same disposable
PostgreSQL configuration** and were run sequentially. "Catalog-only" means
generated Artist/Release/Track metadata; "real audio" means ffmpeg-generated
MP3/WAV through the real ingest/normalize pipeline. They are not interchangeable,
and the 40-Track audio run is **not extrapolated** to 40K.

### Catalog-only matrix

| Tracks | Listener seed | Listener DB | Report seed | Report DB | Search seed |
|---:|---:|---:|---:|---:|---:|
| 40K | 1.81 s | 56.4 MB | 2.87 s | ~54.3 MB | 1.06 s |
| 150K | 7.10 s | 159.5 MB | 11.37 s | 264.6 MB | 4.09 s |
| 550K | 27.80 s | 538.2 MB | 43.62 s | 922.6 MB | 16.60 s |

Catalog-only latency at 550K (from DATA-21…25): random songs 105 ms p50,
native broad search 1.6 ms p50, 365-day chart 1.47 s, export 1.47 s. Database
bytes are synthetic metadata/indexes, not audio.

### Real-audio ingestion (40 one-second generated MP3s)

Command and total system capture:

```bash
python3 /tmp/tree_sample.py <pgdata> -- bash -c \
  'MELODEE_ALLOW_BENCH=1 MELODEE_BENCH_TRACKS=40 target/release/ingest_benchmark'
```

| Metric | Value |
|---|---|
| Wall / accepted Tracks | 41.75 s / 40 |
| Ingest / normalize | 13.82 s / 22.35 s (20 normalized) |
| Per-Track ingest | 345 ms (173 Tracks/min) |
| Database bytes | 15,680,015 (392 kB/Track including schema; not audio) |
| API/harness/ffmpeg tree peak RSS | 82.7 MiB (PSS 52.6 MiB) |
| API/harness/ffmpeg tree CPU | 4.75 s (lower bound; 0.5 s sampling misses sub-second ffmpeg) |
| Peak child processes | 3 (harness + ffmpeg + shell) |
| PostgreSQL tree peak PSS / CPU | 1.098 GiB / 0.12 s |

### Separate-process API + PostgreSQL at 40K and 550K

`scripts/resource_probe.py` under the process-tree sampler; mixed workload
(search, MQL, history, charts, playlists, periodic whole-state export) at
concurrency 8. The probe seeds the database before the measured workload, so the
PostgreSQL CPU column includes seeding; API columns are workload-only.

| Tracks | Requests / failures | Wall | p50 / p95 / p99 | API RSS max | API PSS max | API FDs / threads | API CPU (1 core) | PG PSS peak | PG CPU |
|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 40K | 3,750 / 0 | 9.6 s | 2.7 / 92.4 / 103.4 ms | 98,992 KiB | 96,133 KiB | 34 / 25 | 120.3 % | 1.18 GiB | 84.5 s (incl. seed) |
| 550K | 3,750 / 0 | 90.4 s | 14.4 / 957.4 / 1031.5 ms | 337,284 KiB | 334,672 KiB | 34 / 25 | 113.5 % | 1.42 GiB | 823.0 s (incl. seed) |

Interpretation: the 550K p95/p99 tail is dominated by the 15 whole-state exports
in the 3,750-request schedule (each ~82 MB), not by search/chart reads. The API
stayed below 337 MiB RSS / 34 FDs / 25 threads; no child process remained at the
end; PostgreSQL connections returned to 16 (pool + idle) and no API child leaked.
PG RSS summed per backend over-counts the 1 GiB shared buffer cache; PSS is the
reconciled figure.

**Why PARTIALLY_RESOLVED:** there is still no real-media 40K/150K/550K
qualification (the audio run is 40 one-second fixtures), no NAS/NFS or container
cgroup/swap accounting, and PostgreSQL CPU is confounded by the probe's seed
phase. The catalog-only 550K matrix and the 40K/550K separate-process totals are
recorded above; do not read the 40-Track audio row as 550K real-media capacity.

## DATA-28 — bounded mixed load and restart: PARTIALLY_RESOLVED

Harness: extended `soak_benchmark` (`MELODEE_SOAK_MIXED=1`,
`MELODEE_SOAK_LOADERS=4`). Every cycle performs one real ffmpeg ingest,
normalize, catalog/job report; four concurrent workers continuously issue
authenticated search, history, chart and play-upload requests. At the midpoint
the HTTP server and pool are stopped, the pool reconnects and a fresh
session/server starts against the same database, then the workload resumes.

```bash
MELODEE_ALLOW_SOAK=1 MELODEE_SOAK_CYCLES=300 MELODEE_SOAK_MIXED=1 \
MELODEE_SOAK_LOADERS=4 target/release/soak_benchmark
```

| Metric | 300-cycle run |
|---|---|
| Wall / cycles | 407.9 s (6.8 min) / 300 |
| Mixed HTTP requests / errors | 87,432 / **0** |
| Play uploads rejected as non-playable | 0 |
| Mixed p50 / p95 / p99 | 1.75 / 47.5 / 51.0 ms |
| Simulated restarts | 1 (after cycle 150) |
| Tracks after restart | 300 (no loss) |
| RSS start → final → peak | 17.4 → 21.7 → 21.7 MiB |
| RSS at cycles 30 / 100 / 200 / 300 | 19.1 / 19.6 / 21.0 / 21.7 MiB |
| Threads | 26 throughout |
| FDs | 28 (17 transiently during restart) → 28 |
| PostgreSQL connections | 8 stable (max 9) |
| Errors / stranded jobs | 0 |

The RSS curve rises ~2.6 MiB between cycle 30 and 300 and decelerates; no
FD/thread/connection monotonic growth and no stranded Track was observed across
the restart. **PARTIALLY_RESOLVED:** 6.8 minutes is not a 24-hour endurance
qualification, and the harness hosts the router in-process rather than exercising
separately managed API/worker/DB containers, cgroup limits or swap.

## Verification commands and results

| Command | Result |
|---|---|
| `cargo test --locked --test soak` | 2 passed (includes the new report-freshness regression) |
| `cargo test --locked --test api_v1 track_filters_sort_and_search_continuation_cover_the_full_catalog` | 1 passed |
| `cargo test --locked --test api_v1 refresh_rotates_credentials_detects_replay_and_honors_account_disablement` | 1 passed |
| `cargo test --locked --test api_v1 user_state_portability_previews_applies_and_round_trips` | 1 passed |
| `cargo test --locked --test auth_failure_recovery` | 2 passed |
| `cargo fmt --check -- <changed files>` | 0 (formatted) |

The full `python3 scripts/do-prechecks.py` gate was **not** run by this packet; the
lead owns the final candidate gate after all remediation branches are merged.

## Remaining limits (all actions)

- Synthetic metadata, one host, no real media, NAS/NFS, provider, device or
  production reverse proxy. 550K catalog-only rows are not 550K real-media.
- No 24-hour endurance; the bounded mixed soak is 6.8 minutes.
- PostgreSQL and the API share the host; sampler RSS is PSS-reconciled but the
  database CPU figures include the probe seed phase.
- Export cancellation/disconnect release and a larger-than-550K account were not
  instrumented.
- Search continuation pages keep the original OR query; only the first page has
  the bounded exact/prefix/substring path.

## Exact-byte repeat ingestion (DATA-11 follow-up)

Discovery already records the source device/inode; the pipeline hashes the
verified descriptor once. For bytes whose digest is already registered, the
stored asset facts are loaded and a single probe-only inspection replaces the
full decode. The probe's duration, sample rate, channels and byte size must
match the stored asset or the pipeline falls back to the full decode path. New
bytes still take the complete verify-decode path. Regression coverage:
`production_ingest_handler_records_attempt_effect_and_reason` re-imports
identical bytes and asserts the second attempt succeeds with an asset-reuse
effect; the 25-test ingestion suite and 88-test API suite pass.
