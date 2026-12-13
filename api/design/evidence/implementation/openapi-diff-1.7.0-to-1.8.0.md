# OpenAPI contract comparison

From **1.7.0** (`v1.7.0`) to **1.8.0**.

## Result

**53 functional change(s) detected.**

| Item | Previous | New |
|---|---|---|
| Contract version | 1.7.0 | 1.8.0 |
| Artifact SHA-256 | `2bc46056b785dcd8d1a5656ce49aae52fe4d991deb065c5ea2a759a2235c635c` | `37c0a8dcec2cfc7dbd627d0360a29a86a63b3f08b0f269b79618ee9a0932bac7` |
| Artifact bytes | 741,898 | 799,075 |
| Paths | 222 | 234 |
| Operations | 275 | 287 |
| Administrative operations | 114 | 126 |
| Functional SHA-256 | `37c98d75feed580e5f78384518c117edd7f1efdcd03c6f78084f0691063c733e` | `d6a6f61a6b73f3fce3d1ac056b343ebc9409e38c69af3048661421076cd72d9f` |

## Expected release-metadata changes

- `info.description`
- `info.version`
- `x-melodee-contract-provenance`
- `x-melodee-contract-status`

## Functional changes

- added operation GET /api/v1/admin/artist-merges
- added operation GET /api/v1/admin/artist-merges/{merge_id}
- added operation GET /api/v1/admin/configuration
- added operation GET /api/v1/admin/doctor
- added operation GET /api/v1/admin/reports/artists/missing-artwork
- added operation GET /api/v1/admin/reports/releases/missing-artwork
- added operation GET /api/v1/admin/tracks/{track_id}/tags
- added operation POST /api/v1/admin/accounts/{account_id}/invitations
- added operation POST /api/v1/admin/artists/{artist_id}/merge
- added operation POST /api/v1/admin/artists/{artist_id}/merge/preview
- added operation POST /api/v1/admin/reviews/bulk-delete
- added operation POST /api/v1/admin/tracks/{track_id}/tags/write
- changed operation GET /api/v1/admin/reviews
- changed operation POST /api/v1/admin/reviews/{review_id}/resolve
- added schema AdminInvitationReissueRequest
- added schema ArtistMergeArtist
- added schema ArtistMergeCounts
- added schema ArtistMergeMapping
- added schema ArtistMergePreview
- added schema ArtistMergePreviewRequest
- added schema ArtistMergeRelease
- added schema ArtistMergeReport
- added schema ArtistMergeReportMeta
- added schema ArtistMergeReportPage
- added schema ArtistMergeRequest
- added schema ArtistMergeSuggestion
- added schema ConfigurationReport
- added schema ConfigurationSection
- added schema ConfigurationValue
- added schema DoctorCheck
- added schema DoctorReport
- added schema MissingArtistArtworkItem
- added schema MissingReleaseArtworkItem
- added schema ReleaseMergeReport
- added schema ReportMissingArtistArtwork
- added schema ReportMissingReleaseArtwork
- added schema ReviewBulkDeleteRequest
- added schema ReviewBulkDeleteResult
- added schema ReviewReasonCount
- added schema TagAsset
- added schema TagProjection
- added schema TrackMembershipEditRequest
- added schema TrackReleaseEditRequest
- added schema TrackTagWriteRequest
- added schema TrackTagWriteResult
- added schema TrackTags
- changed schema EditResult
- changed schema ReportCatalog
- changed schema Review
- changed schema ReviewPage
- changed schema TrackDetail
- changed schema TrackEditRequest
- changed schema TrackMembershipRef

Machine-readable evidence: [`openapi-diff-1.7.0-to-1.8.0.json`](openapi-diff-1.7.0-to-1.8.0.json).

The previous artifact remains recoverable from Git history at the referenced revision; it is not a supported public API version.
