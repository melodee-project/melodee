# Administrative operation inventory

Generated from OpenAPI **1.18.0** by `scripts/admin_inventory.py`.
Total: **167** administrative operations.

| Scope | Count |
|---|---:|
| `catalog.admin.read` | 36 |
| `catalog.admin.write` | 61 |
| `interactive-only` | 32 |
| `operations.read` | 11 |
| `operations.write` | 12 |
| `providers.read` | 1 |
| `providers.write` | 1 |
| `reporting.read` | 13 |

| Operation ID | Method | Path | Scope | Capability |
|---|---|---|---|---|
| `listAdminAccounts` | GET | `/api/v1/admin/accounts` | `interactive-only` | `admin_accounts` |
| `listAdminAccountInvitations` | GET | `/api/v1/admin/accounts/invitations` | `interactive-only` | `admin_accounts` |
| `createAdminAccountInvitation` | POST | `/api/v1/admin/accounts/invitations` | `interactive-only` | `admin_accounts` |
| `cancelAdminAccountInvitation` | DELETE | `/api/v1/admin/accounts/invitations/{invitation_id}` | `interactive-only` | `admin_accounts` |
| `getAdminAccount` | GET | `/api/v1/admin/accounts/{account_id}` | `interactive-only` | `admin_accounts` |
| `updateAdminAccount` | PUT | `/api/v1/admin/accounts/{account_id}` | `interactive-only` | `admin_accounts` |
| `deleteAdminAccountAvatar` | DELETE | `/api/v1/admin/accounts/{account_id}/avatar` | `interactive-only` | `admin_accounts` |
| `getAdminAccountAvatar` | GET | `/api/v1/admin/accounts/{account_id}/avatar` | `interactive-only` | `admin_accounts` |
| `uploadAdminAccountAvatar` | POST | `/api/v1/admin/accounts/{account_id}/avatar` | `interactive-only` | `admin_accounts` |
| `revokeAdminAccountCapability` | DELETE | `/api/v1/admin/accounts/{account_id}/capabilities/{capability}` | `interactive-only` | `admin_accounts` |
| `grantAdminAccountCapability` | PUT | `/api/v1/admin/accounts/{account_id}/capabilities/{capability}` | `interactive-only` | `admin_accounts` |
| `reissueAdminAccountInvitation` | POST | `/api/v1/admin/accounts/{account_id}/invitations` | `interactive-only` | `admin_accounts` |
| `adminGetAccountProfile` | GET | `/api/v1/admin/accounts/{account_id}/profile` | `interactive-only` | `admin_accounts` |
| `revokeAdminAccountSessions` | DELETE | `/api/v1/admin/accounts/{account_id}/sessions` | `interactive-only` | `admin_accounts` |
| `setAdminAccountStatus` | PUT | `/api/v1/admin/accounts/{account_id}/status` | `interactive-only` | `admin_accounts` |
| `adminListArtistMerges` | GET | `/api/v1/admin/artist-merges` | `catalog.admin.read` | `admin_catalog` |
| `adminGetArtistMerge` | GET | `/api/v1/admin/artist-merges/{merge_id}` | `catalog.admin.read` | `admin_catalog` |
| `adminDeleteArtistRelationship` | DELETE | `/api/v1/admin/artist-relationships/{relationship_id}` | `catalog.admin.write` | `admin_catalog` |
| `adminUpdateArtistRelationship` | PATCH | `/api/v1/admin/artist-relationships/{relationship_id}` | `catalog.admin.write` | `admin_catalog` |
| `deleteAdminArtist` | DELETE | `/api/v1/admin/artists/{artist_id}` | `catalog.admin.write` | `admin_catalog` |
| `adminUpdateArtist` | PUT | `/api/v1/admin/artists/{artist_id}` | `catalog.admin.write` | `admin_catalog` |
| `adminCreateArtistAlias` | POST | `/api/v1/admin/artists/{artist_id}/aliases` | `catalog.admin.write` | `admin_catalog` |
| `adminArtistArtworkSummary` | GET | `/api/v1/admin/artists/{artist_id}/artwork-summary` | `catalog.admin.read` | `admin_catalog` |
| `adminArtistLocks` | GET | `/api/v1/admin/artists/{artist_id}/locks` | `catalog.admin.read` | `admin_catalog` |
| `adminReleaseArtistLock` | DELETE | `/api/v1/admin/artists/{artist_id}/locks/{field}` | `catalog.admin.write` | `admin_catalog` |
| `adminSetArtistLock` | PUT | `/api/v1/admin/artists/{artist_id}/locks/{field}` | `catalog.admin.write` | `admin_catalog` |
| `adminMergeArtist` | POST | `/api/v1/admin/artists/{artist_id}/merge` | `catalog.admin.write` | `admin_catalog` |
| `adminPreviewArtistMerge` | POST | `/api/v1/admin/artists/{artist_id}/merge/preview` | `catalog.admin.write` | `admin_catalog` |
| `adminListArtistRelationships` | GET | `/api/v1/admin/artists/{artist_id}/relationships` | `catalog.admin.read` | `admin_catalog` |
| `adminCreateArtistRelationship` | POST | `/api/v1/admin/artists/{artist_id}/relationships` | `catalog.admin.write` | `admin_catalog` |
| `adminSearchArtworkAlternatives` | POST | `/api/v1/admin/artwork-alternatives` | `catalog.admin.write` | `admin_catalog` |
| `adminPreviewArtworkAlternative` | GET | `/api/v1/admin/artwork-alternatives/{candidate_id}/preview` | `catalog.admin.read` | `admin_catalog` |
| `adminSelectArtworkAlternative` | POST | `/api/v1/admin/artwork-alternatives/{candidate_id}/select` | `catalog.admin.write` | `admin_catalog` |
| `adminGetArtworkAlternativeRequest` | GET | `/api/v1/admin/artwork-alternatives/{request_id}` | `catalog.admin.read` | `admin_catalog` |
| `adminListArtworkProviders` | GET | `/api/v1/admin/artwork-providers` | `catalog.admin.read` | `admin_catalog` |
| `adminListArtworkSearches` | GET | `/api/v1/admin/artwork-searches` | `catalog.admin.read` | `admin_catalog` |
| `adminSubmitArtworkSearch` | POST | `/api/v1/admin/artwork-searches` | `catalog.admin.write` | `admin_catalog` |
| `adminPreviewNightlyArtwork` | GET | `/api/v1/admin/artwork-searches/nightly-preview` | `catalog.admin.read` | `admin_catalog` |
| `adminRunNightlyArtwork` | POST | `/api/v1/admin/artwork-searches/nightly-run` | `catalog.admin.write` | `admin_catalog` |
| `adminPreviewArtworkSearch` | POST | `/api/v1/admin/artwork-searches/preview` | `catalog.admin.write` | `admin_catalog` |
| `adminGetArtworkSearch` | GET | `/api/v1/admin/artwork-searches/{search_id}` | `catalog.admin.read` | `admin_catalog` |
| `adminCancelArtworkSearch` | POST | `/api/v1/admin/artwork-searches/{search_id}/cancel` | `catalog.admin.write` | `admin_catalog` |
| `adminListOwnerArtworks` | GET | `/api/v1/admin/artworks` | `catalog.admin.read` | `admin_catalog` |
| `adminPruneArtwork` | POST | `/api/v1/admin/artworks/prune` | `catalog.admin.write` | `admin_catalog` |
| `adminPruneArtworkCache` | POST | `/api/v1/admin/artworks/prune-cache` | `catalog.admin.write` | `admin_catalog` |
| `adminGetOwnerArtwork` | GET | `/api/v1/admin/artworks/{artwork_id}` | `catalog.admin.read` | `admin_catalog` |
| `adminUploadArtwork` | POST | `/api/v1/admin/artworks/{owner_kind}/{owner_id}` | `catalog.admin.write` | `admin_catalog` |
| `adminListArtworkExclusions` | GET | `/api/v1/admin/artworks/{owner_kind}/{owner_id}/exclusions` | `catalog.admin.read` | `admin_catalog` |
| `adminRevokeArtworkExclusion` | DELETE | `/api/v1/admin/artworks/{owner_kind}/{owner_id}/exclusions/{exclusion_id}` | `catalog.admin.write` | `admin_catalog` |
| `adminFetchProviderArtwork` | POST | `/api/v1/admin/artworks/{owner_kind}/{owner_id}/fetch` | `catalog.admin.write` | `admin_catalog` |
| `adminGetArtworkIdentity` | GET | `/api/v1/admin/artworks/{owner_kind}/{owner_id}/identity` | `catalog.admin.read` | `admin_catalog` |
| `adminUnlockArtworkPurpose` | DELETE | `/api/v1/admin/artworks/{owner_kind}/{owner_id}/lock` | `catalog.admin.write` | `admin_catalog` |
| `adminLockArtworkPurpose` | POST | `/api/v1/admin/artworks/{owner_kind}/{owner_id}/lock` | `catalog.admin.write` | `admin_catalog` |
| `adminRestoreArtwork` | POST | `/api/v1/admin/artworks/{owner_kind}/{owner_id}/restore` | `catalog.admin.write` | `admin_catalog` |
| `getAuthMailDiagnostics` | GET | `/api/v1/admin/auth/mail-diagnostics` | `interactive-only` | `admin_accounts` |
| `adminGetConfiguration` | GET | `/api/v1/admin/configuration` | `operations.read` | `admin_jobs` |
| `adminUpdatePurgeExtensions` | PUT | `/api/v1/admin/configuration/purge-extensions` | `catalog.admin.write` | `admin_catalog` |
| `adminExportCorrections` | GET | `/api/v1/admin/corrections/export` | `catalog.admin.read` | `admin_catalog` |
| `adminImportCorrections` | POST | `/api/v1/admin/corrections/import` | `catalog.admin.write` | `admin_catalog` |
| `adminGetDoctor` | GET | `/api/v1/admin/doctor` | `operations.read` | `admin_jobs` |
| `adminListDynamicPlaylists` | GET | `/api/v1/admin/dynamic-playlists` | `catalog.admin.read` | `admin_catalog` |
| `adminCreateDynamicPlaylist` | POST | `/api/v1/admin/dynamic-playlists` | `catalog.admin.write` | `admin_catalog` |
| `adminPreviewDynamicPlaylistImport` | POST | `/api/v1/admin/dynamic-playlists/imports/preview` | `catalog.admin.write` | `admin_catalog` |
| `adminApplyDynamicPlaylistImport` | POST | `/api/v1/admin/dynamic-playlists/imports/{plan_id}/apply` | `catalog.admin.write` | `admin_catalog` |
| `adminPreviewDynamicPlaylist` | POST | `/api/v1/admin/dynamic-playlists/preview` | `catalog.admin.read` | `admin_catalog` |
| `adminDeleteDynamicPlaylist` | DELETE | `/api/v1/admin/dynamic-playlists/{playlist_id}` | `catalog.admin.write` | `admin_catalog` |
| `adminGetDynamicPlaylist` | GET | `/api/v1/admin/dynamic-playlists/{playlist_id}` | `catalog.admin.read` | `admin_catalog` |
| `adminUpdateDynamicPlaylist` | PUT | `/api/v1/admin/dynamic-playlists/{playlist_id}` | `catalog.admin.write` | `admin_catalog` |
| `adminSetDynamicPlaylistActive` | PUT | `/api/v1/admin/dynamic-playlists/{playlist_id}/active` | `catalog.admin.write` | `admin_catalog` |
| `adminExportDynamicPlaylistDefinition` | GET | `/api/v1/admin/dynamic-playlists/{playlist_id}/definition` | `catalog.admin.read` | `admin_catalog` |
| `getAdminEditingVocabulary` | GET | `/api/v1/admin/editing/vocabulary` | `catalog.admin.read` | `admin_catalog` |
| `adminGetSidecarInspector` | GET | `/api/v1/admin/ingest/sidecar-inspector` | `interactive-only` | `admin_storage` |
| `adminInspectSidecar` | POST | `/api/v1/admin/ingest/sidecar-inspector/parse` | `interactive-only` | `admin_storage` |
| `adminListJobControls` | GET | `/api/v1/admin/job-controls` | `operations.read` | `admin_jobs` |
| `adminUpdateJobControl` | PUT | `/api/v1/admin/job-controls/{kind}` | `operations.write` | `admin_jobs` |
| `adminListJobSchedules` | GET | `/api/v1/admin/job-schedules` | `operations.read` | `admin_jobs` |
| `adminCreateJobSchedule` | POST | `/api/v1/admin/job-schedules` | `operations.write` | `admin_jobs` |
| `adminRunDueJobSchedules` | POST | `/api/v1/admin/job-schedules/run-due` | `operations.write` | `admin_jobs` |
| `adminDeleteJobSchedule` | DELETE | `/api/v1/admin/job-schedules/{schedule_id}` | `operations.write` | `admin_jobs` |
| `adminUpdateJobSchedule` | PUT | `/api/v1/admin/job-schedules/{schedule_id}` | `operations.write` | `admin_jobs` |
| `adminListJobs` | GET | `/api/v1/admin/jobs` | `operations.read` | `admin_jobs` |
| `enqueueIngest` | POST | `/api/v1/admin/jobs/ingest` | `operations.write` | `admin_jobs` |
| `enqueueNormalize` | POST | `/api/v1/admin/jobs/normalize` | `operations.write` | `admin_jobs` |
| `adminGetJob` | GET | `/api/v1/admin/jobs/{job_id}` | `operations.read` | `admin_jobs` |
| `adminCancelJob` | POST | `/api/v1/admin/jobs/{job_id}/cancel` | `operations.write` | `admin_jobs` |
| `adminJobEvents` | GET | `/api/v1/admin/jobs/{job_id}/events` | `operations.read` | `admin_jobs` |
| `adminUpdateJobProgress` | PUT | `/api/v1/admin/jobs/{job_id}/progress` | `operations.write` | `admin_jobs` |
| `adminRetryJob` | POST | `/api/v1/admin/jobs/{job_id}/retry` | `operations.write` | `admin_jobs` |
| `adminLegacyPreview` | POST | `/api/v1/admin/legacy/preview` | `catalog.admin.write` | `admin_catalog` |
| `adminLegacyReconcile` | POST | `/api/v1/admin/legacy/reconcile` | `catalog.admin.write` | `admin_catalog` |
| `adminLegacyTrackFields` | GET | `/api/v1/admin/legacy/track-fields` | `catalog.admin.read` | `admin_catalog` |
| `adminListLogs` | GET | `/api/v1/admin/logs` | `operations.read` | `admin_jobs` |
| `adminRecordMatchDecision` | POST | `/api/v1/admin/match-decisions` | `catalog.admin.write` | `admin_catalog` |
| `adminListMerges` | GET | `/api/v1/admin/merges` | `catalog.admin.read` | `admin_catalog` |
| `adminGetMerge` | GET | `/api/v1/admin/merges/{merge_id}` | `catalog.admin.read` | `admin_catalog` |
| `adminSplitMerge` | POST | `/api/v1/admin/merges/{merge_id}/split` | `catalog.admin.write` | `admin_catalog` |
| `getMetrics` | GET | `/api/v1/admin/metrics` | `operations.read` | `admin_jobs` |
| `adminSearchMusicbrainzArtists` | GET | `/api/v1/admin/musicbrainz/artists` | `catalog.admin.read` | `admin_catalog` |
| `adminListMusicbrainzArtistReleases` | GET | `/api/v1/admin/musicbrainz/artists/{artist_mbid}/releases` | `catalog.admin.read` | `admin_catalog` |
| `adminMusicbrainzStatus` | GET | `/api/v1/admin/musicbrainz/status` | `operations.read` | `admin_catalog` |
| `adminTriggerMusicbrainzSync` | POST | `/api/v1/admin/musicbrainz/sync` | `operations.write` | `admin_jobs` |
| `adminListNotifications` | GET | `/api/v1/admin/notifications` | `operations.read` | `admin_jobs` |
| `adminTestNotification` | POST | `/api/v1/admin/notifications/test` | `operations.write` | `admin_jobs` |
| `adminNowPlaying` | GET | `/api/v1/admin/now-playing` | `reporting.read` | `admin_reports` |
| `adminListProviderCircuits` | GET | `/api/v1/admin/providers/circuits` | `providers.read` | `admin_providers` |
| `adminResetProviderCircuit` | DELETE | `/api/v1/admin/providers/circuits/{host}` | `providers.write` | `admin_providers` |
| `adminQualityCalibration` | GET | `/api/v1/admin/quality/calibration` | `catalog.admin.read` | `admin_catalog` |
| `adminReassessQuality` | POST | `/api/v1/admin/quality/reassess` | `catalog.admin.write` | `admin_catalog` |
| `adminListReleaseMerges` | GET | `/api/v1/admin/release-merges` | `catalog.admin.read` | `admin_catalog` |
| `adminGetReleaseMerge` | GET | `/api/v1/admin/release-merges/{merge_id}` | `catalog.admin.read` | `admin_catalog` |
| `deleteAdminRelease` | DELETE | `/api/v1/admin/releases/{release_id}` | `catalog.admin.write` | `admin_catalog` |
| `adminUpdateRelease` | PUT | `/api/v1/admin/releases/{release_id}` | `catalog.admin.write` | `admin_catalog` |
| `adminListReleaseAliases` | GET | `/api/v1/admin/releases/{release_id}/aliases` | `catalog.admin.read` | `admin_catalog` |
| `adminCreateReleaseAlias` | POST | `/api/v1/admin/releases/{release_id}/aliases` | `catalog.admin.write` | `admin_catalog` |
| `adminDeleteReleaseAlias` | DELETE | `/api/v1/admin/releases/{release_id}/aliases/{alias_id}` | `catalog.admin.write` | `admin_catalog` |
| `adminUpdateReleaseAlias` | PATCH | `/api/v1/admin/releases/{release_id}/aliases/{alias_id}` | `catalog.admin.write` | `admin_catalog` |
| `adminSetReleaseClassification` | PUT | `/api/v1/admin/releases/{release_id}/classification` | `catalog.admin.write` | `admin_catalog` |
| `adminRepairReleaseFeatures` | POST | `/api/v1/admin/releases/{release_id}/feature-repair` | `catalog.admin.write` | `admin_catalog` |
| `adminReleaseLocks` | GET | `/api/v1/admin/releases/{release_id}/locks` | `catalog.admin.read` | `admin_catalog` |
| `adminReleaseReleaseLock` | DELETE | `/api/v1/admin/releases/{release_id}/locks/{field}` | `catalog.admin.write` | `admin_catalog` |
| `adminSetReleaseLock` | PUT | `/api/v1/admin/releases/{release_id}/locks/{field}` | `catalog.admin.write` | `admin_catalog` |
| `adminMergeRelease` | POST | `/api/v1/admin/releases/{release_id}/merge` | `catalog.admin.write` | `admin_catalog` |
| `adminPreviewReleaseMerge` | POST | `/api/v1/admin/releases/{release_id}/merge/preview` | `catalog.admin.write` | `admin_catalog` |
| `adminLinkReleaseMusicbrainz` | POST | `/api/v1/admin/releases/{release_id}/musicbrainz` | `catalog.admin.write` | `admin_catalog` |
| `adminReportMissingArtistArtwork` | GET | `/api/v1/admin/reports/artists/missing-artwork` | `reporting.read` | `admin_reports` |
| `adminReportCatalog` | GET | `/api/v1/admin/reports/catalog` | `reporting.read` | `admin_reports` |
| `adminReportCompleteness` | GET | `/api/v1/admin/reports/completeness` | `reporting.read` | `admin_reports` |
| `adminReportHighlights` | GET | `/api/v1/admin/reports/highlights` | `reporting.read` | `admin_reports` |
| `adminReportIngestion` | GET | `/api/v1/admin/reports/ingestion` | `reporting.read` | `admin_reports` |
| `adminReportJobs` | GET | `/api/v1/admin/reports/jobs` | `reporting.read` | `admin_reports` |
| `adminReportProviders` | GET | `/api/v1/admin/reports/providers` | `reporting.read` | `admin_reports` |
| `adminReportQuality` | GET | `/api/v1/admin/reports/quality` | `reporting.read` | `admin_reports` |
| `adminReportMissingReleaseArtwork` | GET | `/api/v1/admin/reports/releases/missing-artwork` | `reporting.read` | `admin_reports` |
| `adminListReportSnapshots` | GET | `/api/v1/admin/reports/snapshots` | `reporting.read` | `admin_reports` |
| `adminCaptureReportSnapshot` | POST | `/api/v1/admin/reports/snapshots` | `interactive-only` | `admin_reports` |
| `adminGetReportSnapshot` | GET | `/api/v1/admin/reports/snapshots/{snapshot_id}` | `reporting.read` | `admin_reports` |
| `adminReportStorage` | GET | `/api/v1/admin/reports/storage` | `reporting.read` | `admin_reports` |
| `adminListReviews` | GET | `/api/v1/admin/reviews` | `catalog.admin.read` | `admin_catalog` |
| `adminBulkDeleteReviews` | POST | `/api/v1/admin/reviews/bulk-delete` | `interactive-only` | `admin_catalog` |
| `adminGetReview` | GET | `/api/v1/admin/reviews/{review_id}` | `catalog.admin.read` | `admin_catalog` |
| `adminResolveReview` | POST | `/api/v1/admin/reviews/{review_id}/resolve` | `catalog.admin.write` | `admin_catalog` |
| `adminListStorageAssets` | GET | `/api/v1/admin/storage/assets` | `interactive-only` | `admin_storage` |
| `adminGetStorageAsset` | GET | `/api/v1/admin/storage/assets/{asset_id}` | `interactive-only` | `admin_storage` |
| `adminMoveAsset` | POST | `/api/v1/admin/storage/assets/{asset_id}/move` | `interactive-only` | `admin_storage` |
| `adminEnqueueStorageMove` | POST | `/api/v1/admin/storage/assets/{asset_id}/move-jobs` | `interactive-only` | `admin_storage` |
| `adminQuarantineAsset` | POST | `/api/v1/admin/storage/assets/{asset_id}/quarantine` | `interactive-only` | `admin_storage` |
| `adminReleaseAssetQuarantine` | POST | `/api/v1/admin/storage/assets/{asset_id}/release-quarantine` | `interactive-only` | `admin_storage` |
| `adminBrowseInbound` | GET | `/api/v1/admin/storage/inbound` | `interactive-only` | `admin_storage` |
| `adminInboundAction` | POST | `/api/v1/admin/storage/inbound/actions` | `interactive-only` | `admin_storage` |
| `adminBrowseInboundReviews` | GET | `/api/v1/admin/storage/inbound/reviews` | `interactive-only` | `admin_storage` |
| `adminListStorageVolumes` | GET | `/api/v1/admin/storage/volumes` | `interactive-only` | `admin_storage` |
| `adminGetStorageVolumeDetail` | GET | `/api/v1/admin/storage/volumes/{volume_id}` | `interactive-only` | `admin_storage` |
| `adminUpdateStorageVolume` | PUT | `/api/v1/admin/storage/volumes/{volume_id}` | `interactive-only` | `admin_storage` |
| `deleteAdminTrack` | DELETE | `/api/v1/admin/tracks/{track_id}` | `catalog.admin.write` | `admin_catalog` |
| `adminUpdateTrack` | PUT | `/api/v1/admin/tracks/{track_id}` | `catalog.admin.write` | `admin_catalog` |
| `adminReleaseTrackAsset` | DELETE | `/api/v1/admin/tracks/{track_id}/asset-lock` | `catalog.admin.write` | `admin_catalog` |
| `adminLockTrackAsset` | PUT | `/api/v1/admin/tracks/{track_id}/asset-lock` | `catalog.admin.write` | `admin_catalog` |
| `adminReplaceTrackCredits` | PUT | `/api/v1/admin/tracks/{track_id}/credits` | `catalog.admin.write` | `admin_catalog` |
| `setTrackGenres` | PUT | `/api/v1/admin/tracks/{track_id}/genres` | `catalog.admin.write` | `admin_catalog` |
| `adminTrackLocks` | GET | `/api/v1/admin/tracks/{track_id}/locks` | `catalog.admin.read` | `admin_catalog` |
| `adminReleaseTrackLock` | DELETE | `/api/v1/admin/tracks/{track_id}/locks/{field}` | `catalog.admin.write` | `admin_catalog` |
| `adminSetTrackLock` | PUT | `/api/v1/admin/tracks/{track_id}/locks/{field}` | `catalog.admin.write` | `admin_catalog` |
| `adminMergeTrack` | POST | `/api/v1/admin/tracks/{track_id}/merge` | `catalog.admin.write` | `admin_catalog` |
| `adminSetPreferredAsset` | POST | `/api/v1/admin/tracks/{track_id}/preferred` | `catalog.admin.write` | `admin_catalog` |
| `adminTrackQuality` | GET | `/api/v1/admin/tracks/{track_id}/quality` | `catalog.admin.read` | `admin_catalog` |
| `adminTrackTags` | GET | `/api/v1/admin/tracks/{track_id}/tags` | `catalog.admin.read` | `admin_catalog` |
| `adminWriteTrackTags` | POST | `/api/v1/admin/tracks/{track_id}/tags/write` | `catalog.admin.write` | `admin_catalog` |
