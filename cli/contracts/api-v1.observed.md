# Native API v1 — pinned OpenAPI contract (authoritative)

The native API is versioned by URL major (`/api/v1`) and publishes one
authoritative OpenAPI 3.1 artifact. The CLI vendors it byte-for-byte at
[`openapi/v1/openapi.json`](openapi/v1/openapi.json); this file is a summary, not
a substitute for the artifact.

## Pin

| Item | Value |
|---|---|
| Upstream repository | `melodee-project/melodee` |
| Contract status | feature candidate; not published, not production-qualified |
| Upstream release tag | none for `1.7.0`; previous baseline `v1.0.0` (annotated tag `ab66dfc2…`) |
| Source development revision | `294925e9db315931ddc3821f24ca4f26daef5ec7` (provenance; working-tree based) |
| Artifact path | `openapi/v1/openapi.json` |
| Vendored path | `contracts/openapi/v1/openapi.json` |
| OpenAPI | 3.1.0 |
| Contract version | `1.7.0` |
| URL major | `1` |
| SHA-256 | `c32ec6892476fbce065ce8eb6c3486d091f882f63a154c62725cd519b6325fc9` |
| Artifact bytes | 798,988 |
| Surface | 234 paths / 287 operations / 126 administrative operations / 363 schemas |
| Served at | `GET /api/v1/openapi.json` (public, `X-Melodee-API-Version: 1.7.0`, `ETag: "openapi-1.7.0"`) |

`scripts/check-openapi.py` validates the digest, version, major, bearer scheme,
namespace, unique operation ids, responses, exact surface counts and the
automation-scope vocabulary. The live harness additionally compares the
**served** bytes with the vendored artifact and asserts the version header and
ETag.

## Native operations consumed

Catalog, system, artwork, search, favorites, playlists, MQL, listener
preferences, history/statistics, user-state portability, shares, notifications,
account security, Artist/Track merge journalling and all 126 administrative
operations are exposed through the generated operation catalog and reviewed
command hierarchy. The CLI never calls a route absent from the pinned artifact
and never invents a server route.

`admin coverage` prints the operation-to-command matrix, required scope and
implementation/live evidence for every administrative operation.

## Authentication and authorization boundary

Two credential families exist:

1. **Automation credential** — issued by the device grant
   (`POST /auth/device/code`, `POST /auth/device/token`) for 30 days, scoped, and
   **not refreshable**. The scope vocabulary has 12 values: `catalog.read`,
   `catalog.favorite.write`, `playback.report`, `reporting.read`,
   `operations.read`, `operations.write`, `catalog.admin.read`,
   `catalog.admin.write`, `providers.read`, `providers.write`, `listener.read` and
   `listener.write`. Administrative routes also require the matching account
   capability.
2. **Interactive native session** — issued by `POST /auth/magic-links/confirm` (or
   bootstrap) to requests without browser headers. It carries the account's
   rights, rotates through `POST /auth/refresh` before `rotateAtMillis`, and ends
   through `POST /auth/logout`. The CLI stores it in the OS credential store and
   performs one refresh plus one bounded retry after a 401.

The 1.7.0 transport permits automation credentials on catalog, favorite,
play-back reporting, reporting, operations, provider, catalog-administration and
listener routes; listener scopes cover the owning account's MQL, playlists,
preferences/ratings/dislikes, user-state portability, history, statistics, shares
and personal notifications. Account, storage, report-snapshot creation, review
bulk-delete, authentication-mail, automation-token and compatibility-credential
management require an interactive session. The CLI surfaces that as
`INTERACTIVE_SESSION_REQUIRED` rather than retrying or inventing a second
authentication mechanism.

`DELETE /auth/automation-tokens/self` revokes the presenting automation
credential. `POST /auth/logout` ends the presenting interactive session.

## Wire conventions

- **Authentication:** `Authorization: Bearer <opaque session or scoped automation
  token>` from the `bearerAuth` scheme. Browser cookie sessions are never used by
  the CLI.
- **Compatibility:** same URL major and same-or-newer `MAJOR.MINOR.PATCH`; unknown
  response fields are ignored; missing required fields are contract errors.
- **Errors:** `{"error":{"code","message","fields"?}}` with `X-Request-Id`.
  The CLI preserves `server_code`, HTTP status and request id in its structured
  error and maps `forbidden` to stable scope/capability/session codes.
- **Public identifiers:** all `id` fields use the contract's `uuid` format. The
  client validates path identifiers as canonical UUIDs and treats them as opaque
  and instance-scoped. Playlist entry ids are occurrence ids, never Track ids.
- **Transport:** no redirects; bounded JSON/error bodies; no TLS bypass; bearer
  never sent to non-loopback HTTP; long report/SSE/public streams have explicit
  read paths and bounds.
- **Pagination:** opaque server cursors are preserved verbatim; list limits are
  validated before the request and server `maxPageSize` is honoured. Public-share
  cursors are composite strings; the CLI accepts 1–512 characters without
  control characters and forwards them unchanged.
- **Idempotency:** favorite/rating/dislike mutations are idempotent; playlist
  import requires a client idempotency key and replays return `replayed: true`;
  play events are idempotent by client event id; user-state apply is
  revision-bound and repeatable.

## Public sharing and one-time secrets

A public-share metadata open starts or renews a bounded playback-authorization
window and returns `playbackExpiresAtMillis`; streamed byte ranges inside that
window do not consume metadata uses, while revocation or expiry ends
authorization immediately. The CLI copies the token and cursors verbatim and
does not cache authorization.

Public share tokens, automation tokens and compatibility secrets are returned
exactly once. The CLI writes them only to a private `--out` file (mode 0600) and
redacts them from stdout; recipient commands read share tokens from a private
`--token-file`. They never appear in process arguments, logs or URLs produced by
the CLI.

## C2B historical archive boundary

`melodee legacy verify` continues to validate the upstream schema-1 historical
archive locally and read-only. The server-backed import workflow consumes the
portable `melodee-user-state/1` document instead: `state inspect` validates the
document and digest locally, `state preview` never mutates listener state, and
`state apply` requires an explicit revision and `--yes`. The legacy archive is not
uploaded or applied by the CLI.
