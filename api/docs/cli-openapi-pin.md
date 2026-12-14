# CLI OpenAPI pin coordination

The authoritative native contract is **OpenAPI 3.1, contract `1.10.0`**, URL major
`1`. The contract is the **1.10.0 release baseline**, a MINOR additive release over
the published 1.7.0 contract (ADR-0016). Minor 1.10.0 carries the additive
administrative surface ADR-0069–ADR-0074 (migrations 0100–0104), including Track
metadata editing, review-queue bulk deletion, read-only configuration/System
Doctor, missing-artwork reports, native playback presence and Artist merge.
ADR-0069 through ADR-0074 are **Accepted**. The policy is in
[ADR-0016](../../design/ADR/0016-ecosystem-versioning.md).

| Item | Value |
|---|---|
| Artifact | `openapi/v1/openapi.json` in `melodee-api` |
| SHA-256 | ca705e1af918d2ac043e58443881469fce0233322c38fb42e70a0f69b973868e |
| Artifact bytes | 799,075 |
| Source development revision | `62108aa` |
| Served | `GET /api/v1/openapi.json` |
| Version header | `X-Melodee-API-Version: 1.10.0` |
| ETag | `"openapi-1.10.0"` |
| URL major | `/api/v1` |
| Paths / operations | 236 / 289 (**126 administrative**) |
| Schemas | 363 |
| Comparison | [1.9.0 → 1.10.0 diff](../design/evidence/implementation/openapi-diff-1.9.0-to-1.10.0.md) — additive: 2 operations, 5 schema changes |

The 1.8.0 release added twelve administrative operations over 1.7.0, and 1.10.0
adds no contract surface (metadata-only change):

1. `POST /api/v1/admin/reviews/bulk-delete` (ADR-0072, Accepted 2026-12-12)
2. `POST /api/v1/admin/artists/{artist_id}/merge/preview` (ADR-0074)
3. `POST /api/v1/admin/artists/{artist_id}/merge` (ADR-0074)
4. `GET /api/v1/admin/artist-merges` (ADR-0074)
5. `GET /api/v1/admin/artist-merges/{merge_id}` (ADR-0074)
6. `GET /api/v1/admin/reports/releases/missing-artwork`
7. `GET /api/v1/admin/reports/artists/missing-artwork`
8. `GET /api/v1/admin/configuration` (ADR-0073, Accepted 2026-12-12)
9. `GET /api/v1/admin/doctor` (ADR-0073, Accepted 2026-12-12)
10. `GET /api/v1/admin/tracks/{track_id}/tags` (ADR-0069)
11. `POST /api/v1/admin/tracks/{track_id}/tags/write` (ADR-0069)
12. `POST /api/v1/admin/accounts/{account_id}/invitations` (ADR-0070)

Clients that ignore unknown operations need no code change; a client that wants
the new operations must re-vendor the artifact and regenerate its typed bindings.

The `melodee-cli` owner should vendor this artifact into its
`contracts/openapi/v1/openapi.json`, update its pinned digest and expected
version/ETag, and re-run its contract/live checks. This repository does not modify
`melodee-cli`.

## Transition from development-era pins

A CLI pinned to a development-era contract (`1.6.2` and earlier) or to a prior
release must adopt the current `1.10.0` baseline explicitly:

1. Vendor the artifact from the source development revision above (or the
   repository-server commit that contains it) with
   `git show <sha>:openapi/v1/openapi.json`.
2. Update `EXPECTED_SHA256`, the expected contract version and the expected
   ETag/header in `scripts/check-openapi.py` and `src/contract.rs`.
3. Regenerate any typed bindings; review schema changes against the
   [comparison](../design/evidence/implementation/openapi-diff-1.9.0-to-1.10.0.md).
4. Update `contracts/api-v1.observed.md` with the new commit and blob digests.
5. Run unit, contract and the disposable live suite against the current-candidate server.
6. Declare `supportedApiContract: ">=1.0.0 <2.0.0"` (or the reviewed subset this
   release supports) and the required capabilities in the CLI release metadata.

Do not keep an old pin merely because a numerically lower version appears
authoritative. Do not add an open-ended "accept any lower version" bypass. A
single reviewed transition pin is sufficient.

## Drift policy

`scripts/check-openapi.py` (run by `python3 scripts/do-prechecks.py`) validates the
digest, OpenAPI version, contract version, URL-major marker, bearer scheme,
versioned path namespace, unique operation ids, responses, and the operation set
this client consumes. A refresh must update the vendored bytes and every derived
pin together.

Additive response fields are ignored by the client as required by
[upstream versioning](api-versioning.md). A breaking change requires a new URL
major and is rejected by the client until it implements that major.

## History

- CLI development pin `1.6.2` (`29c6c9b4…` in the previous handoff) was an
  internal pre-release revision.
- `1.7.0` was published as tag `v1.7.0` (a supported public API version, SHA-256
  `2bc46056…`); `1.10.0` is the current MINOR release over it.
- Earlier revisions (`1.0.1`–`1.6.2`) were internal development artifacts and were
  never published as supported public API versions.
