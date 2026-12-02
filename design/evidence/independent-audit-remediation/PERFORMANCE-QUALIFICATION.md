# Performance and endurance qualification

## Streaming export (DATA-25)

Whole-state export is now a bounded-memory streaming endpoint; see
`r3-composed/STREAMING-EXPORT-QUALIFICATION.md` and
`r3-composed/stream-probe-*.json`.

- 200,001-row and 550,000-row export tests pass through the real store, with the
  envelope parsed and the digest verified over the streamed document bytes.
- 200K runtime: full export 32.4 MB RSS / 18 FDs; slow client 33.0 MB / 19 FDs;
  three simultaneous exports returned `200, 200, 503`.
- 550K-track probe: 30/30 exports succeeded, 24.1 MB max API RSS, export p50
  1,942 ms / p95 2,095 ms / p99 2,603 ms.
- Disconnect/DB-failure tests are recorded with the transient idle-transaction
  sample disclosed in the same document.

## Re-executed resource probes (2026-12-02)

`api/scripts/resource_probe.py` against the final release binary and a disposable
PostgreSQL, 7,500 mixed requests at concurrency 8. Exports are every 250th
request and each response is parsed and digest-checked.

| Scale | Requests | Failures | Overall p50 | Overall p95 | Max RSS | Max PSS | FDs | Threads |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| 40,000 | 7,500 | 0 | 3.3 ms | 115 ms | 21.8 MB | 19.9 MB | 34 | 25 |
| 150,000 | 7,500 | 0 | 6.2 ms | 392 ms | 25.3 MB | 19.6 MB | 34 | 25 |
| 550,000 | 7,500 | 0 | 17.5 ms | 1,103 ms | 24.1 MB | 21.3 MB | 34 | 25 |

Per-operation p50/p95/p99 (requests; failures):

| Operation | 40K | 150K | 550K |
|---|---|---|---|
| search | 3.5/5.3/7.8 ms (1,500; 0) | 5.8/7.7/10.8 ms (1,500; 0) | 17.3/21.2/80.2 ms (1,500; 0) |
| MQL execute | 3.9/5.3/8.1 ms (1,500; 0) | 8.5/10.6/12.6 ms (1,500; 0) | 30.7/36.5/181.3 ms (1,500; 0) |
| history | 1.9/3.2/21.9 ms (1,500; 0) | 2.3/3.5/5.3 ms (1,500; 0) | 2.4/3.9/44.0 ms (1,500; 0) |
| statistics | 110/138/173 ms (1,500; 0) | 371/563/631 ms (1,500; 0) | 1,062/1,790/2,060 ms (1,500; 0) |
| playlists | 1.5/2.9/4.6 ms (1,470; 0) | 1.5/2.9/4.6 ms (1,470; 0) | 1.6/3.3/116 ms (1,470; 0) |
| export | 154/174/187 ms (30; 0) | 543/580/598 ms (30; 0) | 1,942/2,095/2,603 ms (30; 0) |

Artifacts: `r3-composed/stream-probe-40k.json`,
`stream-probe-150k.json`, `stream-probe-550k.json`.

## Changes in this corrective pass

- Exact-byte reuse performs the semantic identity check before skipping
  decode/publication and records every work stage.
- Export is a true streaming response with admission, backpressure, snapshot,
  cancellation and disconnect handling.
- JWKS refresh is single-flight with a cooldown; device budgets are atomic;
  anonymous admission is bounded.

## Not qualified

- Representative real-media (license-clean owner corpus) qualification at 40K /
  150K / 550K. These probes are synthetic catalog/listener data.
- Whole-stack PostgreSQL/worker/container/cgroup memory, swap and network I/O
  were not captured; the probe measures the API process, its FDs/threads and
  PostgreSQL connection count.
- The 24-hour mixed-load composed-stack endurance requirement was not executed.
  The existing 6.8-minute run is not a substitute.
- The **import plan** still has its pre-existing 20,000-item cap and per-item
  resolution, so a 550K export cannot be imported as one plan. This is a separate
  import-scaling limitation; no large-import round trip is claimed.

These remain explicit qualification gaps; no capacity claim beyond the measured
synthetic probes is made.
