# Synthetic performance and resource evidence (2026-11-29)

**Scope:** disposable PostgreSQL, synthetic rows and generated audio on the
reference development host. These are repeatable engineering measurements, **not**
real-corpus, production, NAS, 40K-media, 600K-media or endurance qualification.
No provider calls or external charges occurred.

## Report/catalog workload

`bash scripts/dev-db.sh exec env MELODEE_ALLOW_BENCH=1 cargo run --quiet --bin report_benchmark`

40K synthetic Tracks/events/effects:

```json
{"catalogMs":9,"ingestionDays":2,"ingestionMs":211,"jobsMs":3,
 "seedMs":2519,"storageMs":2,"tracks":40000}
```

600K synthetic Tracks/events/effects
(`MELODEE_BENCH_TRACKS=600000`):

```json
{"catalogMs":127,"ingestionDays":2,"ingestionMs":2668,"jobsMs":3,
 "seedMs":46349,"storageMs":2,"tracks":600000}
```

The ingestion figure recomputes the two-day rollup from the seeded effects; it is
not a read of a prebuilt rollup. Seeding is excluded from the query timings.

## Database footprint

`bash scripts/dev-db.sh evidence --seed-scale 40000`

- total database bytes: **54,286,015**
- bytes per seeded Track: **1,357**
- largest relations: release_membership 16 MB total, artist 9,128 kB,
  track 8,312 kB, artist_external_identifier 3,680 kB, release 2,840 kB.
- normalized Artist/Track key lookups in the footprint plans executed in about
  0.05 ms each on the synthetic 40K fixture; this is a database index lookup, not
  a full search/MQL latency claim.

These rows include synthetic Artists, Tracks, Releases, memberships and indexes;
they are not audio bytes. The fixture is homogeneous and does not represent a
real collection.

## Inbound-to-playable functional timing

The API suite test `ingest_job_discovers_and_publishes_a_staged_release_end_to_end`
stages one tagged disposable two-second MP3, runs the durable Ingest job, resolves
the canonical Track and streams the published bytes. The test completes in about
2.3 s on this host, including fixture generation and database/job setup; it is a
functional latency observation, not a throughput or per-track budget claim.

The Normalize test converts one generated WAV to the accepted MP3 profile in
about 2.6 s including fixture generation and setup.

The dedicated ingest benchmark (`MELODEE_BENCH_TRACKS=40`) measured:

```json
{"tracks":40,"generationMs":6069,"ingestMs":25894,"msPerTrack":647,
 "tracksPerMinute":92,"databaseBytes":13399743,"bytesPerTrack":334993,
 "rssKb":9576,"peakRssKb":9576,"normalizedFiles":20,"normalizeMs":23692}
```

This is one-second synthetic audio; `bytesPerTrack` includes the whole schema and
is not an audio-storage estimate. See [ingest-benchmark.md](../../../docs/ingest-benchmark.md).

The process-level CPU measurement for the 40-Track run was 370 ms over 26.6 s
(about 1% of one core). This excludes ffmpeg child CPU and PostgreSQL server CPU,
so it is not total host utilization.

With `MELODEE_BENCH_CONTENTION=1`, the same 40-Track ingest ran while a reporter
continuously executed catalog summaries:

```json
{"tracks":40,"generationMs":5609,"ingestMs":26491,"msPerTrack":662,
 "tracksPerMinute":90,"interactiveReports":3528,"interactiveAvgUs":1435,
 "interactiveMaxUs":9093,"rssKb":10512,"peakRssKb":10512}
```

This measures concurrent report reads against ingest writes in one process; it
does not cover playback streaming, cover grids or mixed worker pools.

With `MELODEE_BENCH_STREAM=1`, 200 ranged stream requests at concurrency 16 over
loopback against the in-process router completed in 535 ms with zero failures
(about 374 requests/s); process RSS was 27.8 MB including the test server/client.
This is post-ingest streaming. With `MELODEE_BENCH_STREAM_ACTIVE=1`, the benchmark
streams the already-published Tracks while ingesting a second 40-Track Release
(reusing exact bytes): 2,208 ranged requests completed during 11.9 s of active
ingest, average 19.9 ms, maximum 46.6 ms, zero failures; process RSS was 29.3 MB
including the in-process server/client. This measures concurrent playback during
DB-heavy ingestion, not real-media/NAS contention.

## Cover grid

`bash scripts/dev-db.sh exec env MELODEE_ALLOW_BENCH=1 MELODEE_BENCH_HTTP=1 cargo run --quiet --bin cover_benchmark`

```json
{"covers":100,"variants":300,"seedMs":92019,"coldTotalMs":84.46,
 "coldAvgMs":0.282,"warmTotalMs":79.10,"warmAvgMs":0.264,
 "http":{"httpColdMs":46.56,"httpWarmMs":41.18,"httpFailures":0}}
```

This is 300 variant resolutions over direct storage and loopback axum, not a
reverse proxy, real network or concurrent grid with unrelated traffic.

## Known measurement gaps

- Ingest/normalize sustained throughput and per-stage latency at 40K/600K-media
  scale (the 40-Track synthetic run is single-process and one-second audio).
- Memory growth, CPU utilization and subprocess lifecycle under sustained
  ingestion; the current RSS figures are single-run process values.
- Search index size and search latency at representative scale.
- Concurrent streaming under ingestion/background load.
- Real reverse-proxy/concurrent cover-grid measurement (the local measurement
  above is not that).
- Database contention with mixed ingestion + playback + reporting.
- Real media, NAS/NFS, provider, device and production qualification.


## Search API

`src/bin/search_benchmark.rs` measured the published search endpoint on
metadata-only synthetic catalogs. 40K: common-term p50 27.5 ms; 150K: 95 ms;
600K: 494 ms (p95 523 ms). 200 concurrent high-frequency requests took 746 ms
(40K), 2.68 s (150K) and 12.58 s (600K) with zero failures. Rare-term queries at
600K were 173–194 ms p50. High-frequency leading-LIKE scans remain a measured
risk; see [search-benchmark.md](../../../docs/search-benchmark.md).
