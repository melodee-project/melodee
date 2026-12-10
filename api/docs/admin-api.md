# Administrative API additions (development-era 1.7.0–1.8.0)

> These sections describe development-era revisions and retain their historical
> version labels. The authoritative current contract is native API **1.4.0**
> ([versioning](api-versioning.md)); the development-era reset changed metadata
> only and did not remove or redefine these operations.

## Jobs

`GET /api/v1/admin/jobs` requires `admin_jobs` and returns a reverse-creation
keyset page. Filters: `state`, `kind`, `fromMillis`, `toMillis`, `schedule`,
`volume`, `active`; `limit` is 1–100. Rows include state, priority, timestamps,
progress, attempts, retry/cancel eligibility, schedule and Storage Volume
association, failure class/reason and request correlation id. Processed/total item
counts are `null` when the schema has no such measurement.

## Storage Assets

`GET /api/v1/admin/storage/assets` requires `admin_storage`. Filters include
volume, format, availability, integrity state, preferred, quarantined, locked,
track and creation range. Results expose safe relative paths, never mount paths.
`available` reflects database/location state; it is not a live filesystem probe.

## Inbound browse

`GET /api/v1/admin/storage/inbound?volume=<uuid>&path=<relative>` requires
`admin_storage` and lists one bounded directory (max 200), with name, type, size
and modification time. Absolute paths, `..` and escaped symlink targets are
rejected; only relative names are returned. Hidden volume internals are skipped.

## Review evidence

`GET /api/v1/admin/reviews/{id}` requires `admin_catalog`. It returns subject,
source path, operation provenance, missing fields, factual evidence, prior
decisions, available actions and whether candidate evidence is stored. Candidate
arrays contain bounded `catalog_text_match` results when the subject text matches
catalog entries; these are explicitly inferred text matches with null confidence,
not identity proof. When no match exists they are empty and
`candidateEvidenceAvailable=false`. Resolution remains
state-gated and a second resolution is 404.

## Notifications

`GET /api/v1/admin/notifications` requires `admin_jobs` and lists bounded delivery
state. `POST /api/v1/admin/notifications/test` queues a test event for an
owner-authorized delivery check. See [telegram-notifications.md](telegram-notifications.md).


Inventory benchmark: [adm-inventory.md](../design/evidence/implementation/adm-inventory.md).

## Account administration (1.8.0)

Capability `admin_accounts`, scopes `operations.read` (GET) and
`operations.write` (mutations), and a cookie/bearer interactive session are all
required. Automation credentials may call these operations only when they carry
those scopes **and** the account holds the capability.

| Operation | Notes |
|---|---|
| `GET /api/v1/admin/accounts?q=&limit=&cursor=` | Keyset page; `limit` 1–100 (default 25), `q` ≤100 chars |
| `GET /api/v1/admin/accounts/{account_id}` | Lifecycle metadata only |
| `PUT /api/v1/admin/accounts/{account_id}/status` | `{"status":"active"\|"disabled"}`; disabled revokes every session family and invalidates automation credentials; changing your own status is `409 cannot_change_own_status` |
| `PUT /api/v1/admin/accounts/{account_id}/capabilities/{capability}` | Idempotent grant; unknown capability is `400 invalid_capability` |
| `DELETE /api/v1/admin/accounts/{account_id}/capabilities/{capability}` | Revoke; removing the last `admin_accounts` grant is `409 last_account_administrator` |
| `DELETE /api/v1/admin/accounts/{account_id}/sessions` | Revoke all families, returns `{"revoked":n}` |

Responses intentionally exclude contact addresses, token digests, protected
object paths and listener state. A disabled account cannot authenticate by
session, refresh, magic link, passkey, Google or automation credential.

## Artist relationships (ADR-0063)

Factual Artist-to-Artist relationships link independently retained canonical
Artists (`member_of`, `founder_of`, `leader_of`, `contributor_to`,
`collaborates_with`, `side_project_of`, `backing_band_of`, `successor_of`)
without collapsing identities, aliases, or credits.

- Listener read (`GET /api/v1/artists/{artist_id}/relationships`): authenticated
  catalog read; returns only `verified` relationships referencing non-retired
  Artists.
- Administrative routes require `admin_catalog` capability and
  `catalog.admin.read` (`GET`) or `catalog.admin.write` (`POST`, `PATCH`,
  `DELETE`). Every mutation records an `operations_audit` entry
  (`artist_relationship.created`, `.updated`, `.verified`, `.rejected`, or
  `.deleted`).

| Operation | Notes |
|---|---|
| `GET /api/v1/artists/{artist_id}/relationships` | Verified relationships only (both directions, with human-readable labels) |
| `GET /api/v1/admin/artists/{artist_id}/relationships` | All statuses (`unverified`, `verified`, `rejected`) plus `evidence[]` provenance |
| `POST /api/v1/admin/artists/{artist_id}/relationships` | Creates a relationship with required `evidenceSummary`; resolves Artist redirects; canonicalizes symmetric `collaborates_with` ordering; validates calendar dates |
| `PATCH /api/v1/admin/artist-relationships/{relationship_id}` | Updates partial dates/ended/notes or transitions `verificationStatus` |
| `DELETE /api/v1/admin/artist-relationships/{relationship_id}` | Removes the relationship link only; never modifies either Artist's releases, artwork, metadata, or listener state |
