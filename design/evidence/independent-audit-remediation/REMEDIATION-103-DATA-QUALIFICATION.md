# Remediation 103 — outstanding data and authentication qualification

Status: **implementer evidence**, not independent reviewer acceptance. All runs
are local, disposable and synthetic; no owner media, NAS, installation, provider
or published artifact was used. Candidate identity is recorded in
[`CANDIDATE-103.md`](CANDIDATE-103.md).

## Candidate identity

| Item | Value |
|---|---|
| Application source commit | `84690a1154720a4cad191d92c74baaba72d834ab` |
| API image | `sha256:4dc7e6c2e98b58a14cff4400a89d623046ef23a3efd8639a6e6dfd1e3c4512c0` (source `4142430b…`) |
| Admin UI image | `sha256:3777dc7c1144b34fa6d00c03beeb8157bc1f39f487f6ad6e3b006c5051b5d253` (source `844db8bc…`) |
| Auth UI image | `sha256:9677d51965256bb20cfdcf55625f5487e6ccd47225367096ba2574a8d9c6e61d` (source `2f21aad7…`) |
| CLI image | `sha256:1a0ae30a97be572fbd1e5e3b5add0778429b3a8608a86cbd2cf8a394576e3c2a` (source `5a38a419…`) |
| Qualification run | `q102-final103`, built clean with `--require-clean` |
| Product / API / UI / CLI versions | 1.0.0 / 1.1.0 / 2026.11.0-rc.0 / 2026.11.0-rc.1 |
| OpenAPI | 1.1.0, SHA-256 `7ec27e49e48dc5babaff66cfb4d61e3a2675726fbde8a233b68afef28b3c3988` |


## Auth UI real-stack passkey failure (resolved)

**Root cause (reproduced in the normal order).** All six suites share one
disposable account. The account suite deliberately verifies an additional contact
(`newcontact@example.test`). The passkey suite then nulled only
`listener@example.test` before asserting that revoking its passkey would be
refused as the last usable sign-in path. The API correctly found the additional
verified contact, so removal succeeded and the assertion either timed out or
(once the removal completed) matched the closing modal's descriptive copy as
well as the error alert. This was shared fixture state plus an ambiguous locator,
not an application authorization defect: the API still enforced the invariant
against real database state.

**Correction.** The suite snapshots every verified contact for the account,
clears them for the last-path scenario, and restores the exact prior timestamps
in a `finally` block. The refusal assertion is scoped to the alert that the API
error renders. No timeout was increased, no rate limit was disabled, no test was
reordered or skipped, and no security control was weakened. The six-suite run is
now a mandatory `integration` job in `.github/workflows/auth-ui.yml`.

**Verification.** Two consecutive complete runs after the correction against
the final candidate source: 6/6 passed in 44.8 s and 6/6 passed in 44.3 s;
the passkey suite took 5.6 s and 5.9 s. Two earlier consecutive runs on the same
corrected suite also passed 6/6 (52.9 s, 45.7 s). Sanitized reports are the
`A*-LIVE-REPORT.json` files under `auth-ui/design/evidence/`.

## Composed worker defect found while measuring endurance

An idle composed API committed **24,040 PostgreSQL transactions in three
seconds** and pinned one CPU core. With one long-running attempt and idle slots,
the supervisor immediately refilled every slot that found no work. The
supervisor now waits out the idle backoff before refilling a no-work slot.
The same measurement afterwards showed **0.07% CPU**, six idle connections and
no `idle in transaction` session. Regression:
`database::idle_supervisor_backs_off_while_one_slot_stays_busy`.

## DATA-11 — exact-byte reimport processing

`scripts/reimport_probe.py` runs the real pipeline against a disposable
PostgreSQL cluster and storage volume with logging `ffmpeg`, `ffprobe` and
`fpcalc` shims on `PATH`. Application counters and actual child-process
invocations agreed in every scenario:

| Scenario | Decodes | Skips | Probes | Fingerprints | Hashes | Publications | Reuse | Conflict |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Initial ingestion | 1 | 0 | 1 | 1 | 1 | 1 | 0 | 0 |
| Equivalent exact-byte reimport | 0 | 1 | 1 | 0 | 1 | 0 | 1 | 0 |
| Shared-byte conflict | 0 | 1 | 1 | 0 | 1 | 0 | 0 | 1 |
| Approved conflict resolution | 0 | 1 | 1 | 1 | 1 | 0 | 0 | 0 |
| Subsequent equivalent reimport | 0 | 1 | 1 | 0 | 1 | 0 | 1 | 0 |
| Retagged media | 1 | 0 | 1 | 1 | 1 | 1 | 0 | 0 |
| Modified media | 1 | 0 | 1 | 1 | 1 | 1 | 0 | 0 |

Exact reimports still hash the full source (`bytesHashed` equals the file size)
and run one metadata probe, but spawn no `ffmpeg`/`fpcalc` and do not publish.
Changed bytes are fully decoded and published. Every referenced object was
re-hashed from disk and matched its database digest/size; the approved distinct
Track shares one physical object with the original. Evidence:
[`data11-reimport-activity.json`](../data11-reimport-activity.json).

## DATA-17/DATA-08 — composed failure windows

`scripts/fault_windows.py` injects faults into the real composed candidate and
verifies database references, physical objects and media hashes, then restores
the environment and proves recovery. All ten windows and their recoveries pass:

| Window | Injection | Invariant verified |
| --- | --- | --- |
| Staging before publication | object shard read-only after staging | no visible object, no catalog row; retry publishes one verified object |
| Publication before commit | trigger rejects `media_asset` insert | complete orphan object; retry adopts the same inode and commits |
| Lease ownership lost | durable owner epoch advanced during normalization | stale attempt commits nothing; replacement commits one verified object |
| Replacement worker | API crash while leased, then restart | replacement produces one valid object; no stale overwrite |
| Interrupted move | target shard read-only during copy | source reference/object intact; retry moves and verifies target |
| Reclamation | source shard read-only after reference switch | target verified, source retained; retry reclaims source without touching target |
| Quarantine | database backend terminated while waiting | asset stayed available with intact bytes; normal quarantine/release recover |
| Cancellation | cancel at a per-Track boundary | remaining Tracks stop; committed media verified; retry completes all Tracks |
| Marker loss | remove `.melodee-volume` | publication refuses, no object/staging/catalog write; restore recovers |
| Mount identity loss | replace mount with empty directory | no write into the unintended directory; restore recovers playback/ingest |

Two real defects were corrected. First, an interrupted reclamation left a
retired generation that a later successful move never reclaimed;
`storage_lifecycle::reclaim_retired` now finishes reference-aware cleanup and
leaves shared/current objects in place. Second, a retried move to the same volume
unlinked the content-addressed object that the new generation still referenced;
`move_asset` now detects the same volume+path object and marks the old generation
reclaimed without unlinking. Regression tests cover both.
Evidence: [`data17-fault-windows.json`](../data17-fault-windows.json).

## DATA-25 — composed export cancellation and disconnection

Through the real HTTPS edge and API container over 200,000 synthetic Tracks:

- Complete export: 29,624,787 bytes, verified digest, 0.45 s.
- Slow client: 2.81 s at a throttled read rate, complete and digest-verified.
- Three abrupt disconnections after 32 KiB; repeated cancelled exports; a fresh
  complete export still succeeded.
- Favorites exported during concurrent writes matched the start snapshot exactly
  (same ordered digest and count); the fresh export included the persisted write.
- Peak API RSS < 19 MiB, 16 file descriptors, 6 PostgreSQL connections, zero
  idling transactions. Resources returned to the baseline range in **3.4 s**
  against a documented **60 s** bound.
Evidence: [`data25-export-cancellation.json`](../data25-export-cancellation.json).

## DATA-27 — 40K/150K/550K synthetic scale matrix

Existing benchmark binaries (`listener_benchmark`, `search_benchmark`) run
against a disposable PostgreSQL 17.6 container. Ordinary search/playback,
reporting and export are separated below. Sizes are the benchmark's synthetic
catalogs, not media.

| Benchmark | Tracks | Database | API RSS peak | PostgreSQL memory peak | Max connections | No failures |
| --- | ---: | ---: | ---: | ---: | ---: | --- |
| listener | 40,000 | 55.6 MB | 32.4 MiB | 143.3 MiB | 14 | yes |
| listener | 150,000 | 158.8 MB | 78.1 MiB | 242.2 MiB | 13 | yes |
| listener | 550,000 | 538.4 MB | 148.3 MiB | 364.4 MiB | 16 | yes |
| search | 40,000 | 48.6 MB | 14.4 MiB | 241.9 MiB | 10 | yes |
| search | 150,000 | 112.0 MB | 15.0 MiB | 230.0 MiB | 5 | yes |
| search | 550,000 | 341.8 MB | 14.5 MiB | 238.5 MiB | 5 | yes |

Representative listener p50/p95 latency (ms):

| Operation | 40K | 150K | 550K |
| --- | --- | --- | --- |
| search (`subsonic_search3`) | 10.1 / 12.5 | 17.0 / 19.3 | 147.8 / 186.9 |
| random playback | 12.9 / 14.6 | 33.3 / 42.7 | 102.3 / 116.2 |
| charts 365d (reporting) | 186.8 / 198.2 | 629.9 / 695.7 | 2,392.4 / 2,496.4 |
| whole-state export | 1.4 / 1.5 | 1.1 / 1.7 | 1.3 / 1.9 |
| MQL favorite | 2.5 / 3.1 | 6.5 / 8.6 | 30.3 / 31.7 |

All 80-request concurrent mixes returned zero failures; random-sample
distribution checks reported zero duplicates. Evidence:
[`data27-scale-matrix.json`](../data27-scale-matrix.json). Real-media and NAS
qualification are not claimed.

## DATA-28 — 30-minute composed mixed load

Final composed run: 1,800.8 s, 29 resource samples (at least one per minute),
**24,531 requests and zero request failures**. Six synthetic ingestions all
succeeded (p50 2.31 s); 14 complete exports (30.5–31.3 MB, p50 482 ms, p95
522 ms) all digest-verified; 29 scheduled-operation runs. Search p95 11.5 ms,
history 8.5 ms, session principal 2.8 ms, sessions 2.7 ms, listening statistics
378 ms, ranged playback 5.8 ms, play reporting 47 ms, MQL 53 ms, playlists
5.4 ms. The deliberately separate authentication loop stayed below the edge's
120 r/min ceiling (450 principal + 449 sessions requests, zero 429s).

| Resource | Baseline | Sustained range | Post-load |
| --- | ---: | ---: | ---: |
| API RSS | 18.5 MiB | 18.5–19.6 MiB | 19.4 MiB |
| API file descriptors | 17 | 15–20 | 14 |
| API child processes | 1 | 1 | 1 |
| API CPU | 0.06% | median 1.3%, max 25.4% | 0.0% |
| PostgreSQL memory | 222.3 MiB | 203.2–236.6 MiB | 191.4 MiB |
| PostgreSQL connections | 7 | 5–8 | 5 |
| Idle-in-transaction | 0 | 0 | 0 |
| Job queue depth | 0 | 0 | 0 |
| Database size | 210.0 MB | 210.0–212.7 MB | 212.7 MB |

Resources returned to the baseline range in **3.5 s** against a documented
180 s bound. Evidence:
[`data28-composed-endurance.json`](../data28-composed-endurance.json). This is a
bounded local endurance run, **not** a 24-hour qualification.

## Remaining external qualification

Real owner-media/NAS (including root-squash/stale handles), the 24-hour
endurance requirement, native ARM64, published immutable multi-architecture
images, genuinely off-host recovery, live providers, physical/synchronized
WebAuthn and human assistive-technology review remain external. The bounded
30-minute composed run is not a substitute for the 24-hour requirement.
