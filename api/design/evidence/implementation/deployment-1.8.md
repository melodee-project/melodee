# D5 deployment, retention and recovery evidence (candidate 1.8.0)

**Date:** 2026-11-30 (America/Chicago)
**Scope:** container-first deployment candidate, migration preflight, metrics,
retention, backup/restore. Everything below is a local/disposable exercise; no
image, package or stack was published and no production system was touched.

## 1. Reproducible container build

```text
docker build -t melodee-api:local-candidate .
exit 0
local image: melodee-api:local-candidate, 808 MB
manifest list digest: sha256:7015a177b3d2ca31e822637b14a0c93ad883db92d8c5fdb68e5c9d556f982b6e
image config digest:  sha256:12755d86e719cf20544f733d89091c355c712a02fde0af7951beda8337bc9c01
```

Multi-stage (`rust:1.100-bookworm` build, `debian:bookworm-slim` runtime), built
with `--release --locked`, runs as `uid=999(melodee)` (non-root), and contains
`ffprobe` 5.1.9, `ffmpeg`, `fpcalc` 1.5.1 and `curl`. The exact patch base tag
`rust:1.100.1-bookworm` does not exist on Docker Hub; `rust:1.100-bookworm` plus the
repository's pinned `rust-toolchain.toml` (1.100.1) is used. A release must pin base
images by digest.

## 2. Compose validation

```text
MELODEE_DB_PASSWORD=test-only MELODEE_PUBLIC_BASE_URL=https://music.example.test \
  docker compose config >/dev/null   # exit 0
```

`docker-compose.yml` defines PostgreSQL 17 with a health check, the API with a
readiness health check, named database/data volumes and loopback-only port
publishing. UI images are intentionally not part of the API stack.

## 3. Disposable container exercise

PostgreSQL 17 and the API image on an isolated Docker network:

```text
melodee-api migrate
→ melodee-api migrate: applied; 54 migrations current, 0 pending

melodee-api migrate --check --require-current
→ melodee-api migrate: ledger present, 54 applied, 0 pending

GET /healthz → {"status":"ok","service":"melodee-api","version":"0.0.0"}
GET /readyz  → {"status":"not_ready","checks":{"database":"ok","storage":"missing"}}
GET /api/v1/openapi.json → version 1.8.0, 153 paths

melodee-api bootstrap --name "Container Admin"
→ one-time 64-hex challenge (console only)
POST /api/v1/auth/bootstrap {"code":"…"} → native session
GET /api/v1/tracks (bearer) → {"items":[]}

docker stop → "termination signal received; shutting down" / "shutdown complete"
```

`readyz` correctly reported missing storage because that disposable run registered
no Storage Volume; it did not silently fall back or claim readiness. The earlier
container-independent readiness test covers a writable volume.

## 4. Migration preflight

`melodee-api migrate --check` reports ledger presence, applied count and pending
versions, and fails on an edited applied migration, an unknown applied version or
(with `--require-current`) pending migrations. Verified against a fresh disposable
database (54 pending → exit 1) and after apply (0 pending → exit 0).

## 5. Observability

`GET /api/v1/admin/metrics` returns exactly four Prometheus gauges and requires an
`operations.read` automation credential or the `admin_jobs` capability. The
automated test proves a plain session is refused and that the body contains no
catalog/account/listener terms. Structured JSON logging is available through
`MELODEE_LOG_FORMAT=json`; request latency remains in proxy logs and report
`Server-Timing`.

## 6. Retention

`Cleanup` now removes expired/revoked share access records after 30 days, share rows
after 90 days and user-state import plans/items after 365 days, in addition to the
existing session/link/nonce/device-code/report-rollup/snapshot retention. Listener
state (favorites, ratings, dislikes, playlists, listening events, historical
summaries) is never automatically deleted.

## 7. Backup and restore rehearsal

```text
bash scripts/dev-db.sh exec bash -c 'python3 scripts/backup_restore_test.py'
→ 29 compared rows, two media digests and the artwork digest matched after restore
```

The fixture now covers canonical catalog, assets/locations, jobs/schedules,
ingestion reviews, accounts, auth families/sessions, a verified contact, a passkey
with its protected object, artwork, favorites, rating, dislike, a playlist with a
repeated Track occurrence, a listening event, a historical play summary, a public
share and a user-state import plan. Restored API readiness, search and `206`
ranged playback were re-checked. Off-host storage, PITR, encryption-key recovery and
a real-size restore remain external.

## 8. Licensing and unresolved decisions

`docs/licenses.md` records the Rust graph review (cargo-deny passes in the gate),
the Debian FFmpeg GPL-component concern, LGPL Chromaprint and the need to pin base
images by digest. **The FFmpeg/chromaprint distribution decision remains open**;
the local image is for testing only.

## 9. Not done

* Publishing images, multi-arch builds, SBOM generation and hosted image CI.
* Production-like infrastructure, real backup target/PITR and a real-library
  restore.
* Owner-operated upgrade/rollback rehearsal against a production-like deployment.
