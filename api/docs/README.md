# User documentation plan

This directory contains user-facing and operator-facing instructions. The design
baseline lives in [design](../design/SPEC.md); release and compatibility policy is
in [ADR-0016](../../design/ADR/0016-ecosystem-versioning.md). The API **1.17.0**
release candidate is prepared and verified at packet scope. Its image publication
and lock pin are pending for this release, the OpenAPI artifact is not published,
the service is not deployed by this documentation, and it is not
production-qualified.

Start with [API versioning and the contract](api-versioning.md), the
[downstream handoff](downstream-handoff.md) and the
[release process](release-process.md). [Developing the Melodee API](development.md)
documents the build, configuration, endpoints and test commands. [Deployment](deployment.md)
describes the local container candidate. The system Doctor and the read-only
configuration view are delivered in the 1.7.0 candidate (see
[administrative API](admin-api.md#system-adr-0073--proposed)); a standalone
troubleshooting guide and sanitized support bundles remain future work.

These guides describe a deployment **candidate**, not a supported production
installation.

The table below lists the guides to write as working behavior becomes available.

| Guide to deliver | Required content | Delivery gate |
|---|---|---|
| Install and first run | Container deployment, mounts, HTTPS, first administrator, health checks | First supported deployment |
| Configure Melodee | Bootstrap configuration, secrets, runtime settings, restart indicators | Operations slice |
| Add and manage storage | Register and validate volumes, locks, missing mounts, capacity, moves | Storage slice |
| Import and review media | Readiness, duplicate outcomes, ambiguous cases, safe retries, useful diagnostics | Ingestion slice |
| Track quality and MQS | Validation, assessment status, quality comparison, review and reassessment | Quality slice |
| Statistics and reports | Metric definitions, coverage, filtering, privacy, CSV/JSON export | Reporting slice |
| Search and MQL | Native terminology, supported fields, quoting, privacy, dynamic playlists | Query slice |
| Playlists and user-state portability | Concert import, previews, conflicts, exports, repeatable imports | Migration slice |
| Accounts and devices | Google, passkeys, magic links, recovery, biometric unlock, device revocation | Authentication slice |
| Compatibility clients | Verified OpenSubsonic/Jellyfin client matrix and credential setup | Compatibility slice |
| Jobs and notifications | Per-type concurrency, effective limits, pause/drain, SMTP, Telegram | Operations slice |
| Backup, restore, and upgrade | Authoritative files, pending work, database consistency, keys, recovery exercises | Cutover gate |
| Troubleshooting | Correlation IDs, reason codes, doctor, sanitized support bundles | Doctor delivered in 1.7.0; support bundles remain a cutover gate |

Native UI and documentation use Artist, Release, and Track. Explain an external client's different field label only where users encounter that external protocol or application.


- [Downstream contract handoff](downstream-handoff.md)

- [Native API versioning and contract](api-versioning.md)

- [Release process](release-process.md)

- [Fresh-installation bootstrap](bootstrap.md)

- [Browser and native sessions](browser-sessions.md)

- [MQL query language](mql.md)

- [Listener state, genres and autoplay](listener-state.md)

- [Playlists](playlists.md)

- [Listening history and statistics](listening-history.md)

- [User-state portability](user-state-portability.md)

- [Public sharing](public-sharing.md)

- [Public listener profiles](public-profiles.md)

- [Notifications](notifications.md)

- [OpenSubsonic compatibility](compatibility-opensubsonic.md)

- [Jellyfin compatibility](compatibility-jellyfin.md)

- [Migration and cutover runbook](migration-runbook.md)

- [Synthetic benchmarks](benchmarks.md)

- [Deployment candidate](deployment.md)

- [Dependency and media-tool licences](licenses.md)

- [Synthetic ingest benchmark](ingest-benchmark.md)

- [Real Library Qualification Program](real-library-qualification.md)

- [Backup and restore rehearsal](backup-restore.md)

- [Search benchmark](search-benchmark.md)

- [Soak benchmark](soak-benchmark.md)

- [Admin API additions](admin-api.md)

- [Session refresh](auth-refresh.md)

- [Telegram notifications](telegram-notifications.md)
