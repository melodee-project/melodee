# OpenAPI contract comparison

From **1.10.0** (`v1.10.0`) to **1.11.0**.

## Result

**23 functional change(s) detected.**

| Item | Previous | New |
|---|---|---|
| Contract version | 1.10.0 | 1.11.0 |
| Artifact SHA-256 | `ca705e1af918d2ac043e58443881469fce0233322c38fb42e70a0f69b973868e` | `5663a58a95b1010947c6a9bd164c2d4843ed68abf953b76beaee6d7ad0b11bfd` |
| Artifact bytes | 811,777 | 838,330 |
| Paths | 236 | 241 |
| Operations | 289 | 295 |
| Administrative operations | 126 | 132 |
| Functional SHA-256 | `c616beafa4e65f363edc26bd746d4240cbf62e5c65e58d03e268c95e3341956d` | `171bf865ab04bd9d0d54f8bcf828a6715e7b3cd9cacf0157084b42899f209038` |

## Expected release-metadata changes

- `info.description`
- `info.version`
- `x-melodee-contract-provenance`

## Functional changes

- added operation GET /api/v1/admin/release-merges
- added operation GET /api/v1/admin/release-merges/{merge_id}
- added operation GET /api/v1/admin/storage/volumes/{volume_id}
- added operation POST /api/v1/admin/releases/{release_id}/feature-repair
- added operation POST /api/v1/admin/releases/{release_id}/merge
- added operation POST /api/v1/admin/releases/{release_id}/merge/preview
- added schema FeatureRepairReport
- added schema ReleaseMergeCounts
- added schema ReleaseMergePreview
- added schema ReleaseMergePreviewRequest
- added schema ReleaseMergeRelease
- added schema ReleaseMergeReportMeta
- added schema ReleaseMergeReportPage
- added schema ReleaseMergeRequest
- added schema ReleaseMergeResult
- added schema ReleaseMergeTrack
- added schema ReleaseMergeTrackSnapshot
- added schema StandaloneReleaseMergeReport
- added schema StorageVolumeDetail
- added schema VolumeInventory
- changed schema ArtistMergeRequest
- changed schema ReleaseDetail
- changed schema ReleaseEditRequest

Machine-readable evidence: [`openapi-diff-1.10.0-to-1.11.0.json`](openapi-diff-1.10.0-to-1.11.0.json).

The previous artifact remains recoverable from Git history at the referenced revision; it is not a supported public API version.
