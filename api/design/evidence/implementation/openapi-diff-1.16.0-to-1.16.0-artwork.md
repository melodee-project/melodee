# OpenAPI contract comparison

From **1.16.0** (`v1.16.0`) to **1.16.0**.

## Result

**54 functional change(s) detected.**

| Item | Previous | New |
|---|---|---|
| Contract version | 1.16.0 | 1.16.0 |
| Artifact SHA-256 | `a22bf649e500dc61e2d010eae4fb0c80bc4d04a8d686d3501de6f89c39144360` | `714d994d7de3b82e5a28aceaf86c6745cc1e0b175c46a3d42c2d7f701a4f5cb6` |
| Artifact bytes | 911,768 | 996,578 |
| Paths | 250 | 267 |
| Operations | 309 | 328 |
| Administrative operations | 140 | 159 |
| Functional SHA-256 | `55bf4b81e81055932490c45bf5b2f08a5c85a19290f2dfa973bbf3d8def9782d` | `ec6424b882da22f9d160de9833763919fd80f8bdec7118ed34d01cfa25b1917b` |

## Expected release-metadata changes

- `info.description`
- `x-melodee-contract-provenance`
- `x-melodee-contract-status`

## Functional changes

- added operation DELETE /api/v1/admin/artworks/{owner_kind}/{owner_id}/exclusions/{exclusion_id}
- added operation DELETE /api/v1/admin/artworks/{owner_kind}/{owner_id}/lock
- added operation GET /api/v1/admin/artists/{artist_id}/artwork-summary
- added operation GET /api/v1/admin/artwork-alternatives/{candidate_id}/preview
- added operation GET /api/v1/admin/artwork-alternatives/{request_id}
- added operation GET /api/v1/admin/artwork-providers
- added operation GET /api/v1/admin/artwork-searches
- added operation GET /api/v1/admin/artwork-searches/nightly-preview
- added operation GET /api/v1/admin/artwork-searches/{search_id}
- added operation GET /api/v1/admin/artworks/{owner_kind}/{owner_id}/exclusions
- added operation GET /api/v1/admin/artworks/{owner_kind}/{owner_id}/identity
- added operation POST /api/v1/admin/artwork-alternatives
- added operation POST /api/v1/admin/artwork-alternatives/{candidate_id}/select
- added operation POST /api/v1/admin/artwork-searches
- added operation POST /api/v1/admin/artwork-searches/nightly-run
- added operation POST /api/v1/admin/artwork-searches/preview
- added operation POST /api/v1/admin/artwork-searches/{search_id}/cancel
- added operation POST /api/v1/admin/artworks/{owner_kind}/{owner_id}/lock
- added operation POST /api/v1/admin/artworks/{owner_kind}/{owner_id}/restore
- changed operation GET /api/v1/admin/artworks
- changed operation GET /api/v1/artists/{artist_id}
- added schema ArtistArtworkSummary
- added schema ArtworkAlternative
- added schema ArtworkAlternativeRequest
- added schema ArtworkAlternativeSelectRequest
- added schema ArtworkAlternativeSelected
- added schema ArtworkAlternativesRequest
- added schema ArtworkAlternativesResponse
- added schema ArtworkExclusion
- added schema ArtworkExclusionList
- added schema ArtworkExclusionRevoked
- added schema ArtworkIdentityResolution
- added schema ArtworkIdentityState
- added schema ArtworkLockRequest
- added schema ArtworkLockResult
- added schema ArtworkNightlyPreview
- added schema ArtworkNightlyRun
- added schema ArtworkProviders
- added schema ArtworkPurpose
- added schema ArtworkRestoreRequest
- added schema ArtworkRestoreResult
- added schema ArtworkSearchBatch
- added schema ArtworkSearchDetail
- added schema ArtworkSearchList
- added schema ArtworkSearchPreview
- added schema ArtworkSearchPreviewRequest
- added schema ArtworkSearchRequest
- added schema ArtworkSearchTarget
- added schema ArtworkSearchTargetInput
- added schema OwnerArtworkProvenance
- added schema ProviderOrderEntry
- added schema ProviderPurposeOrder
- added schema ProviderStatus
- changed schema OwnerArtwork

Machine-readable evidence: [`openapi-diff-1.16.0-to-1.16.0-artwork.json`](openapi-diff-1.16.0-to-1.16.0-artwork.json).

The previous artifact remains recoverable from Git history at the referenced revision; it is not a supported public API version.
