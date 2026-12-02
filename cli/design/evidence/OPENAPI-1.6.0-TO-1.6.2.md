# OpenAPI contract diff

From **1.6.0** (`185adb6`) to **1.6.2** (`480eb9e`).

| Item | Old | New |
|---|---:|---:|
| Paths | 102 | 102 |
| Operations | 114 | 114 |
| Schemas | 89 | 92 |

- Added paths: 0
- Removed paths: 0
- Added operations: 0
- Removed operations: 0
- Changed operations: 6
- Added schemas: 3
- Removed schemas: 0
- Changed schemas: 8
- Security schemes changed: False

## Changed operations

### `DELETE /api/v1/admin/job-schedules/{schedule_id}`

- **response 404** — changed

### `GET /api/v1/admin/reports/ingestion`

- **query parameter fromMillis** — added
- **query parameter timezone** — added
- **query parameter toMillis** — added
- **response 422** — added

### `GET /api/v1/artworks/{artwork_id}/{revision}/{size}`

- **path parameter revision** — changed
- **path parameter size** — changed
- **response 200** — changed

### `POST /api/v1/admin/artworks/{owner_kind}/{owner_id}`

- **response 201** — added
- **response 413** — added
- **response 503** — added
- **request content types** — changed
- **request body** — changed

### `POST /api/v1/admin/artworks/{owner_kind}/{owner_id}/fetch`

- **response 201** — added
- **request body** — changed

### `POST /api/v1/auth/automation-tokens`

- **response 422** — changed

## Changed component schemas

- `ArtworkFetchRequest` — added
- `ArtworkResponse` — added
- `AutomationScope` — added
- `AutomationToken` — changed
- `AutomationTokenIssued` — changed
- `AutomationTokenRequest` — changed
- `DeviceApproval` — changed
- `DeviceTokenResponse` — changed
