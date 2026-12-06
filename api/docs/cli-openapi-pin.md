# CLI OpenAPI pin coordination

The authoritative native contract is **OpenAPI 3.1, contract `1.3.0`**, URL major
`1`. It is the additive catalog-detail listener-state feature candidate over the
unpublished 1.2.0 Dynamic Playlist and 1.1.0 corrective candidates; the policy is
in [ADR-0016](../../design/ADR/0016-ecosystem-versioning.md).

| Item | Value |
|---|---|
| Artifact | `openapi/v1/openapi.json` in `melodee-api` |
| SHA-256 | 1b0186ca114606fb89f7a43366b578ca02e692aefaa04e3d5d1a30599bddd6f3 |
| Artifact bytes | 676,521 |
| Source development revision | `ebd40f48a284b895bae50736f33678ecd3b1ff4a` |
| Served | `GET /api/v1/openapi.json` |
| Version header | `X-Melodee-API-Version: 1.3.0` |
| ETag | `"openapi-1.3.0"` |
| URL major | `/api/v1` |
| Paths / operations | 213 / 258 (100 administrative) |
| Comparison | [1.8.0 → 1.0.0](../design/evidence/implementation/openapi-diff-1.8.0-to-1.0.0.md) |

The candidate also publishes `randomTracks` (`GET /api/v1/tracks/random`), an
additive read operation authorized like `autoplayCandidates`; clients that ignore
unknown operations need no code change.

The `melodee-cli` owner should vendor this artifact into its
`contracts/openapi/v1/openapi.json`, update its pinned digest and expected
version/ETag, and re-run its contract/live checks. This repository does not modify
`melodee-cli`.

## Transition from development-era pins

The CLI currently pins development-era contracts (`1.6.2` and earlier). Those were
internal pre-release revisions, not supported public API releases. Adopt `1.1.0`
(or the preserved `1.0.0` baseline when reproducing that review)
explicitly:

1. Vendor the artifact from the source development revision above (or the
   repository-server commit that contains it) with
   `git show <sha>:openapi/v1/openapi.json`.
2. Update `EXPECTED_SHA256`, the expected contract version and the expected
   ETag/header in `scripts/check-openapi.py` and `src/contract.rs`.
3. Regenerate any typed bindings; review schema changes against the
   [comparison](../design/evidence/implementation/openapi-diff-1.8.0-to-1.0.0.md).
4. Update `contracts/api-v1.observed.md` with the new commit and blob digests.
5. Run unit, contract and the disposable live suite against the 1.1.0 server.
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
- `1.0.0` was the first official baseline; `1.1.0` is its independent-audit corrective
  remediation candidate and supersedes those development-era pins explicitly.
