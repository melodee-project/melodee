# CLI OpenAPI pin coordination

The authoritative native contract is **OpenAPI 3.1, contract `1.14.0`**, URL major
`1`. The contract is the **1.14.0 release baseline**, a MINOR additive release over the
published 1.13.0 contract (ADR-0016): one new inbound operator action operation
with two schemas and additive diagnostic fields (ADR-0094). The working
candidate also adds the public listener profile surface and self-service profile
settings (ADR-0095). The preceding 1.13.0 release added read-only inbound review
diagnostics (ADR-0093); 1.12.0 carried
ingestion, metadata and review-reconciliation improvements with a metadata-only
contract change (ADR-0089, ADR-0090, ADR-0091); 1.11.0 added Release merge,
featured-artist repair and storage volume detail. The policy is in
[ADR-0016](../../design/ADR/0016-ecosystem-versioning.md).

| Item | Value |
|---|---|
| Artifact | `openapi/v1/openapi.json` in `melodee-api` |
| SHA-256 | 84131665de3ad37b7318576c7bd0d636d05e271b0f43b66669f2d9a0a9c5e9b2 |
| Artifact bytes | 886,723 |
| Source development revision | `767c02c` |
| Served | `GET /api/v1/openapi.json` |
| Version header | `X-Melodee-API-Version: 1.14.0` |
| ETag | `"openapi-1.14.0"` |
| URL major | `/api/v1` |
| Paths / operations | 246 / 303 (**134 administrative**) |
| Schemas | 395 |
| Comparison | [1.13.0 → 1.14.0 diff](../design/evidence/implementation/openapi-diff-1.13.0-to-1.14.0.md) — additive: 1 added operation, 2 added schemas, 2 extended schemas |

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
The 1.14.0 release adds `POST /api/v1/admin/storage/inbound/actions`, two
action schemas and additive inbound diagnostic fields; existing operations,
fields and clients are unchanged. The working candidate also adds the public
listener profile operations and schemas (ADR-0095). A client that pins the digest
must re-vendor and regenerate its typed bindings. The inbound action requires
both `admin_storage` and `admin_catalog`.

The `melodee-cli` owner should vendor this artifact into its
`contracts/openapi/v1/openapi.json`, update its pinned digest and expected
version/ETag, and re-run its contract/live checks. This repository does not modify
`melodee-cli`.

## Transition from development-era pins

A CLI pinned to a development-era contract (`1.6.2` and earlier) or to a prior
release must adopt the current `1.14.0` contract explicitly:

1. Vendor the artifact from the source development revision above (or the
   repository-server commit that contains it) with
   `git show <sha>:openapi/v1/openapi.json`.
2. Update `EXPECTED_SHA256`, the expected contract version and the expected
   ETag/header in `scripts/check-openapi.py` and `src/contract.rs`.
3. Regenerate any typed bindings; review schema changes against the
   [comparison](../design/evidence/implementation/openapi-diff-1.13.0-to-1.14.0.md).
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
  published MINOR release over 1.11.1, and `1.14.0` is the current published MINOR
  release over 1.12.0.
- Earlier revisions (`1.0.1`–`1.6.2`) were internal development artifacts and were
  never published as supported public API versions.
