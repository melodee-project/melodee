# CLI administrative/reporting scopes

The device grant and automation-token vocabulary is least-privilege:

| Scope | Allows | Account capability still required |
|---|---|---|
| `reporting.read` | `GET /admin/reports/*` (catalog/storage/quality/jobs/providers/ingestion/snapshots), including the missing-artwork reports and `tracksWithoutPreferredAsset` | `admin_reports` |
| `operations.read` | job controls/schedules/jobs/events, provider circuits (GET), configuration and System Doctor (GET) | `admin_jobs` or `admin_providers` as applicable |
| `operations.write` | job controls/schedules/cancel/retry/progress, ingest/normalize enqueue, provider-circuit reset | `admin_jobs` or `admin_providers` as applicable |
| `catalog.admin.read` | reviews, locks, aliases, quality/legacy read surfaces (GET) | `admin_catalog` |
| `catalog.admin.write` | review resolution, locks, merge/split, classification, corrections import, artwork mutation/fetch, Artist merge/relationships | `admin_catalog` |
| `catalog.read`, `catalog.favorite.write`, `playback.report` | existing native-client operations | none |

The transport first checks the credential scope for the route, then the handler
checks the account's durable capability. A token can never grant a capability the
account lacks; `reporting.read` cannot mutate, and read-only operational scopes
cannot perform administrative writes.

**Interactive-only families.** No automation scope delegates these operations,
even when a token carries `operations.read`/`operations.write` or
`catalog.admin.write`:

* account administration (`/api/v1/admin/accounts…`, including invitations and
  avatars) — `admin_accounts`;
* storage administration (`/api/v1/admin/storage/…`, including volume changes,
  moves and quarantine) — `admin_storage`;
* report snapshot capture (`POST /api/v1/admin/reports/snapshots`);
* review-queue bulk deletion (`POST /api/v1/admin/reviews/bulk-delete`);
* authentication mail diagnostics (`/api/v1/admin/auth/mail-diagnostics`).

Report snapshot **reads** remain available with `reporting.read`. Configuration
and System Doctor reads remain available with `operations.read`; both are
read-only. The Artist merge and its read-only preview are both POSTs on the
`/merge` path and require recent interactive authentication, which automation
credentials cannot satisfy.

The device approval screen must show the authenticated account, registered client
id, requested scopes and expiry, and require explicit consent. Code issuance does
not authorize anything. Credentials can be revoked through the normal session
token API or by the credential itself at
`DELETE /api/v1/auth/automation-tokens/self`.

`MELODEE_PUBLIC_BASE_URL` supplies the absolute browser base; the device grant
returns `{base}/auth/device` as `verificationUri`. Clients must not invent routes.
Default local value is `http://127.0.0.1:3080`; production deployments should set
an HTTPS origin serving the Auth UI.
