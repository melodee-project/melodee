# Real Library Qualification Program

This is the owner-operated qualification plan. It never accesses a production
Melodee installation, production database, NAS mount or music collection without
explicit authorization. Q1 is executable with disposable synthetic fixtures;
Q2–Q6 require owner-supplied media/storage/clients.

## Common environment

- Dedicated disposable PostgreSQL database named `melodee_test*`.
- Dedicated storage volume(s); no production mounts.
- `MELODEE_PUBLIC_BASE_URL`, database URL and volume paths set explicitly.
- Logs/evidence stored outside the production tree; no credentials in reports.
- Run the full gate before and after:

```bash
bash scripts/dev-db.sh exec python3 scripts/do-prechecks.py --no-color
```

## Q1 — Disposable functional qualification

| Item | Requirement / command |
|---|---|
| Environment | Local disposable PostgreSQL, temp volumes, ffmpeg/ffprobe |
| Inputs | Generated media/fixtures only |
| Commands | `make prechecks`; `make test-ingest`; `make test-api`; synthetic benchmarks below |
| Benchmarks | `MELODEE_ALLOW_BENCH=1 cargo run --bin ingest_benchmark`; `search_benchmark`; `cover_benchmark`; `MELODEE_ALLOW_SOAK=1 cargo run --bin soak_benchmark` |
| Evidence | Gate verdict, test counts, JSON benchmark output, resource samples |
| Acceptance | Full gate passes; inbound-to-playable, search, streaming and soak measurements recorded |
| Cleanup | Harness drops DB/temp volumes |
| Safety | No production credentials/mounts |

Q1 status: **executed**; evidence is in `design/evidence/implementation/` and
`docs/*benchmark.md`.

## Q2 — Representative real-media sample

| Item | Requirement |
|---|---|
| Inputs | Owner-authorized sample covering MP3/FLAC/M4A/OGG/WAV, missing/conflicting tags, Unicode names, artwork, duplicates, remasters, compilations |
| Storage | Disposable host volume; verified marker; never a production mount |
| Execution | Start API with disposable DB/volume; enqueue one Release at a time via `POST /admin/jobs/ingest`; monitor `/admin/jobs/{id}` and `/events`; inspect reviews and candidate details |
| Evidence | Source inventory, per-Release job outcomes, review list, Track/Release counts, rejected/ambiguous counts, audio/artwork counts, DB size |
| Acceptance | No fabricated identity, no source mutation, expected review cases recorded |
| Recovery | Cancel/retry jobs; verify no partial playable Releases |
| Safety | Owner confirms sample paths; no writes to source tree |

## Q3 — 40K library qualification

| Item | Requirement |
|---|---|
| Inputs | Owner-authorized ~40,000-Track library and dedicated storage |
| Infrastructure | Dedicated DB, volume(s), API/worker process; capture CPU/RSS/IO/PostgreSQL stats |
| Execution | Ingest in bounded batches; sample search/stream/cover/report latency during and after ingestion; record queue depth/failures |
| Evidence | Ingest TTP/TTS, Tracks/min, bytes/Track, DB size/index/TOAST, p50/p95/p99 search latency, stream TTFB/failures, cover latency, peak/sustained RSS/CPU |
| Acceptance | No unexplained identity loss, no partially playable Release, resource growth bounded, provisional budgets met or findings recorded |
| Cleanup | Keep evidence; remove disposable DB/volumes after owner approval |

## Q4 — Full-library qualification

Same as Q3 at approximately 550,000–600,000 Tracks, using production-like
infrastructure. Requires owner authorization of the real library, storage and
maintenance window. Record all deviations from Q3.

## Q5 — Sustained operational qualification

Repeat Q3/Q4 cycles with ingestion, normalization, search, streaming, artwork,
reports and queue drainage; observe RSS/PSS, FDs, threads, DB connections/size,
swap and children. Long-duration runs require dedicated infrastructure and must
not run against production.

## Q6 — Ecosystem qualification

Use separately owned clients (`melodee-cli`, `melodee-admin-ui`, Android,
MeloAmp). Verify auth, search, playback, favorites, admin/reporting and
revocation. This repository does not modify those clients.

## Evidence and approval

Every stage produces a timestamped JSON/Markdown record with environment,
commands, counts, timings, failures and limitations. Synthetic evidence never
substitutes for real-media qualification. Production cutover requires separate
owner authorization and the S6 runbook.
