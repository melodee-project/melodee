# C6 — administrative and reporting implementation evidence

**Status:** implemented against the native API **1.0.0**; all **76**
administrative operations have a reviewed named command path, and the
disposable live suite exercises every independently executable operation. Not a
production-scale, real-NAS, real-provider or real-review-queue qualification.

## Pinned baseline

| Item | Value |
|---|---|
| Upstream tag / commit | `v1.0.0` / `f77dba9ea1b85bece26cb72b19088f3f41087371` |
| OpenAPI | 3.1.0, contract `1.0.0`, URL major `1` |
| Paths / operations | 159 / 183 |
| Administrative operations | 76 |
| SHA-256 | `98abbf13982c2ee9bcfccc3a0848b0002308467edefa169c4c79e952cf462f34` |

The generated catalog records method, path, parameters, request/response schemas,
success status and automation scope for every operation. The gate rejects a stale
catalog. The scope derivation mirrors the API transport's route classes
(`reporting.read`, `operations.read/write`, `catalog.admin.read/write`).

`listAdminAccounts`/`getAdminAccount`/account mutations are tag/path
administrative; the first two use `operations.read` and the mutations
`operations.write` plus the `admin_accounts` capability. `adminListJobs`,
`adminListNotifications` and `adminTestNotification` carry administrative
authority but the 1.0.0 transport restricts them to an interactive session. The
CLI implements them and surfaces `INTERACTIVE_SESSION_REQUIRED` for an automation
credential. See [operation count reconciliation](OPERATION-COUNT-RECONCILIATION.md).

## Implemented surface (76/76)

- **Reports** — six report families (catalog/ingestion/storage/jobs/providers/
  quality) in JSON/table or streamed server CSV, range/timezone filters,
  snapshots list/show/capture.
- **Jobs/schedules** — inventory with filters, per-kind controls, schedule
  create/update/retire/run-due, show, cancel, retry, progress, SSE events and
  follow mode, native ingest/normalize enqueue.
- **Storage** — volumes, assets inventory, inbound browse, volume policy,
  immediate and queued cross-volume moves, quarantine/release.
- **Catalog** — artist aliases/locks, release classification/locks, Track
  locks/asset lock/preferred asset/merge/quality/editorial genres, review list and
  review evidence detail, review resolution, corrections dry-run/apply, legacy
  track fields/preview/reconcile, quality calibration/reassessment, match
  decisions, merge split.
- **Artwork** — raw JPEG/PNG/WebP upload, provider fetch, prune, prune-cache; public
  immutable variant retrieval with ETag/304 in the separate `artwork show`.
- **Providers** — circuit inspection/reset.
- **Accounts** — list/show, enable/disable (revoking sessions and automation
  credentials), grant/revoke capability, revoke sessions.
- **Notifications/metrics** — sanitized delivery rows, controlled test, bounded
  Prometheus text.
- **Generic dispatch** — `admin api OPERATION_ID` by generated metadata;
  `admin coverage` offline matrix.

Destructive operations require `--yes` before any request. Non-idempotent calls
are never retried. JSON/CSV/SSE/summary output goes to stdout; confirmations and
diagnostics go to stderr.

## Automated verification

The fast suite includes `tests/c6_mock.rs` (17 tests) plus `tests/c5_mock.rs` for
the new inventory/account paths. Coverage tests assert that every one of the 76
administrative operations has a non-generic command mapping and that the matrix
matches the pinned artifact. Tests cover report paths/CSV, SSE parsing,
confirmation-before-request, scope/capability error mapping, typed job-control
bodies, ingest/normalize enqueue, artwork upload/variant behavior, account/admin
inventory paths and the complete coverage matrix.

The disposable live suite exercises reports/CSV/snapshots, jobs/SSE/retry/
schedules, native work, two-volume moves, reviews/evidence, corrections, quality,
artwork/provider circuits, account inventory/status/capability/session
administration, storage asset/inbound inventory, editorial genres, metrics and
delivery notifications. Exact verdicts are in [C3-LIVE](C3-LIVE.md) and the
sanitized report.

## Remaining external qualification

- Real 600K+/NAS/catalog scale, real provider credentials and real review queues.
- Multi-volume mount failure, real backup/restore and production browser/admin UI.
- Real Telegram/SMTP providers and named compatibility clients.
- ARM64 runtime execution for the CLI artifact (see [C7](C7-RELEASE.md)).

No upstream route is invented. The API remains the sole authority for
authorization, identity, storage and durable effects.
