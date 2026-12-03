# OpenAPI contract diff

From **1.0.1** (`b507ae833a0470e42822b96e69213155b3be57ca`) to **1.1.0** (`54f22abad305a29d7292901bae83217e587490d1`).

| Item | Old | New |
|---|---:|---:|
| Paths | 176 | 176 |
| Operations | 201 | 201 |
| Schemas | 246 | 247 |

- Added paths: 0
- Removed paths: 0
- Added operations: 0
- Removed operations: 0
- Changed operations: 5
- Added schemas: 1
- Removed schemas: 0
- Changed schemas: 3
- Security schemes changed: False

## Changed operations

### `GET /api/v1/auth/sessions`

- **response 200** — changed

### `GET /api/v1/search`

- **query parameter cursor** — added
- **query parameter limit** — changed
- **query parameter q** — changed
- **query parameter type** — added

### `POST /api/v1/admin/artworks/prune`

- **request body** — changed

### `POST /api/v1/admin/artworks/prune-cache`

- **request body** — changed

### `POST /api/v1/auth/device/approve`

- **request body** — changed

## Changed component schemas

- `Search` — changed
- `SessionDto` — added
- `TrackDetail` — changed
