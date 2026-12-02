# Streaming whole-state export — implementation and runtime evidence

## Implementation

`GET /api/v1/user-state/export` now streams the complete `melodee-user-state/1`
document without a row cap:

- a repeatable-read, read-only PostgreSQL transaction fixes one snapshot;
- each section is fetched with a server-side cursor and serialized one row at a
  time as compact JSON, with a 64 KiB application buffer;
- a bounded `tokio::mpsc` channel (4 chunks) applies backpressure;
- at most two exports are admitted per API process (`Semaphore`); excess requests
  receive HTTP 503;
- the response body hashes document bytes as they are emitted and appends the
  `digest` after the document, preserving the existing wire shape
  `{"document":...,"digest":"<sha256>"}`;
- a dropped receiver makes the producer stop, drops the transaction (rollback)
  and releases the connection; a database failure produces a stream error /
  truncated document rather than a plausible complete artifact.

The previous 200,000-row refusal and its message are gone.

## Automated tests

- `database::streamed_export_supports_more_than_two_hundred_thousand_rows`
  (200,001 favorites; parses envelope, checks digest over the streamed document
  bytes, verifies all rows).
- `database::streamed_export_supports_five_hundred_fifty_thousand_rows`
  (`#[ignore]`, run explicitly): 550,000 favorites; **PASS in 39.5 s**.
- `database::streamed_export_disconnect_releases_the_transaction_and_connection`:
  receiver dropped after the first chunk; producer returns an error; pool remains
  usable.
- Existing `user_state_portability_previews_applies_and_round_trips` still passes
  for the small export/import round trip.

## Runtime harness (200,000 favorites, disposable PostgreSQL + real API)

| Observation | Result |
|---|---|
| Full export rows | 200,000 |
| Full export RSS / FDs | 32.4 MB / 18 |
| Slow client (1 KiB then 3 s pause) RSS / FDs | 33.0 MB / 19 |
| Disconnect idle-in-transaction samples | min 0, max 1 transient (sampled 5 s) |
| Database failure during transfer | truncated stream (`IncompleteRead`); API `/healthz` 200 after |
| Three simultaneous exports | `200, 200, 503` admission |
| Response shape/digest | valid JSON, 64-hex digest |

The transient `idle in transaction == 1` sample is recorded honestly; it returned
to 0 during sampling. No second export was admitted above the limit.

## Scale probes (real API, 7,500 mixed requests, concurrency 8)

| Tracks | Failures | API max RSS | Export p50 | Export p95 | Export p99 |
|---|---:|---:|---:|---:|---:|
| 40,000 | 0 | 21.8 MB | 154 ms | 174 ms | 187 ms |
| 150,000 | 0 | 25.3 MB | 543 ms | 580 ms | 598 ms |
| 550,000 | 0 | 24.1 MB | 1,942 ms | 2,095 ms | 2,603 ms |

All 30 export requests in each run succeeded and were parsed and digest-checked by
the probe. Per-operation search/history/MQL/statistics/playlist latencies are in
the probe JSON.

## Remaining limitation

The **import plan** still has its pre-existing 20,000-item cap and per-item
resolution; a 550K export cannot currently be fed through import preview as one
plan. That is a separate import-scaling limitation, not a streaming-export
defect; no large-import round trip is claimed. The wire format and small-document
round trip are unchanged.

Artifacts: `stream-probe-40k.json`, `stream-probe-150k.json`,
`stream-probe-550k.json`, `export-stream-runtime.txt`.
