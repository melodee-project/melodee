# CLI OpenAPI pin coordination

The authoritative native contract is **OpenAPI 3.1, contract `1.7.0`**, URL major
`1`. The contract is a **feature candidate**, not published or
production-qualified. Minor 1.7.0 captures legacy drop artwork during automatic
ingestion, cleans up fully ingested release directories and runs fair bounded
auto-ingest scans. The same unreleased candidate carries the additive
administrative surface ADR-0069–ADR-0074 (migrations 0100–0104), including Track
metadata editing, review-queue bulk deletion, read-only configuration/System
Doctor, missing-artwork reports, native playback presence and Artist merge.
ADR-0071, ADR-0072 and ADR-0073 are **Accepted**; ADR-0069 and ADR-0074 are
Accepted. The policy is in
[ADR-0016](../../design/ADR/0016-ecosystem-versioning.md).

| Item | Value |
|---|---|
| Artifact | `openapi/v1/openapi.json` in `melodee-api` |
| SHA-256 | f7e61d55f9c4efb021c4e68dbed8ccf15d0de97b321698b8505b635c589156e8 |
| Artifact bytes | 799,548 |
| Source development revision | `498505d` |
| Served | `GET /api/v1/openapi.json` |
| Version header | `X-Melodee-API-Version: 1.7.0` |
| ETag | `"openapi-1.7.0"` |
| URL major | `/api/v1` |
| Paths / operations | 234 / 287 (**126 administrative**) |
| Schemas | 363 |
| Comparison | [1.8.0 → 1.0.0 historical diff](../design/evidence/implementation/openapi-diff-1.8.0-to-1.0.0.md) |

The candidate adds nine administrative operations:

1. `POST /api/v1/admin/reviews/bulk-delete` (ADR-0072, Accepted 2026-12-12)
2. `POST /api/v1/admin/artists/{artist_id}/merge/preview` (ADR-0074)
3. `POST /api/v1/admin/artists/{artist_id}/merge` (ADR-0074)
4. `GET /api/v1/admin/artist-merges` (ADR-0074)
5. `GET /api/v1/admin/artist-merges/{merge_id}` (ADR-0074)
6. `GET /api/v1/admin/reports/releases/missing-artwork`
7. `GET /api/v1/admin/reports/artists/missing-artwork`
8. `GET /api/v1/admin/configuration` (ADR-0073, Accepted 2026-12-12)
9. `GET /api/v1/admin/doctor` (ADR-0073, Accepted 2026-12-12)

Earlier additive operations in the same candidate include the Track metadata/tag
write-back routes (ADR-0069), `POST /api/v1/admin/accounts/{account_id}/invitations`
(ADR-0070), plus the previously added `randomTracks` and administrative deletion
operations. Clients that ignore unknown operations need no code change; a client
that wants the new operations must re-vendor the artifact and regenerate its
typed bindings.

The `melodee-cli` owner should vendor this artifact into its
`contracts/openapi/v1/openapi.json`, update its pinned digest and expected
version/ETag, and re-run its contract/live checks. This repository does not modify
`melodee-cli`.

## Transition from development-era pins

The CLI currently pins development-era contracts (`1.6.2` and earlier). Those were
internal pre-release revisions, not supported public API releases. Adopt the
current `1.7.0` candidate (or a preserved historical baseline only when
reproducing that review) explicitly:

1. Vendor the artifact from the source development revision above (or the
   repository-server commit that contains it) with
   `git show <sha>:openapi/v1/openapi.json`.
2. Update `EXPECTED_SHA256`, the expected contract version and the expected
   ETag/header in `scripts/check-openapi.py` and `src/contract.rs`.
3. Regenerate any typed bindings; review schema changes against the
   [comparison](../design/evidence/implementation/openapi-diff-1.8.0-to-1.0.0.md).
4. Update `contracts/api-v1.observed.md` with the new commit and blob digests.
5. Run unit, contract and the disposable live suite against the current-candidate server.
6. Declare `supportedApiContract: ">=1.0.0 <2.0.0"` (or the reviewed subset this
   release supports) and the required capabilities in the CLI release metadata.

Do not keep the old pin because `1.0.0` is numerically lower than `1.8.0`. Do not
add an open-ended "accept any lower version" bypass. A single reviewed transition
pin is sufficient.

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
- The 1.7.0 and 1.8.0 development revisions were never public releases.
- `1.0.0` was the first official baseline; `1.1.0` was its independent-audit
  corrective candidate. `1.7.0` is the current feature candidate and supersedes
  those development-era pins explicitly.
