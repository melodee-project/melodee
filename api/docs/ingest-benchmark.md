# Synthetic inbound ingest/normalization benchmark

`src/bin/ingest_benchmark.rs` measures the real pipeline with disposable media and
a disposable PostgreSQL database. It refuses to run without
`MELODEE_ALLOW_BENCH=1` and a `melodee_test*` database.

```bash
bash scripts/dev-db.sh exec env MELODEE_ALLOW_BENCH=1 \
  MELODEE_BENCH_TRACKS=40 cargo run --quiet --bin ingest_benchmark
```

It generates one-second synthetic MP3s, ingests one 40-Track Release through the
canonical pipeline, reports latency/throughput/database bytes/RSS, then converts
20 generated WAVs to the accepted MP3 profile.

Measured on the reference host on 2026-11-29:

```json
{"scope":"synthetic_disposable","tracks":40,"generationMs":6069,
 "ingestMs":25894,"msPerTrack":647,"tracksPerMinute":92,
 "publishedTracks":40,"reviews":0,"databaseBytes":13399743,
 "bytesPerTrack":334993,"rssKb":9576,"peakRssKb":9576,
 "normalizedFiles":20,"normalizeMs":23692}
```

Interpretation limits:

- one-second synthetic tones, not representative audio duration or encoding
  complexity;
- generation time is reported separately from ingest time;
- `databaseBytes` includes the whole schema, so `bytesPerTrack` includes fixed
  overhead and is not an audio-storage estimate;
- RSS is this process and does not include PostgreSQL shared buffers or ffmpeg;
- normalization timing includes WAV generation and process startup per file;
- `cpuMs` counts this process only (not ffmpeg children or PostgreSQL);
- `MELODEE_BENCH_CONTENTION=1` adds continuous catalog summary reads during
  ingest; one run measured 3,528 reports, 1.4 ms average, 9.1 ms max, with ingest
  at 90 Tracks/min versus 92 without contention;
- `MELODEE_BENCH_STREAM=1` adds 200 ranged streaming requests at concurrency 16;
  one run completed in 535 ms with zero failures (post-ingest only);
- `MELODEE_BENCH_STREAM_ACTIVE=1` streams the first Release while ingesting a
  second 40-Track Release; one run completed 2,208 requests during 11.9 s,
  average 19.9 ms, maximum 46.6 ms, zero failures;
- no NAS, streaming during active ingest, cover-grid, provider or real-corpus
  qualification.
