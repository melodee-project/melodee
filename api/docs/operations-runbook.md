# Operational runbook

## Process endpoints

- `GET /healthz` — liveness only; never checks PostgreSQL, storage or providers.
- `GET /readyz` — readiness JSON:
  - `checks.database` = `ok`, `failed` or `not_configured`;
  - `checks.storage` = `ok` or `missing` (requires a writable registered volume);
  - `200 ready` only when both are available; otherwise `503 not_ready`.

Do not restart the process solely because readiness is `503`; inspect DB/mount
first. Liveness remains `200` during dependency degradation.

## Configuration

- `MELODEE_DATABASE_URL`, `MELODEE_BIND`, logging and SMTP/Google/WebAuthn
  variables are validated at startup.
- `MELODEE_PUBLIC_BASE_URL` must be the absolute Auth UI/API base; device grants
  use `{base}/auth/device`.
- Artwork URL fetching accepts public HTTPS image URLs by default; setting
  `MELODEE_ARTWORK_PROVIDER_HOSTS` restricts it to the listed hosts.
- No production credentials belong in source, fixtures or logs.

## Start/stop/migrate

1. Verify PostgreSQL and a writable volume marker are available. With an
   external database, `melodee-api db preflight --role migration` and
   `--role runtime` validate the actual server, credentials, permissions,
   `pg_trgm` and runtime DML grants without writing.
2. Start `melodee-api`; startup applies forward migrations.
3. Check `/healthz` then `/readyz`.
4. Stop with SIGTERM; the listener shuts down gracefully. Jobs retain leases and
   are recovered by the worker loop after restart.
5. Migrations are forward-only; never edit an applied migration. Back up before
   upgrade.

## Backup/restore

Use `pg_dump`/`pg_restore` for PostgreSQL and a filesystem snapshot/copy for
volumes. The disposable rehearsal is [backup-restore.md](backup-restore.md).
Restore order: database first, then volumes; update `storage_volume.mount_path` if
the mount moved; verify `/readyz`, asset locations and a sample stream. Production
PITR/encryption/off-host storage remain operator responsibilities.

## Workers and jobs

- The process worker loop handles Reassess, Cleanup, Report, Publish, Probe,
  Reconcile, Ingest and Normalize with per-type controls.
- Monitor `/api/v1/admin/reports/jobs` and `/admin/jobs/{id}/events`; pause/drain
  before maintenance.
- Leases and owner epochs fence stale attempts.
- Worker concurrency/resource bounds are configured through job controls.

## Diagnostics

- Structured logs include reason codes, not credentials.
- Use admin reports for catalog/storage/quality/jobs/providers/ingestion.
- `GET /api/v1/admin/configuration` shows the redacted effective environment (a
  change requires a restart); `GET /api/v1/admin/doctor` runs bounded read-only
  checks for database, migrations, clock, storage, jobs, SMTP, providers,
  compatibility and configuration. Neither exposes secrets or mutates anything.
- Provider circuits and the optional artwork URL host allowlist are visible
  through admin APIs.

## Notifications

Telegram is implemented as a bounded PostgreSQL delivery queue drained every 30
seconds. It is disabled unless both bot token and chat id are configured; live
delivery to the Telegram service is **not qualified**. Inspect
`/admin/notifications`. See [telegram-notifications.md](telegram-notifications.md).

## Known operational gaps

- Local `Dockerfile` and `docker-compose.yml` exist and are the deployment
  candidate, but no image, package, Proxmox artifact or Compose stack is
  published.
- No hosted CI evidence.
- Telegram delivery is implemented and bounded; live delivery to the external
  Telegram service remains unqualified. SMTP is implemented; live provider
  delivery likewise remains external.
- No production metrics exporter; reports/SSE are the current operational
  visibility.
- No production PITR/secret-rotation automation.

These require owner/infrastructure work; do not deploy this candidate to
production without the S3-05 and real-library gates.


## Deployment, metrics and preflight (1.7.0 feature candidate)

* Container build and compose steps: [deployment](deployment.md).
* Schema preflight before replacing a binary:
  `melodee-api migrate --check --require-current`. It detects edited applied
  migrations, downgrades and pending migrations without writing.
* `GET /api/v1/admin/metrics` exposes four readiness gauges only; scrape with an
  automation credential carrying `operations.read` or an `admin_jobs` session.
* `Cleanup` retains: expired sessions/links/nonces/device codes; reporting rollups
  and snapshots; share access 30 days; expired/revoked shares 90 days; user-state
  import plans 365 days. Listener state is never auto-deleted.
* Public share abuse response: revoke the share (`DELETE /api/v1/shares/{id}`),
  inspect the bounded `public_share_access` ledger, then tighten reverse-proxy rate
  limits. The API has no per-IP limiter by design.
* Notifications: in-app inbox, per-account subscriptions, severity/event filtering,
  aggregation, email/Telegram delivery and recovery notices are implemented. Use
  `GET /api/v1/admin/notifications` for delivery status; users manage channels at
  `/api/v1/auth/notification-subscriptions`. See [notifications](notifications.md).
  Real SMTP/Telegram delivery and installed-app notification behavior remain
  external qualification.
