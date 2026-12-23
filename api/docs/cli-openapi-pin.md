# CLI OpenAPI pin coordination

The authoritative native contract is **OpenAPI 3.1, contract `1.18.0`**, URL
major `1`. The contract is the **1.18.0 release baseline**, a MINOR additive
release over the published 1.17.0 contract (ADR-0016): optional local
MusicBrainz PostgreSQL mirror and Release/Artist lookup operations (ADR-0104),
explicit native playback presence, seeded random Track pagination and opt-in
playlist dynamic counts (ADR-0105), unified server log viewer, configurable
pagination defaults, redirected manual artwork URL fetching (ADR-0103), and
streamlined catalog curation authorization (ADR-0102). The preceding 1.17.0
release added purpose-aware artwork discovery and replacement (ADR-0100) and a
configurable per-server maximum artwork source-image size (ADR-0101). The preceding 1.16.0 release added the
shared sidecar metadata engine, offline diagnostics, Release aliases, search
counts and the File Inspector (ADR-0097, ADR-0098, ADR-0099); the preceding
1.15.0 release added opt-in public listener
profiles and self-service profile settings/avatar controls (ADR-0095), public
HTTPS artwork URL fetching (ADR-0096), WebP catalog artwork uploads
(ADR-0049-C04), and server-sorted Release/Artist views with the additive
`hasPrimaryArtwork` field (ADR-0054); 1.14.0 added inbound operator actions
(ADR-0094); 1.13.0 added read-only inbound review diagnostics (ADR-0093); 1.12.0 carried
ingestion, metadata and review-reconciliation improvements with a metadata-only
contract change (ADR-0089, ADR-0090, ADR-0091); 1.11.0 added Release merge,
featured-artist repair and storage volume detail. The policy is in
[ADR-0016](../../design/ADR/0016-ecosystem-versioning.md).

| Item | Value |
|---|---|
| Artifact | `openapi/v1/openapi.json` in `melodee-api` |
| SHA-256 | 46cd07dcd63431fba34b412c2fdc867dfb03f42d928f3538e9607839cb936fe3 |
| Artifact bytes | 1,032,807 |
| Source development revision | `3456267` |
| Served | `GET /api/v1/openapi.json` |
| Version header | `X-Melodee-API-Version: 1.18.0` |
| ETag | `"openapi-1.18.0"` |
| URL major | `/api/v1` |
| Paths / operations | 274 / 336 (**165 administrative**), 458 schemas |
| Schemas | 458 |
| Comparison | [1.17.0 → 1.18.0 diff](../design/evidence/implementation/openapi-diff-1.17.0-to-1.18.0.md) — additive: 8 added operations, 14 added schemas, additive fields/parameters |

The 1.11.0 release added six administrative operations and no breaking change:

1. `GET /api/v1/admin/release-merges` (ADR-0086)
2. `GET /api/v1/admin/release-merges/{merge_id}` (ADR-0086)
3. `POST /api/v1/admin/releases/{release_id}/merge/preview` (ADR-0086)
4. `POST /api/v1/admin/releases/{release_id}/merge` (ADR-0086)
5. `POST /api/v1/admin/releases/{release_id}/feature-repair` (ADR-0087)
6. `GET /api/v1/admin/storage/volumes/{volume_id}` (storage volume detail)

`ArtistMergeRequest.reason` is now optional and `ReleaseEditRequest.kind` is an
optional field; existing operations, fields and clients are unchanged.

Clients that ignore unknown operations need no code change; a client that wants
the new operations must re-vendor the artifact and regenerate its typed bindings.
The 1.17.0 release adds nineteen administrative operations and thirty-five
schemas for artwork searches, provider status, identity evidence, purpose locks,
restores and exclusions, plus the optional `maxArtworkBytes` capabilities field
and additive artwork-owner fields; existing operations, fields and clients are
unchanged. A client that pins the digest must re-vendor and regenerate its typed
bindings. Matching, review selection, lock/restore and exclusion mutations require
the corresponding administrative capability; review-only alternatives remain
worker-driven and require explicit operator selection.

The `melodee-cli` owner should vendor this artifact into its
`contracts/openapi/v1/openapi.json`, update its pinned digest and expected
version/ETag, and re-run its contract/live checks. This repository does not modify
`melodee-cli`.

## Transition from development-era pins

A CLI pinned to a development-era contract (`1.6.2` and earlier) or to a prior
release must adopt the current `1.18.0` contract explicitly:

1. Vendor the artifact from the source development revision above (or the
   repository-server commit that contains it) with
   `git show <sha>:openapi/v1/openapi.json`.
2. Update `EXPECTED_SHA256`, the expected contract version and the expected
   ETag/header in `scripts/check-openapi.py` and `src/contract.rs`.
3. Regenerate any typed bindings; review schema changes against the
   [comparison](../design/evidence/implementation/openapi-diff-1.16.0-to-1.17.0.md).
4. Update `contracts/api-v1.observed.md` with the new commit and blob digests.
5. Run unit, contract and the disposable live suite against the current release server.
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
  `2bc46056…`); `1.8.0` through `1.11.0` are the published MINOR releases over it,
  `1.11.1` is the published PATCH release over 1.11.0, `1.12.0` is the
  published MINOR release over 1.11.1, `1.13.0` is the published MINOR release
  over 1.12.0, `1.14.0` is the published MINOR release over 1.13.0, `1.15.0` is
  the published MINOR release over 1.14.0, `1.16.0` is the published MINOR
  release over 1.15.0, `1.17.0` is the published MINOR release over 1.16.0, and
  `1.18.0` is the current published MINOR release over 1.17.0.
- Earlier revisions (`1.0.1`–`1.6.2`) were internal development artifacts and were
  never published as supported public API versions.
