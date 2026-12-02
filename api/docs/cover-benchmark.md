# 100-cover derivative benchmark

`src/bin/cover_benchmark.rs` creates 100 synthetic covers on a disposable
`melodee_test` database and storage volume, publishes 300 JPEG derivatives
(100/250/500), then times direct service + file resolution cold and warm.

```bash
bash scripts/dev-db.sh exec env MELODEE_ALLOW_BENCH=1 \
  cargo run --quiet --bin cover_benchmark
```

Reference-host result (synthetic generated PNGs, direct storage/service path, not
HTTP/reverse proxy; 2026-11-29):

```json
{"scope":"synthetic_100_covers_direct_storage","covers":100,"variants":300,
 "seedMs":80030,"coldTotalMs":90.4,"coldAvgMs":0.30,
 "warmTotalMs":88.8,"warmAvgMs":0.30,"bytes":468141}
```

`seedMs` includes 100 ffmpeg source generations and 300 derivative generations.
The direct path covers artwork DB resolution plus variant file read.

Set `MELODEE_BENCH_HTTP=1` to add an in-process HTTP measurement: 300 variant
requests at concurrency 16 over a loopback axum server. One run:

```json
{"http":{"httpColdMs":56.1,"httpWarmMs":43.8,"httpFailures":0}}
```

This covers local HTTP/response/cache-header handling, not a reverse proxy,
real network, concurrent grid/scroll with unrelated traffic, or real provider
artwork.
