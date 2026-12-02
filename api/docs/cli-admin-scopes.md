# CLI administrative/reporting scopes

The device grant and automation-token vocabulary is least-privilege:

| Scope | Allows | Account capability still required |
|---|---|---|
| `reporting.read` | `GET /admin/reports/*` (catalog/storage/quality/jobs/providers/ingestion/snapshots) | `admin_reports` |
| `operations.read` | job controls/schedules/jobs/events, storage volumes, provider circuits (GET) | `admin_jobs`, `admin_storage`, or `admin_catalog` as applicable |
| `operations.write` | job controls/schedules/cancel/retry/progress, ingest/normalize enqueue, storage moves/quarantine, report snapshot capture, provider-circuit reset | corresponding admin capability |
| `catalog.admin.read` | reviews, locks, aliases, quality/legacy read surfaces (GET) | `admin_catalog` |
| `catalog.admin.write` | review resolution, locks, merge/split, classification, corrections import, artwork mutation/fetch | `admin_catalog` |
| `catalog.read`, `catalog.favorite.write`, `playback.report` | existing native-client operations | none |

The transport first checks the credential scope for the route, then the handler
checks the account's durable capability. A token can never grant a capability the
account lacks; `reporting.read` cannot mutate, and read-only operational scopes
cannot perform administrative writes.

The device approval screen must show the authenticated account, registered client
id, requested scopes and expiry, and require explicit consent. Code issuance does
not authorize anything. Credentials can be revoked through the normal session
token API or by the credential itself at
`DELETE /api/v1/auth/automation-tokens/self`.

`MELODEE_PUBLIC_BASE_URL` supplies the absolute browser base; the device grant
returns `{base}/auth/device` as `verificationUri`. Clients must not invent routes.
Default local value is `http://127.0.0.1:3080`; production deployments should set
an HTTPS origin serving the Auth UI.
