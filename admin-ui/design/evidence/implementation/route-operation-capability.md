# Route → operation → capability matrix

Generated from the pinned OpenAPI 1.17.0 artifact (`908fdb6dfbfa3e45803c964ee35cf0d707a87450177a7d11e895c040303b0ad6`, consolidated content origin).

Capability and automation-scope columns are derived from the committed
`melodee-api` `src/http/api` routing prefixes and `required_automation_scope`.
The admin UI authenticates with the API-owned browser cookie and cannot use
automation scopes; these columns document the backend boundary and are not
credentials the UI holds. The principal read establishes presentation authority;
the server still enforces every request and a 403 is the enforcement result.

| Screen | Route | Scope | Capability | Operation | Method | Path | Success body documented |
|---|---|---|---|---|---|---|---|
| overview | `/` | Core | session | `healthz` | GET | `/healthz` | yes |
| overview | `/` | Core | session | `getCapabilities` | GET | `/api/v1/capabilities` | yes |
| overview | `/` | Core | admin_reports | `adminReportCatalog` | GET | `/api/v1/admin/reports/catalog` | yes |
| overview | `/` | Core | admin_reports | `adminReportJobs` | GET | `/api/v1/admin/reports/jobs` | yes |
| overview | `/` | Core | admin_reports | `adminReportStorage` | GET | `/api/v1/admin/reports/storage` | yes |
| overview | `/` | Core | admin_reports | `adminReportQuality` | GET | `/api/v1/admin/reports/quality` | yes |
| overview | `/` | Core | admin_reports | `adminReportIngestion` | GET | `/api/v1/admin/reports/ingestion` | yes |
| overview | `/` | Core | admin_jobs | `adminListJobs` | GET | `/api/v1/admin/jobs` | yes |
| overview | `/` | Core | admin_jobs | `adminListNotifications` | GET | `/api/v1/admin/notifications` | yes |
| overview | `/` | Core | admin_providers | `adminListProviderCircuits` | GET | `/api/v1/admin/providers/circuits` | yes |
| search | `/search?q=tidal+forms` | Core | session | `search` | GET | `/api/v1/search` | yes |
| search | `/search?q=tidal+forms` | Core | session | `getTrack` | GET | `/api/v1/tracks/{track_id}` | yes |
| search | `/search?q=tidal+forms` | Core | session | `getRelease` | GET | `/api/v1/releases/{release_id}` | yes |
| tracks | `/library/tracks` | Core | session | `listTracks` | GET | `/api/v1/tracks` | yes |
| tracks | `/library/tracks` | Core | session | `search` | GET | `/api/v1/search` | yes |
| tracks | `/library/tracks` | Core | session | `getTrack` | GET | `/api/v1/tracks/{track_id}` | yes |
| tracks | `/library/tracks` | Core | admin_reports | `adminReportCatalog` | GET | `/api/v1/admin/reports/catalog` | yes |
| track-detail | `/library/tracks/:trackId` | Core | session | `getTrack` | GET | `/api/v1/tracks/{track_id}` | yes |
| track-detail | `/library/tracks/:trackId` | Core | admin_storage | `adminListStorageAssets` | GET | `/api/v1/admin/storage/assets` | yes |
| track-detail | `/library/tracks/:trackId` | Core | admin_catalog | `adminTrackQuality` | GET | `/api/v1/admin/tracks/{track_id}/quality` | yes |
| track-detail | `/library/tracks/:trackId` | Core | admin_catalog | `adminTrackLocks` | GET | `/api/v1/admin/tracks/{track_id}/locks` | yes |
| track-detail | `/library/tracks/:trackId` | Core | admin_catalog | `adminSetPreferredAsset` | POST | `/api/v1/admin/tracks/{track_id}/preferred` | **no** |
| track-detail | `/library/tracks/:trackId` | Core | admin_catalog | `setTrackGenres` | PUT | `/api/v1/admin/tracks/{track_id}/genres` | yes |
| track-detail | `/library/tracks/:trackId` | Core | admin_catalog | `adminMergeTrack` | POST | `/api/v1/admin/tracks/{track_id}/merge` | yes |
| track-detail | `/library/tracks/:trackId` | Core | session | `listGenres` | GET | `/api/v1/genres` | yes |
| track-detail | `/library/tracks/:trackId` | Core | admin_catalog | `adminUpdateTrack` | PUT | `/api/v1/admin/tracks/{track_id}` | yes |
| track-detail | `/library/tracks/:trackId` | Core | admin_catalog | `adminTrackTags` | GET | `/api/v1/admin/tracks/{track_id}/tags` | yes |
| track-detail | `/library/tracks/:trackId` | Core | admin_catalog | `adminWriteTrackTags` | POST | `/api/v1/admin/tracks/{track_id}/tags/write` | yes |
| track-detail | `/library/tracks/:trackId` | Core | admin_catalog | `adminReplaceTrackCredits` | PUT | `/api/v1/admin/tracks/{track_id}/credits` | yes |
| track-detail | `/library/tracks/:trackId` | Core | admin_catalog | `deleteAdminTrack` | DELETE | `/api/v1/admin/tracks/{track_id}` | yes |
| artists | `/library/artists` | Core | session | `listArtists` | GET | `/api/v1/artists` | yes |
| artists | `/library/artists` | Core | session | `search` | GET | `/api/v1/search` | yes |
| artists | `/library/artists` | Core | admin_catalog | `adminArtistLocks` | GET | `/api/v1/admin/artists/{artist_id}/locks` | yes |
| artists | `/library/artists` | Core | admin_catalog | `adminCreateArtistAlias` | POST | `/api/v1/admin/artists/{artist_id}/aliases` | **no** |
| artists | `/library/artists` | Core | admin_reports | `adminReportCatalog` | GET | `/api/v1/admin/reports/catalog` | yes |
| artist-detail | `/library/artists/:artistId` | Core | session | `listArtists` | GET | `/api/v1/artists` | yes |
| artist-detail | `/library/artists/:artistId` | Core | session | `search` | GET | `/api/v1/search` | yes |
| artist-detail | `/library/artists/:artistId` | Core | admin_catalog | `adminArtistLocks` | GET | `/api/v1/admin/artists/{artist_id}/locks` | yes |
| artist-detail | `/library/artists/:artistId` | Core | admin_catalog | `adminSetArtistLock` | PUT | `/api/v1/admin/artists/{artist_id}/locks/{field}` | **no** |
| artist-detail | `/library/artists/:artistId` | Core | admin_catalog | `adminReleaseArtistLock` | DELETE | `/api/v1/admin/artists/{artist_id}/locks/{field}` | **no** |
| artist-detail | `/library/artists/:artistId` | Core | admin_catalog | `adminCreateArtistAlias` | POST | `/api/v1/admin/artists/{artist_id}/aliases` | **no** |
| artist-detail | `/library/artists/:artistId` | Core | admin_catalog | `adminRecordMatchDecision` | POST | `/api/v1/admin/match-decisions` | yes |
| artist-detail | `/library/artists/:artistId` | Core | session | `getArtist` | GET | `/api/v1/artists/{artist_id}` | yes |
| artist-detail | `/library/artists/:artistId` | Core | admin_catalog | `adminUpdateArtist` | PUT | `/api/v1/admin/artists/{artist_id}` | yes |
| artist-detail | `/library/artists/:artistId` | Core | admin_catalog | `deleteAdminArtist` | DELETE | `/api/v1/admin/artists/{artist_id}` | yes |
| artist-detail | `/library/artists/:artistId` | Core | admin_catalog | `adminListArtistRelationships` | GET | `/api/v1/admin/artists/{artist_id}/relationships` | yes |
| artist-detail | `/library/artists/:artistId` | Core | admin_catalog | `adminCreateArtistRelationship` | POST | `/api/v1/admin/artists/{artist_id}/relationships` | yes |
| artist-detail | `/library/artists/:artistId` | Core | admin_catalog | `adminUpdateArtistRelationship` | PATCH | `/api/v1/admin/artist-relationships/{relationship_id}` | yes |
| artist-detail | `/library/artists/:artistId` | Core | admin_catalog | `adminDeleteArtistRelationship` | DELETE | `/api/v1/admin/artist-relationships/{relationship_id}` | **no** |
| artist-detail | `/library/artists/:artistId` | Core | admin_catalog | `adminArtistArtworkSummary` | GET | `/api/v1/admin/artists/{artist_id}/artwork-summary` | yes |
| artist-detail | `/library/artists/:artistId` | Core | admin_catalog | `adminPreviewArtworkSearch` | POST | `/api/v1/admin/artwork-searches/preview` | yes |
| artist-detail | `/library/artists/:artistId` | Core | admin_catalog | `adminSubmitArtworkSearch` | POST | `/api/v1/admin/artwork-searches` | yes |
| artist-detail | `/library/artists/:artistId` | Core | admin_catalog | `adminGetArtworkSearch` | GET | `/api/v1/admin/artwork-searches/{search_id}` | yes |
| artist-detail | `/library/artists/:artistId` | Core | admin_catalog | `adminListOwnerArtworks` | GET | `/api/v1/admin/artworks` | yes |
| artist-detail | `/library/artists/:artistId` | Core | admin_catalog | `adminGetOwnerArtwork` | GET | `/api/v1/admin/artworks/{artwork_id}` | yes |
| artist-detail | `/library/artists/:artistId` | Core | admin_catalog | `adminRestoreArtwork` | POST | `/api/v1/admin/artworks/{owner_kind}/{owner_id}/restore` | yes |
| artist-detail | `/library/artists/:artistId` | Core | admin_catalog | `adminListArtworkExclusions` | GET | `/api/v1/admin/artworks/{owner_kind}/{owner_id}/exclusions` | yes |
| artist-detail | `/library/artists/:artistId` | Core | admin_catalog | `adminRevokeArtworkExclusion` | DELETE | `/api/v1/admin/artworks/{owner_kind}/{owner_id}/exclusions/{exclusion_id}` | yes |
| artist-detail | `/library/artists/:artistId` | Core | admin_catalog | `adminSearchArtworkAlternatives` | POST | `/api/v1/admin/artwork-alternatives` | yes |
| artist-detail | `/library/artists/:artistId` | Core | admin_catalog | `adminPreviewArtworkAlternative` | GET | `/api/v1/admin/artwork-alternatives/{candidate_id}/preview` | yes |
| artist-detail | `/library/artists/:artistId` | Core | admin_catalog | `adminSelectArtworkAlternative` | POST | `/api/v1/admin/artwork-alternatives/{candidate_id}/select` | yes |
| artist-detail | `/library/artists/:artistId` | Core | admin_catalog | `adminGetArtworkIdentity` | GET | `/api/v1/admin/artworks/{owner_kind}/{owner_id}/identity` | yes |
| artist-detail | `/library/artists/:artistId` | Core | admin_catalog | `adminGetArtworkAlternativeRequest` | GET | `/api/v1/admin/artwork-alternatives/{request_id}` | yes |
| artist-merge | `/library/artists/:artistId` | Core | session | `getArtist` | GET | `/api/v1/artists/{artist_id}` | yes |
| artist-merge | `/library/artists/:artistId` | Core | session | `search` | GET | `/api/v1/search` | yes |
| artist-merge | `/library/artists/:artistId` | Core | admin_catalog | `adminPreviewArtistMerge` | POST | `/api/v1/admin/artists/{artist_id}/merge/preview` | yes |
| artist-merge | `/library/artists/:artistId` | Core | admin_catalog | `adminMergeArtist` | POST | `/api/v1/admin/artists/{artist_id}/merge` | yes |
| artist-merges | `/library/artist-merges` | Core | admin_catalog | `adminListArtistMerges` | GET | `/api/v1/admin/artist-merges` | yes |
| artist-merges | `/library/artist-merges` | Core | admin_catalog | `adminGetArtistMerge` | GET | `/api/v1/admin/artist-merges/{merge_id}` | yes |
| releases | `/library/releases` | Core | session | `listReleases` | GET | `/api/v1/releases` | yes |
| releases | `/library/releases` | Core | session | `search` | GET | `/api/v1/search` | yes |
| releases | `/library/releases` | Core | session | `getRelease` | GET | `/api/v1/releases/{release_id}` | yes |
| releases | `/library/releases` | Core | admin_reports | `adminReportCatalog` | GET | `/api/v1/admin/reports/catalog` | yes |
| release-detail | `/library/releases/:releaseId` | Core | session | `getRelease` | GET | `/api/v1/releases/{release_id}` | yes |
| release-detail | `/library/releases/:releaseId` | Core | admin_catalog | `adminSetReleaseClassification` | PUT | `/api/v1/admin/releases/{release_id}/classification` | yes |
| release-detail | `/library/releases/:releaseId` | Core | admin_catalog | `adminReleaseLocks` | GET | `/api/v1/admin/releases/{release_id}/locks` | yes |
| release-detail | `/library/releases/:releaseId` | Core | admin_catalog | `adminSetReleaseLock` | PUT | `/api/v1/admin/releases/{release_id}/locks/{field}` | **no** |
| release-detail | `/library/releases/:releaseId` | Core | admin_catalog | `adminReleaseReleaseLock` | DELETE | `/api/v1/admin/releases/{release_id}/locks/{field}` | **no** |
| release-detail | `/library/releases/:releaseId` | Core | admin_catalog | `adminUploadArtwork` | POST | `/api/v1/admin/artworks/{owner_kind}/{owner_id}` | yes |
| release-detail | `/library/releases/:releaseId` | Core | admin_catalog | `adminPreviewArtworkSearch` | POST | `/api/v1/admin/artwork-searches/preview` | yes |
| release-detail | `/library/releases/:releaseId` | Core | admin_catalog | `adminSubmitArtworkSearch` | POST | `/api/v1/admin/artwork-searches` | yes |
| release-detail | `/library/releases/:releaseId` | Core | admin_catalog | `adminGetArtworkSearch` | GET | `/api/v1/admin/artwork-searches/{search_id}` | yes |
| release-detail | `/library/releases/:releaseId` | Core | admin_catalog | `adminListOwnerArtworks` | GET | `/api/v1/admin/artworks` | yes |
| release-detail | `/library/releases/:releaseId` | Core | admin_catalog | `adminGetOwnerArtwork` | GET | `/api/v1/admin/artworks/{artwork_id}` | yes |
| release-detail | `/library/releases/:releaseId` | Core | admin_catalog | `adminRestoreArtwork` | POST | `/api/v1/admin/artworks/{owner_kind}/{owner_id}/restore` | yes |
| release-detail | `/library/releases/:releaseId` | Core | admin_catalog | `adminListArtworkExclusions` | GET | `/api/v1/admin/artworks/{owner_kind}/{owner_id}/exclusions` | yes |
| release-detail | `/library/releases/:releaseId` | Core | admin_catalog | `adminRevokeArtworkExclusion` | DELETE | `/api/v1/admin/artworks/{owner_kind}/{owner_id}/exclusions/{exclusion_id}` | yes |
| release-detail | `/library/releases/:releaseId` | Core | admin_catalog | `adminSearchArtworkAlternatives` | POST | `/api/v1/admin/artwork-alternatives` | yes |
| release-detail | `/library/releases/:releaseId` | Core | admin_catalog | `adminPreviewArtworkAlternative` | GET | `/api/v1/admin/artwork-alternatives/{candidate_id}/preview` | yes |
| release-detail | `/library/releases/:releaseId` | Core | admin_catalog | `adminSelectArtworkAlternative` | POST | `/api/v1/admin/artwork-alternatives/{candidate_id}/select` | yes |
| release-detail | `/library/releases/:releaseId` | Core | admin_catalog | `adminGetArtworkIdentity` | GET | `/api/v1/admin/artworks/{owner_kind}/{owner_id}/identity` | yes |
| release-detail | `/library/releases/:releaseId` | Core | admin_catalog | `adminGetArtworkAlternativeRequest` | GET | `/api/v1/admin/artwork-alternatives/{request_id}` | yes |
| virtual-releases | `/library/releases/virtual` | Core / limited | session | `listReleases` | GET | `/api/v1/releases` | yes |
| virtual-releases | `/library/releases/virtual` | Core / limited | session | `getRelease` | GET | `/api/v1/releases/{release_id}` | yes |
| virtual-releases | `/library/releases/virtual` | Core / limited | session | `search` | GET | `/api/v1/search` | yes |
| reviews | `/corrections/reviews` | Core | admin_catalog | `adminListReviews` | GET | `/api/v1/admin/reviews` | yes |
| reviews | `/corrections/reviews` | Core | admin_catalog | `adminGetReview` | GET | `/api/v1/admin/reviews/{review_id}` | yes |
| reviews | `/corrections/reviews` | Core | admin_reports | `adminReportQuality` | GET | `/api/v1/admin/reports/quality` | yes |
| reviews | `/corrections/reviews` | Core | admin_catalog | `adminBulkDeleteReviews` | POST | `/api/v1/admin/reviews/bulk-delete` | yes |
| review-detail | `/corrections/reviews/:reviewId` | Core | admin_catalog | `adminGetReview` | GET | `/api/v1/admin/reviews/{review_id}` | yes |
| review-detail | `/corrections/reviews/:reviewId` | Core | admin_catalog | `adminRecordMatchDecision` | POST | `/api/v1/admin/match-decisions` | yes |
| review-detail | `/corrections/reviews/:reviewId` | Core | admin_catalog | `adminResolveReview` | POST | `/api/v1/admin/reviews/{review_id}/resolve` | **no** |
| review-detail | `/corrections/reviews/:reviewId` | Core | admin_catalog | `adminTrackLocks` | GET | `/api/v1/admin/tracks/{track_id}/locks` | yes |
| metadata-locks | `/corrections/locks/:entityKind/:entityId` | Core | admin_catalog | `adminTrackLocks` | GET | `/api/v1/admin/tracks/{track_id}/locks` | yes |
| metadata-locks | `/corrections/locks/:entityKind/:entityId` | Core | admin_catalog | `adminSetTrackLock` | PUT | `/api/v1/admin/tracks/{track_id}/locks/{field}` | yes |
| metadata-locks | `/corrections/locks/:entityKind/:entityId` | Core | admin_catalog | `adminReleaseTrackLock` | DELETE | `/api/v1/admin/tracks/{track_id}/locks/{field}` | **no** |
| metadata-locks | `/corrections/locks/:entityKind/:entityId` | Core | admin_catalog | `adminLockTrackAsset` | PUT | `/api/v1/admin/tracks/{track_id}/asset-lock` | **no** |
| metadata-locks | `/corrections/locks/:entityKind/:entityId` | Core | admin_catalog | `adminReleaseTrackAsset` | DELETE | `/api/v1/admin/tracks/{track_id}/asset-lock` | **no** |
| metadata-locks | `/corrections/locks/:entityKind/:entityId` | Core | admin_catalog | `adminReleaseLocks` | GET | `/api/v1/admin/releases/{release_id}/locks` | yes |
| metadata-locks | `/corrections/locks/:entityKind/:entityId` | Core | admin_catalog | `adminSetReleaseLock` | PUT | `/api/v1/admin/releases/{release_id}/locks/{field}` | **no** |
| metadata-locks | `/corrections/locks/:entityKind/:entityId` | Core | admin_catalog | `adminReleaseReleaseLock` | DELETE | `/api/v1/admin/releases/{release_id}/locks/{field}` | **no** |
| metadata-locks | `/corrections/locks/:entityKind/:entityId` | Core | admin_catalog | `adminArtistLocks` | GET | `/api/v1/admin/artists/{artist_id}/locks` | yes |
| metadata-locks | `/corrections/locks/:entityKind/:entityId` | Core | admin_catalog | `adminSetArtistLock` | PUT | `/api/v1/admin/artists/{artist_id}/locks/{field}` | **no** |
| metadata-locks | `/corrections/locks/:entityKind/:entityId` | Core | admin_catalog | `adminReleaseArtistLock` | DELETE | `/api/v1/admin/artists/{artist_id}/locks/{field}` | **no** |
| merge-track | `/corrections/merge?source=:trackId` | Core | admin_catalog | `adminGetReview` | GET | `/api/v1/admin/reviews/{review_id}` | yes |
| merge-track | `/corrections/merge?source=:trackId` | Core | session | `getTrack` | GET | `/api/v1/tracks/{track_id}` | yes |
| merge-track | `/corrections/merge?source=:trackId` | Core | admin_catalog | `adminMergeTrack` | POST | `/api/v1/admin/tracks/{track_id}/merge` | yes |
| split-merge | `/corrections/split?mergeId=:mergeId` | Core | admin_catalog | `adminSplitMerge` | POST | `/api/v1/admin/merges/{merge_id}/split` | **no** |
| split-merge | `/corrections/split?mergeId=:mergeId` | Core | admin_catalog | `adminExportCorrections` | GET | `/api/v1/admin/corrections/export` | yes |
| split-merge | `/corrections/split?mergeId=:mergeId` | Core | admin_catalog | `adminListMerges` | GET | `/api/v1/admin/merges` | yes |
| split-merge | `/corrections/split?mergeId=:mergeId` | Core | admin_catalog | `adminGetMerge` | GET | `/api/v1/admin/merges/{merge_id}` | yes |
| track-quality | `/library/tracks/:trackId/quality` | Core | admin_catalog | `adminTrackQuality` | GET | `/api/v1/admin/tracks/{track_id}/quality` | yes |
| track-quality | `/library/tracks/:trackId/quality` | Core | admin_catalog | `adminReassessQuality` | POST | `/api/v1/admin/quality/reassess` | yes |
| track-quality | `/library/tracks/:trackId/quality` | Core | admin_catalog | `adminQualityCalibration` | GET | `/api/v1/admin/quality/calibration` | **no** |
| track-quality | `/library/tracks/:trackId/quality` | Core | session | `getTrack` | GET | `/api/v1/tracks/{track_id}` | yes |
| correction-transfer | `/corrections/transfer` | Core | admin_catalog | `adminExportCorrections` | GET | `/api/v1/admin/corrections/export` | yes |
| correction-transfer | `/corrections/transfer` | Core | admin_catalog | `adminImportCorrections` | POST | `/api/v1/admin/corrections/import` | yes |
| inbound | `/ingest/inbound` | Core | admin_storage | `adminBrowseInbound` | GET | `/api/v1/admin/storage/inbound` | yes |
| inbound | `/ingest/inbound` | Core | admin_storage | `adminListStorageVolumes` | GET | `/api/v1/admin/storage/volumes` | yes |
| inbound | `/ingest/inbound` | Core | admin_jobs | `enqueueIngest` | POST | `/api/v1/admin/jobs/ingest` | yes |
| jobs | `/operations/jobs` | Core | admin_jobs | `adminListJobs` | GET | `/api/v1/admin/jobs` | yes |
| jobs | `/operations/jobs` | Core | admin_jobs | `adminGetJob` | GET | `/api/v1/admin/jobs/{job_id}` | yes |
| jobs | `/operations/jobs` | Core | admin_jobs | `adminJobEvents` | GET | `/api/v1/admin/jobs/{job_id}/events` | yes |
| jobs | `/operations/jobs` | Core | admin_jobs | `adminCancelJob` | POST | `/api/v1/admin/jobs/{job_id}/cancel` | yes |
| jobs | `/operations/jobs` | Core | admin_jobs | `adminRetryJob` | POST | `/api/v1/admin/jobs/{job_id}/retry` | yes |
| jobs | `/operations/jobs` | Core | admin_jobs | `enqueueIngest` | POST | `/api/v1/admin/jobs/ingest` | yes |
| jobs | `/operations/jobs` | Core | admin_jobs | `enqueueNormalize` | POST | `/api/v1/admin/jobs/normalize` | yes |
| jobs | `/operations/jobs` | Core | admin_reports | `adminReportJobs` | GET | `/api/v1/admin/reports/jobs` | yes |
| job-detail | `/operations/jobs/:jobId` | Core | admin_jobs | `adminListJobs` | GET | `/api/v1/admin/jobs` | yes |
| job-detail | `/operations/jobs/:jobId` | Core | admin_jobs | `adminGetJob` | GET | `/api/v1/admin/jobs/{job_id}` | yes |
| job-detail | `/operations/jobs/:jobId` | Core | admin_jobs | `adminJobEvents` | GET | `/api/v1/admin/jobs/{job_id}/events` | yes |
| job-detail | `/operations/jobs/:jobId` | Core | admin_jobs | `adminCancelJob` | POST | `/api/v1/admin/jobs/{job_id}/cancel` | yes |
| job-detail | `/operations/jobs/:jobId` | Core | admin_jobs | `adminRetryJob` | POST | `/api/v1/admin/jobs/{job_id}/retry` | yes |
| enqueue-ingest | `/ingest/new` | Core | admin_storage | `adminBrowseInbound` | GET | `/api/v1/admin/storage/inbound` | yes |
| enqueue-ingest | `/ingest/new` | Core | admin_storage | `adminListStorageVolumes` | GET | `/api/v1/admin/storage/volumes` | yes |
| enqueue-ingest | `/ingest/new` | Core | admin_jobs | `enqueueIngest` | POST | `/api/v1/admin/jobs/ingest` | yes |
| enqueue-normalize | `/ingest/normalize` | Core | admin_jobs | `enqueueNormalize` | POST | `/api/v1/admin/jobs/normalize` | yes |
| enqueue-normalize | `/ingest/normalize` | Core | admin_storage | `adminBrowseInbound` | GET | `/api/v1/admin/storage/inbound` | yes |
| enqueue-normalize | `/ingest/normalize` | Core | admin_storage | `adminListStorageVolumes` | GET | `/api/v1/admin/storage/volumes` | yes |
| file-inspector | `/ingest/file-inspector` | Core | admin_catalog | `adminGetSidecarInspector` | GET | `/api/v1/admin/ingest/sidecar-inspector` | yes |
| file-inspector | `/ingest/file-inspector` | Core | admin_catalog | `adminInspectSidecar` | POST | `/api/v1/admin/ingest/sidecar-inspector/parse` | yes |
| cancel-job | `/operations/jobs/:jobId?action=cancel` | Core | admin_jobs | `adminCancelJob` | POST | `/api/v1/admin/jobs/{job_id}/cancel` | yes |
| cancel-job | `/operations/jobs/:jobId?action=cancel` | Core | admin_jobs | `adminRetryJob` | POST | `/api/v1/admin/jobs/{job_id}/retry` | yes |
| cancel-job | `/operations/jobs/:jobId?action=cancel` | Core | admin_jobs | `adminGetJob` | GET | `/api/v1/admin/jobs/{job_id}` | yes |
| job-controls | `/operations/job-controls` | Core | admin_jobs | `adminListJobControls` | GET | `/api/v1/admin/job-controls` | yes |
| job-controls | `/operations/job-controls` | Core | admin_jobs | `adminUpdateJobControl` | PUT | `/api/v1/admin/job-controls/{kind}` | yes |
| schedules | `/operations/schedules` | Core | admin_jobs | `adminListJobSchedules` | GET | `/api/v1/admin/job-schedules` | yes |
| schedules | `/operations/schedules` | Core | admin_jobs | `adminCreateJobSchedule` | POST | `/api/v1/admin/job-schedules` | yes |
| schedules | `/operations/schedules` | Core | admin_jobs | `adminUpdateJobSchedule` | PUT | `/api/v1/admin/job-schedules/{schedule_id}` | yes |
| schedules | `/operations/schedules` | Core | admin_jobs | `adminDeleteJobSchedule` | DELETE | `/api/v1/admin/job-schedules/{schedule_id}` | **no** |
| schedules | `/operations/schedules` | Core | admin_jobs | `adminRunDueJobSchedules` | POST | `/api/v1/admin/job-schedules/run-due` | **no** |
| schedules | `/operations/schedules` | Core | admin_catalog | `adminPreviewNightlyArtwork` | GET | `/api/v1/admin/artwork-searches/nightly-preview` | yes |
| schedules | `/operations/schedules` | Core | admin_catalog | `adminRunNightlyArtwork` | POST | `/api/v1/admin/artwork-searches/nightly-run` | yes |
| schedules | `/operations/schedules` | Core | admin_catalog | `adminListArtworkSearches` | GET | `/api/v1/admin/artwork-searches` | yes |
| schedule-editor | `/operations/schedules/new` | Core | admin_jobs | `adminCreateJobSchedule` | POST | `/api/v1/admin/job-schedules` | yes |
| schedule-editor | `/operations/schedules/new` | Core | admin_jobs | `adminUpdateJobSchedule` | PUT | `/api/v1/admin/job-schedules/{schedule_id}` | yes |
| schedule-editor | `/operations/schedules/new` | Core | admin_jobs | `adminListJobSchedules` | GET | `/api/v1/admin/job-schedules` | yes |
| retire-schedule | `/operations/schedules/:scheduleId?action=retire` | Core | admin_jobs | `adminDeleteJobSchedule` | DELETE | `/api/v1/admin/job-schedules/{schedule_id}` | **no** |
| retire-schedule | `/operations/schedules/:scheduleId?action=retire` | Core | admin_jobs | `adminListJobSchedules` | GET | `/api/v1/admin/job-schedules` | yes |
| storage-volumes | `/storage/volumes` | Core | admin_storage | `adminListStorageVolumes` | GET | `/api/v1/admin/storage/volumes` | yes |
| storage-volumes | `/storage/volumes` | Core | admin_storage | `adminUpdateStorageVolume` | PUT | `/api/v1/admin/storage/volumes/{volume_id}` | yes |
| storage-volumes | `/storage/volumes` | Core | admin_reports | `adminReportStorage` | GET | `/api/v1/admin/reports/storage` | yes |
| volume-editor | `/storage/volumes/:volumeId` | Core | admin_storage | `adminListStorageVolumes` | GET | `/api/v1/admin/storage/volumes` | yes |
| volume-editor | `/storage/volumes/:volumeId` | Core | admin_storage | `adminUpdateStorageVolume` | PUT | `/api/v1/admin/storage/volumes/{volume_id}` | yes |
| storage-assets | `/storage/assets` | Core | admin_storage | `adminListStorageAssets` | GET | `/api/v1/admin/storage/assets` | yes |
| storage-assets | `/storage/assets` | Core | session | `getTrack` | GET | `/api/v1/tracks/{track_id}` | yes |
| asset-detail | `/storage/assets/:assetId` | Core | admin_storage | `adminListStorageAssets` | GET | `/api/v1/admin/storage/assets` | yes |
| asset-detail | `/storage/assets/:assetId` | Core | admin_storage | `adminEnqueueStorageMove` | POST | `/api/v1/admin/storage/assets/{asset_id}/move-jobs` | yes |
| asset-detail | `/storage/assets/:assetId` | Core | admin_storage | `adminMoveAsset` | POST | `/api/v1/admin/storage/assets/{asset_id}/move` | yes |
| asset-detail | `/storage/assets/:assetId` | Core | admin_storage | `adminQuarantineAsset` | POST | `/api/v1/admin/storage/assets/{asset_id}/quarantine` | **no** |
| asset-detail | `/storage/assets/:assetId` | Core | admin_storage | `adminReleaseAssetQuarantine` | POST | `/api/v1/admin/storage/assets/{asset_id}/release-quarantine` | **no** |
| asset-detail | `/storage/assets/:assetId` | Core | admin_catalog | `adminSetPreferredAsset` | POST | `/api/v1/admin/tracks/{track_id}/preferred` | **no** |
| asset-detail | `/storage/assets/:assetId` | Core | admin_storage | `adminGetStorageAsset` | GET | `/api/v1/admin/storage/assets/{asset_id}` | yes |
| move-asset | `/storage/assets/:assetId?action=move` | Core | admin_storage | `adminEnqueueStorageMove` | POST | `/api/v1/admin/storage/assets/{asset_id}/move-jobs` | yes |
| move-asset | `/storage/assets/:assetId?action=move` | Core | admin_storage | `adminListStorageVolumes` | GET | `/api/v1/admin/storage/volumes` | yes |
| move-asset | `/storage/assets/:assetId?action=move` | Core | admin_storage | `adminListStorageAssets` | GET | `/api/v1/admin/storage/assets` | yes |
| quarantine-asset | `/storage/assets/:assetId?action=quarantine` | Core | admin_storage | `adminQuarantineAsset` | POST | `/api/v1/admin/storage/assets/{asset_id}/quarantine` | **no** |
| quarantine-asset | `/storage/assets/:assetId?action=quarantine` | Core | admin_storage | `adminReleaseAssetQuarantine` | POST | `/api/v1/admin/storage/assets/{asset_id}/release-quarantine` | **no** |
| quarantine-asset | `/storage/assets/:assetId?action=quarantine` | Core | admin_storage | `adminListStorageAssets` | GET | `/api/v1/admin/storage/assets` | yes |
| artwork | `/library/artwork/:ownerKind/:ownerId` | Core | admin_catalog | `adminUploadArtwork` | POST | `/api/v1/admin/artworks/{owner_kind}/{owner_id}` | yes |
| artwork | `/library/artwork/:ownerKind/:ownerId` | Core | admin_catalog | `adminFetchProviderArtwork` | POST | `/api/v1/admin/artworks/{owner_kind}/{owner_id}/fetch` | yes |
| artwork | `/library/artwork/:ownerKind/:ownerId` | Core | session | `getArtworkVariant` | GET | `/api/v1/artworks/{artwork_id}/{revision}/{size}` | yes |
| artwork | `/library/artwork/:ownerKind/:ownerId` | Core | admin_catalog | `adminPruneArtwork` | POST | `/api/v1/admin/artworks/prune` | yes |
| artwork | `/library/artwork/:ownerKind/:ownerId` | Core | admin_catalog | `adminPruneArtworkCache` | POST | `/api/v1/admin/artworks/prune-cache` | yes |
| artwork | `/library/artwork/:ownerKind/:ownerId` | Core | admin_catalog | `adminListOwnerArtworks` | GET | `/api/v1/admin/artworks` | yes |
| artwork | `/library/artwork/:ownerKind/:ownerId` | Core | admin_catalog | `adminGetOwnerArtwork` | GET | `/api/v1/admin/artworks/{artwork_id}` | yes |
| artwork-prune | `/library/artwork/maintenance` | Core | admin_catalog | `adminPruneArtwork` | POST | `/api/v1/admin/artworks/prune` | yes |
| artwork-prune | `/library/artwork/maintenance` | Core | admin_catalog | `adminPruneArtworkCache` | POST | `/api/v1/admin/artworks/prune-cache` | yes |
| report-catalog | `/reports/catalog` | Core | admin_reports | `adminReportCatalog` | GET | `/api/v1/admin/reports/catalog` | yes |
| report-catalog | `/reports/catalog` | Core | admin_reports | `adminCaptureReportSnapshot` | POST | `/api/v1/admin/reports/snapshots` | yes |
| report-ingestion | `/reports/ingestion` | Core | admin_reports | `adminReportIngestion` | GET | `/api/v1/admin/reports/ingestion` | yes |
| report-storage | `/reports/storage` | Core | admin_reports | `adminReportStorage` | GET | `/api/v1/admin/reports/storage` | yes |
| report-storage | `/reports/storage` | Core | admin_reports | `adminCaptureReportSnapshot` | POST | `/api/v1/admin/reports/snapshots` | yes |
| report-quality | `/reports/quality` | Core | admin_reports | `adminReportQuality` | GET | `/api/v1/admin/reports/quality` | yes |
| report-quality | `/reports/quality` | Core | admin_catalog | `adminQualityCalibration` | GET | `/api/v1/admin/quality/calibration` | **no** |
| report-quality | `/reports/quality` | Core | admin_reports | `adminCaptureReportSnapshot` | POST | `/api/v1/admin/reports/snapshots` | yes |
| report-providers | `/reports/providers` | Core | admin_reports | `adminReportProviders` | GET | `/api/v1/admin/reports/providers` | yes |
| report-providers | `/reports/providers` | Core | admin_reports | `adminCaptureReportSnapshot` | POST | `/api/v1/admin/reports/snapshots` | yes |
| report-jobs | `/reports/jobs` | Core | admin_reports | `adminReportJobs` | GET | `/api/v1/admin/reports/jobs` | yes |
| report-jobs | `/reports/jobs` | Core | admin_reports | `adminCaptureReportSnapshot` | POST | `/api/v1/admin/reports/snapshots` | yes |
| report-release-missing-artwork | `/reports/releases/missing-artwork` | Core | admin_reports | `adminReportMissingReleaseArtwork` | GET | `/api/v1/admin/reports/releases/missing-artwork` | yes |
| report-artist-missing-artwork | `/reports/artists/missing-artwork` | Core | admin_reports | `adminReportMissingArtistArtwork` | GET | `/api/v1/admin/reports/artists/missing-artwork` | yes |
| now-playing | `/reports/now-playing` | Core | admin_reports | `adminNowPlaying` | GET | `/api/v1/admin/now-playing` | yes |
| report-snapshots | `/reports/snapshots` | Core | admin_reports | `adminListReportSnapshots` | GET | `/api/v1/admin/reports/snapshots` | yes |
| report-snapshots | `/reports/snapshots` | Core | admin_reports | `adminCaptureReportSnapshot` | POST | `/api/v1/admin/reports/snapshots` | yes |
| report-snapshots | `/reports/snapshots` | Core | admin_reports | `adminGetReportSnapshot` | GET | `/api/v1/admin/reports/snapshots/{snapshot_id}` | yes |
| report-snapshot-detail | `/reports/snapshots/:snapshotId` | Core | admin_reports | `adminGetReportSnapshot` | GET | `/api/v1/admin/reports/snapshots/{snapshot_id}` | yes |
| report-snapshot-detail | `/reports/snapshots/:snapshotId` | Core | admin_reports | `adminListReportSnapshots` | GET | `/api/v1/admin/reports/snapshots` | yes |
| accounts | `/access/accounts` | Core | admin_accounts | `listAdminAccounts` | GET | `/api/v1/admin/accounts` | yes |
| accounts | `/access/accounts` | Core | admin_accounts | `getAdminAccount` | GET | `/api/v1/admin/accounts/{account_id}` | yes |
| accounts | `/access/accounts` | Core | admin_accounts | `setAdminAccountStatus` | PUT | `/api/v1/admin/accounts/{account_id}/status` | yes |
| accounts | `/access/accounts` | Core | admin_accounts | `grantAdminAccountCapability` | PUT | `/api/v1/admin/accounts/{account_id}/capabilities/{capability}` | **no** |
| accounts | `/access/accounts` | Core | admin_accounts | `revokeAdminAccountCapability` | DELETE | `/api/v1/admin/accounts/{account_id}/capabilities/{capability}` | **no** |
| accounts | `/access/accounts` | Core | admin_accounts | `revokeAdminAccountSessions` | DELETE | `/api/v1/admin/accounts/{account_id}/sessions` | yes |
| accounts | `/access/accounts` | Core | admin_accounts | `listAdminAccountInvitations` | GET | `/api/v1/admin/accounts/invitations` | yes |
| accounts | `/access/accounts` | Core | admin_accounts | `createAdminAccountInvitation` | POST | `/api/v1/admin/accounts/invitations` | yes |
| accounts | `/access/accounts` | Core | admin_accounts | `cancelAdminAccountInvitation` | DELETE | `/api/v1/admin/accounts/invitations/{invitation_id}` | **no** |
| accounts | `/access/accounts` | Core | admin_accounts | `reissueAdminAccountInvitation` | POST | `/api/v1/admin/accounts/{account_id}/invitations` | yes |
| accounts | `/access/accounts` | Core | admin_accounts | `updateAdminAccount` | PUT | `/api/v1/admin/accounts/{account_id}` | yes |
| accounts | `/access/accounts` | Core | admin_accounts | `uploadAdminAccountAvatar` | POST | `/api/v1/admin/accounts/{account_id}/avatar` | yes |
| account-detail | `/access/accounts/:accountId` | Core | admin_accounts | `getAdminAccount` | GET | `/api/v1/admin/accounts/{account_id}` | yes |
| account-detail | `/access/accounts/:accountId` | Core | admin_accounts | `setAdminAccountStatus` | PUT | `/api/v1/admin/accounts/{account_id}/status` | yes |
| account-detail | `/access/accounts/:accountId` | Core | admin_accounts | `grantAdminAccountCapability` | PUT | `/api/v1/admin/accounts/{account_id}/capabilities/{capability}` | **no** |
| account-detail | `/access/accounts/:accountId` | Core | admin_accounts | `revokeAdminAccountCapability` | DELETE | `/api/v1/admin/accounts/{account_id}/capabilities/{capability}` | **no** |
| account-detail | `/access/accounts/:accountId` | Core | admin_accounts | `revokeAdminAccountSessions` | DELETE | `/api/v1/admin/accounts/{account_id}/sessions` | yes |
| account-profile | `/access/accounts/:accountId/profile` | Core | admin_accounts | `adminGetAccountProfile` | GET | `/api/v1/admin/accounts/{account_id}/profile` | yes |
| account-profile | `/access/accounts/:accountId/profile` | Core | session | `getProfile` | GET | `/api/v1/profile` | yes |
| account-action | `/access/accounts/:accountId?action=disable` | Core | admin_accounts | `setAdminAccountStatus` | PUT | `/api/v1/admin/accounts/{account_id}/status` | yes |
| account-action | `/access/accounts/:accountId?action=disable` | Core | admin_accounts | `grantAdminAccountCapability` | PUT | `/api/v1/admin/accounts/{account_id}/capabilities/{capability}` | **no** |
| account-action | `/access/accounts/:accountId?action=disable` | Core | admin_accounts | `revokeAdminAccountCapability` | DELETE | `/api/v1/admin/accounts/{account_id}/capabilities/{capability}` | **no** |
| account-action | `/access/accounts/:accountId?action=disable` | Core | admin_accounts | `revokeAdminAccountSessions` | DELETE | `/api/v1/admin/accounts/{account_id}/sessions` | yes |
| devices | `/access/devices` | Core / limited | session | `listSessions` | GET | `/api/v1/auth/sessions` | yes |
| devices | `/access/devices` | Core / limited | session | `revokeOtherSessions` | DELETE | `/api/v1/auth/sessions` | **no** |
| devices | `/access/devices` | Core / limited | session | `revokeSession` | DELETE | `/api/v1/auth/sessions/{session_id}` | **no** |
| devices | `/access/devices` | Core / limited | session | `getAuthCapabilities` | GET | `/api/v1/auth/capabilities` | yes |
| devices | `/access/devices` | Core / limited | session | `describeDeviceAuthorization` | GET | `/api/v1/auth/device/approval` | yes |
| devices | `/access/devices` | Core / limited | session | `logoutSession` | POST | `/api/v1/auth/logout` | **no** |
| session-revoke | `/access/devices?action=revoke` | Core | session | `revokeOtherSessions` | DELETE | `/api/v1/auth/sessions` | **no** |
| session-revoke | `/access/devices?action=revoke` | Core | session | `revokeSession` | DELETE | `/api/v1/auth/sessions/{session_id}` | **no** |
| session-revoke | `/access/devices?action=revoke` | Core | session | `listSessions` | GET | `/api/v1/auth/sessions` | yes |
| automation-credentials | `/integrations/automation` | Core | session | `listAutomationTokens` | GET | `/api/v1/auth/automation-tokens` | yes |
| automation-credentials | `/integrations/automation` | Core | session | `issueAutomationToken` | POST | `/api/v1/auth/automation-tokens` | yes |
| automation-credentials | `/integrations/automation` | Core | session | `revokeAutomationToken` | DELETE | `/api/v1/auth/automation-tokens/{token_id}` | **no** |
| automation-issue | `/integrations/automation/new` | Core | session | `issueAutomationToken` | POST | `/api/v1/auth/automation-tokens` | yes |
| automation-issue | `/integrations/automation/new` | Core | session | `listAutomationTokens` | GET | `/api/v1/auth/automation-tokens` | yes |
| automation-issue | `/integrations/automation/new` | Core | session | `getAuthCapabilities` | GET | `/api/v1/auth/capabilities` | yes |
| credential-issued | `/integrations/automation?state=issued` | Core | session | `issueAutomationToken` | POST | `/api/v1/auth/automation-tokens` | yes |
| credential-revoke | `/integrations/credentials/:credentialId?action=revoke` | Core | session | `revokeAutomationToken` | DELETE | `/api/v1/auth/automation-tokens/{token_id}` | **no** |
| credential-revoke | `/integrations/credentials/:credentialId?action=revoke` | Core | session | `revokeCompatibilityCredential` | DELETE | `/api/v1/auth/compatibility-credentials/{credential_id}` | **no** |
| compat-credentials | `/access/compatibility` | Core | session | `listCompatibilityCredentials` | GET | `/api/v1/auth/compatibility-credentials` | yes |
| compat-credentials | `/access/compatibility` | Core | session | `createCompatibilityCredential` | POST | `/api/v1/auth/compatibility-credentials` | yes |
| compat-credentials | `/access/compatibility` | Core | session | `revokeCompatibilityCredential` | DELETE | `/api/v1/auth/compatibility-credentials/{credential_id}` | **no** |
| provider-circuits | `/integrations/providers` | Core | admin_providers | `adminListProviderCircuits` | GET | `/api/v1/admin/providers/circuits` | yes |
| provider-circuits | `/integrations/providers` | Core | admin_providers | `adminResetProviderCircuit` | DELETE | `/api/v1/admin/providers/circuits/{host}` | **no** |
| provider-circuits | `/integrations/providers` | Core | admin_reports | `adminReportProviders` | GET | `/api/v1/admin/reports/providers` | yes |
| notifications | `/system/notifications` | Core | admin_jobs | `adminListNotifications` | GET | `/api/v1/admin/notifications` | yes |
| notifications | `/system/notifications` | Core | admin_jobs | `adminTestNotification` | POST | `/api/v1/admin/notifications/test` | yes |
| notification-test | `/system/notifications?action=test` | Core | admin_jobs | `adminTestNotification` | POST | `/api/v1/admin/notifications/test` | yes |
| notification-preferences | `/settings/notifications` | Core / personal | session | `getNotificationSubscriptions` | GET | `/api/v1/auth/notification-subscriptions` | yes |
| notification-preferences | `/settings/notifications` | Core / personal | session | `setNotificationSubscriptions` | PUT | `/api/v1/auth/notification-subscriptions` | yes |
| notification-preferences | `/settings/notifications` | Core / personal | session | `listInboxNotifications` | GET | `/api/v1/notifications` | yes |
| notification-preferences | `/settings/notifications` | Core / personal | session | `markNotificationRead` | PUT | `/api/v1/notifications/{notification_id}/read` | **no** |
| notification-preferences | `/settings/notifications` | Core / personal | session | `markAllNotificationsRead` | PUT | `/api/v1/notifications/read-all` | yes |
| legacy | `/system/legacy` | Core | admin_catalog | `adminLegacyTrackFields` | GET | `/api/v1/admin/legacy/track-fields` | yes |
| legacy | `/system/legacy` | Core | admin_catalog | `adminLegacyPreview` | POST | `/api/v1/admin/legacy/preview` | yes |
| legacy | `/system/legacy` | Core | admin_catalog | `adminLegacyReconcile` | POST | `/api/v1/admin/legacy/reconcile` | yes |
| legacy-reconcile | `/system/legacy/reconcile` | Core | admin_catalog | `adminLegacyReconcile` | POST | `/api/v1/admin/legacy/reconcile` | yes |
| legacy-reconcile | `/system/legacy/reconcile` | Core | admin_catalog | `adminLegacyPreview` | POST | `/api/v1/admin/legacy/preview` | yes |
| system | `/system/status` | Core | session | `healthz` | GET | `/healthz` | yes |
| system | `/system/status` | Core | session | `getCapabilities` | GET | `/api/v1/capabilities` | yes |
| system | `/system/status` | Core | session | `getAuthCapabilities` | GET | `/api/v1/auth/capabilities` | yes |
| system | `/system/status` | Core | admin_jobs | `getMetrics` | GET | `/api/v1/admin/metrics` | yes |
| system | `/system/status` | Core | session | `getOpenApi` | GET | `/api/v1/openapi.json` | yes |
| doctor | `/system/doctor` | Core | admin_jobs | `adminGetDoctor` | GET | `/api/v1/admin/doctor` | yes |
| configuration | `/system/configuration` | Core | admin_jobs | `adminGetConfiguration` | GET | `/api/v1/admin/configuration` | yes |
| dynamic-playlists | `/library/playlists` | Core | admin_catalog | `adminListDynamicPlaylists` | GET | `/api/v1/admin/dynamic-playlists` | yes |
| dynamic-playlists | `/library/playlists` | Core | session | `listDynamicPlaylistDefinitions` | GET | `/api/v1/playlists/definitions` | yes |
| dynamic-playlists | `/library/playlists` | Core | admin_catalog | `adminSetDynamicPlaylistActive` | PUT | `/api/v1/admin/dynamic-playlists/{playlist_id}/active` | yes |
| dynamic-playlists | `/library/playlists` | Core | session | `setDynamicPlaylistActive` | PUT | `/api/v1/playlists/{playlist_id}/active` | yes |
| dynamic-playlists | `/library/playlists` | Core | admin_catalog | `adminDeleteDynamicPlaylist` | DELETE | `/api/v1/admin/dynamic-playlists/{playlist_id}` | **no** |
| dynamic-playlists | `/library/playlists` | Core | session | `retirePlaylist` | DELETE | `/api/v1/playlists/{playlist_id}` | **no** |
| dynamic-playlists | `/library/playlists` | Core | admin_catalog | `adminExportDynamicPlaylistDefinition` | GET | `/api/v1/admin/dynamic-playlists/{playlist_id}/definition` | yes |
| dynamic-playlists | `/library/playlists` | Core | session | `exportDynamicPlaylistDefinition` | GET | `/api/v1/playlists/{playlist_id}/definition` | yes |
| dynamic-playlists | `/library/playlists` | Core | session | `createPlaylistEvaluation` | POST | `/api/v1/playlists/{playlist_id}/evaluations` | yes |
| dynamic-playlists | `/library/playlists` | Core | session | `getPlaylistEvaluation` | GET | `/api/v1/playlist-evaluations/{evaluation_id}` | yes |
| dynamic-playlists | `/library/playlists` | Core | session | `deletePlaylistEvaluation` | DELETE | `/api/v1/playlist-evaluations/{evaluation_id}` | **no** |
| dynamic-playlists | `/library/playlists` | Core | session | `exportPlaylistEvaluationSnapshot` | GET | `/api/v1/playlist-evaluations/{evaluation_id}/snapshot` | yes |
| dynamic-playlist-detail | `/library/playlists/:playlistId` | Core | session | `getPlaylistMetadata` | GET | `/api/v1/playlists/{playlist_id}/metadata` | yes |
| dynamic-playlist-detail | `/library/playlists/:playlistId` | Core | session | `createPlaylistEvaluation` | POST | `/api/v1/playlists/{playlist_id}/evaluations` | yes |
| dynamic-playlist-detail | `/library/playlists/:playlistId` | Core | session | `getPlaylistEvaluation` | GET | `/api/v1/playlist-evaluations/{evaluation_id}` | yes |
| dynamic-playlist-detail | `/library/playlists/:playlistId` | Core | session | `deletePlaylistEvaluation` | DELETE | `/api/v1/playlist-evaluations/{evaluation_id}` | **no** |
| dynamic-playlist-detail | `/library/playlists/:playlistId` | Core | session | `exportPlaylistEvaluationSnapshot` | GET | `/api/v1/playlist-evaluations/{evaluation_id}/snapshot` | yes |
| dynamic-playlist-detail | `/library/playlists/:playlistId` | Core | admin_catalog | `adminSetDynamicPlaylistActive` | PUT | `/api/v1/admin/dynamic-playlists/{playlist_id}/active` | yes |
| dynamic-playlist-detail | `/library/playlists/:playlistId` | Core | session | `setDynamicPlaylistActive` | PUT | `/api/v1/playlists/{playlist_id}/active` | yes |
| dynamic-playlist-detail | `/library/playlists/:playlistId` | Core | admin_catalog | `adminDeleteDynamicPlaylist` | DELETE | `/api/v1/admin/dynamic-playlists/{playlist_id}` | **no** |
| dynamic-playlist-detail | `/library/playlists/:playlistId` | Core | session | `retirePlaylist` | DELETE | `/api/v1/playlists/{playlist_id}` | **no** |
| dynamic-playlist-detail | `/library/playlists/:playlistId` | Core | admin_catalog | `adminExportDynamicPlaylistDefinition` | GET | `/api/v1/admin/dynamic-playlists/{playlist_id}/definition` | yes |
| dynamic-playlist-detail | `/library/playlists/:playlistId` | Core | session | `exportDynamicPlaylistDefinition` | GET | `/api/v1/playlists/{playlist_id}/definition` | yes |
| dynamic-playlist-editor | `/library/playlists/:playlistId/edit` | Core | session | `listMqlFields` | GET | `/api/v1/mql/fields` | yes |
| dynamic-playlist-editor | `/library/playlists/:playlistId/edit` | Core | session | `validateMql` | POST | `/api/v1/mql/validate` | yes |
| dynamic-playlist-editor | `/library/playlists/:playlistId/edit` | Core | admin_catalog | `adminCreateDynamicPlaylist` | POST | `/api/v1/admin/dynamic-playlists` | yes |
| dynamic-playlist-editor | `/library/playlists/:playlistId/edit` | Core | session | `createDynamicPlaylistDefinition` | POST | `/api/v1/playlists/definitions` | yes |
| dynamic-playlist-editor | `/library/playlists/:playlistId/edit` | Core | admin_catalog | `adminGetDynamicPlaylist` | GET | `/api/v1/admin/dynamic-playlists/{playlist_id}` | yes |
| dynamic-playlist-editor | `/library/playlists/:playlistId/edit` | Core | session | `getPlaylistMetadata` | GET | `/api/v1/playlists/{playlist_id}/metadata` | yes |
| dynamic-playlist-editor | `/library/playlists/:playlistId/edit` | Core | admin_catalog | `adminUpdateDynamicPlaylist` | PUT | `/api/v1/admin/dynamic-playlists/{playlist_id}` | yes |
| dynamic-playlist-editor | `/library/playlists/:playlistId/edit` | Core | session | `updatePlaylist` | PUT | `/api/v1/playlists/{playlist_id}` | yes |
| dynamic-playlist-editor | `/library/playlists/:playlistId/edit` | Core | admin_catalog | `adminPreviewDynamicPlaylist` | POST | `/api/v1/admin/dynamic-playlists/preview` | yes |
| dynamic-playlist-editor | `/library/playlists/:playlistId/edit` | Core | session | `previewDynamicPlaylist` | POST | `/api/v1/playlists/preview` | yes |
| dynamic-playlist-editor | `/library/playlists/:playlistId/edit` | Core | session | `deletePlaylistEvaluation` | DELETE | `/api/v1/playlist-evaluations/{evaluation_id}` | **no** |
| dynamic-playlist-import | `/library/playlists/import` | Core | admin_catalog | `adminPreviewDynamicPlaylistImport` | POST | `/api/v1/admin/dynamic-playlists/imports/preview` | yes |
| dynamic-playlist-import | `/library/playlists/import` | Core | session | `previewDynamicPlaylistImport` | POST | `/api/v1/playlists/definition-imports/preview` | yes |
| dynamic-playlist-import | `/library/playlists/import` | Core | admin_catalog | `adminApplyDynamicPlaylistImport` | POST | `/api/v1/admin/dynamic-playlists/imports/{plan_id}/apply` | yes |
| dynamic-playlist-import | `/library/playlists/import` | Core | session | `applyDynamicPlaylistImport` | POST | `/api/v1/playlists/definition-imports/{plan_id}/apply` | yes |
| dynamic-playlist-rating-sharing | `/library/playlists?action=sharing` | Core | session | `getCommunityPlaylistSharing` | GET | `/api/v1/listener/community-sharing` | yes |
| dynamic-playlist-rating-sharing | `/library/playlists?action=sharing` | Core | session | `setCommunityPlaylistSharing` | PUT | `/api/v1/listener/community-sharing` | yes |

## Operations without documented success bodies

30 of 183 referenced operations publish no 2xx response content.
The UI must not guess these shapes. Each is either a documented empty (204)
operation or is implemented against the committed Rust response type and
verified by disposable real-stack integration; see `contract-gaps.md`.

| Operation | Method | Path | Documented success codes |
|---|---|---|---|
| `adminSetPreferredAsset` | POST | `/api/v1/admin/tracks/{track_id}/preferred` | 204 |
| `adminCreateArtistAlias` | POST | `/api/v1/admin/artists/{artist_id}/aliases` | 200 |
| `adminSetArtistLock` | PUT | `/api/v1/admin/artists/{artist_id}/locks/{field}` | 200 |
| `adminReleaseArtistLock` | DELETE | `/api/v1/admin/artists/{artist_id}/locks/{field}` | 204 |
| `adminDeleteArtistRelationship` | DELETE | `/api/v1/admin/artist-relationships/{relationship_id}` | 204 |
| `adminSetReleaseLock` | PUT | `/api/v1/admin/releases/{release_id}/locks/{field}` | 200 |
| `adminReleaseReleaseLock` | DELETE | `/api/v1/admin/releases/{release_id}/locks/{field}` | 204 |
| `adminResolveReview` | POST | `/api/v1/admin/reviews/{review_id}/resolve` | 204 |
| `adminReleaseTrackLock` | DELETE | `/api/v1/admin/tracks/{track_id}/locks/{field}` | 204 |
| `adminLockTrackAsset` | PUT | `/api/v1/admin/tracks/{track_id}/asset-lock` | 200 |
| `adminReleaseTrackAsset` | DELETE | `/api/v1/admin/tracks/{track_id}/asset-lock` | 204 |
| `adminSplitMerge` | POST | `/api/v1/admin/merges/{merge_id}/split` | 200 |
| `adminQualityCalibration` | GET | `/api/v1/admin/quality/calibration` | 200 |
| `adminDeleteJobSchedule` | DELETE | `/api/v1/admin/job-schedules/{schedule_id}` | 204 |
| `adminRunDueJobSchedules` | POST | `/api/v1/admin/job-schedules/run-due` | 200 |
| `adminQuarantineAsset` | POST | `/api/v1/admin/storage/assets/{asset_id}/quarantine` | 204 |
| `adminReleaseAssetQuarantine` | POST | `/api/v1/admin/storage/assets/{asset_id}/release-quarantine` | 204 |
| `grantAdminAccountCapability` | PUT | `/api/v1/admin/accounts/{account_id}/capabilities/{capability}` | 204 |
| `revokeAdminAccountCapability` | DELETE | `/api/v1/admin/accounts/{account_id}/capabilities/{capability}` | 204 |
| `cancelAdminAccountInvitation` | DELETE | `/api/v1/admin/accounts/invitations/{invitation_id}` | 204 |
| `revokeOtherSessions` | DELETE | `/api/v1/auth/sessions` | 204 |
| `revokeSession` | DELETE | `/api/v1/auth/sessions/{session_id}` | 204 |
| `logoutSession` | POST | `/api/v1/auth/logout` | 204 |
| `revokeAutomationToken` | DELETE | `/api/v1/auth/automation-tokens/{token_id}` | 204 |
| `revokeCompatibilityCredential` | DELETE | `/api/v1/auth/compatibility-credentials/{credential_id}` | 204 |
| `adminResetProviderCircuit` | DELETE | `/api/v1/admin/providers/circuits/{host}` | 204 |
| `markNotificationRead` | PUT | `/api/v1/notifications/{notification_id}/read` | 204 |
| `adminDeleteDynamicPlaylist` | DELETE | `/api/v1/admin/dynamic-playlists/{playlist_id}` | 204 |
| `retirePlaylist` | DELETE | `/api/v1/playlists/{playlist_id}` | 204 |
| `deletePlaylistEvaluation` | DELETE | `/api/v1/playlist-evaluations/{evaluation_id}` | 204 |
