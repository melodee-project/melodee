# Administrative operation coverage — native API 1.16.0

Generated from `melodee admin coverage` against the pinned 1.16.0 artifact: **159** of **328** operations are administrative. Every row has a reviewed named command path; `admin api` is only the last-resort typed dispatch.

| Operation | Method | Path | Scope | CLI command | Live | Limitations |
|---|---|---|---|---|---|---|
| `listAdminAccounts` | GET | `/api/v1/admin/accounts` | — (interactive session) | `admin accounts list ...` | verified (C6 live) |  |
| `listAdminAccountInvitations` | GET | `/api/v1/admin/accounts/invitations` | — (interactive session) | `admin accounts invitations ...` | not exercised |  |
| `createAdminAccountInvitation` | POST | `/api/v1/admin/accounts/invitations` | — (interactive session) | `admin accounts invite --display-name NAME --out FILE --yes` | not exercised |  |
| `cancelAdminAccountInvitation` | DELETE | `/api/v1/admin/accounts/invitations/{invitation_id}` | — (interactive session) | `admin accounts cancel-invitation ID --yes` | not exercised |  |
| `getAdminAccount` | GET | `/api/v1/admin/accounts/{account_id}` | — (interactive session) | `admin accounts show ID` | verified (C6 live) |  |
| `updateAdminAccount` | PUT | `/api/v1/admin/accounts/{account_id}` | — (interactive session) | `admin accounts update ID --display-name NAME --yes` | not exercised | requires admin_accounts and recent interactive authentication; avatar bytes are bounded to the server-configured artwork maximum |
| `deleteAdminAccountAvatar` | DELETE | `/api/v1/admin/accounts/{account_id}/avatar` | — (interactive session) | `admin accounts avatar-delete ID --yes` | not exercised | requires admin_accounts and recent interactive authentication; avatar bytes are bounded to the server-configured artwork maximum |
| `getAdminAccountAvatar` | GET | `/api/v1/admin/accounts/{account_id}/avatar` | — (interactive session) | `admin accounts avatar-show ID --out FILE` | not exercised | requires admin_accounts and recent interactive authentication; avatar bytes are bounded to the server-configured artwork maximum |
| `uploadAdminAccountAvatar` | POST | `/api/v1/admin/accounts/{account_id}/avatar` | — (interactive session) | `admin accounts avatar-upload ID --file ... --yes` | not exercised | requires admin_accounts and recent interactive authentication; avatar bytes are bounded to the server-configured artwork maximum |
| `revokeAdminAccountCapability` | DELETE | `/api/v1/admin/accounts/{account_id}/capabilities/{capability}` | — (interactive session) | `admin accounts revoke ID ... --yes` | verified (C6 live) |  |
| `grantAdminAccountCapability` | PUT | `/api/v1/admin/accounts/{account_id}/capabilities/{capability}` | — (interactive session) | `admin accounts grant ID ... --yes` | verified (C6 live) |  |
| `reissueAdminAccountInvitation` | POST | `/api/v1/admin/accounts/{account_id}/invitations` | — (interactive session) | `admin accounts reinvite ID --out FILE [--expires-in-hours N] --yes` | not exercised |  |
| `adminGetAccountProfile` | GET | `/api/v1/admin/accounts/{account_id}/profile` | — (interactive session) | `admin accounts profile ID ...` | not exercised |  |
| `revokeAdminAccountSessions` | DELETE | `/api/v1/admin/accounts/{account_id}/sessions` | — (interactive session) | `admin accounts revoke-sessions ID --yes` | verified (C6 live) |  |
| `setAdminAccountStatus` | PUT | `/api/v1/admin/accounts/{account_id}/status` | — (interactive session) | `admin accounts status ID ... --yes` | verified (C6 live) |  |
| `adminListArtistMerges` | GET | `/api/v1/admin/artist-merges` | `catalog.admin.read` | `admin catalog artist merges ...` | mock-verified |  |
| `adminGetArtistMerge` | GET | `/api/v1/admin/artist-merges/{merge_id}` | `catalog.admin.read` | `admin catalog artist merge-show ID` | mock-verified |  |
| `adminDeleteArtistRelationship` | DELETE | `/api/v1/admin/artist-relationships/{relationship_id}` | `catalog.admin.write` | `admin catalog artist relationship-delete ID --yes` | not exercised |  |
| `adminUpdateArtistRelationship` | PATCH | `/api/v1/admin/artist-relationships/{relationship_id}` | `catalog.admin.write` | `admin catalog artist relationship-update ID ...` | not exercised |  |
| `deleteAdminArtist` | DELETE | `/api/v1/admin/artists/{artist_id}` | `catalog.admin.write` | `admin catalog artist delete ID [--delete-releases] --yes` | not exercised | permanent deletion; the optional cascade is explicit and shared Tracks are detached, not deleted |
| `adminUpdateArtist` | PUT | `/api/v1/admin/artists/{artist_id}` | `catalog.admin.write` | `admin catalog artist update ID --revision N ... --yes` | not exercised |  |
| `adminListArtistAliases` | GET | `/api/v1/admin/artists/{artist_id}/aliases` | `catalog.admin.read` | `admin catalog artist alias-list ID ...` | not exercised |  |
| `adminCreateArtistAlias` | POST | `/api/v1/admin/artists/{artist_id}/aliases` | `catalog.admin.write` | `admin catalog artist alias ID ...` | verified (C6 live) |  |
| `adminDeleteArtistAlias` | DELETE | `/api/v1/admin/artists/{artist_id}/aliases/{alias_id}` | `catalog.admin.write` | `admin catalog artist alias-delete ID ALIAS --yes` | not exercised |  |
| `adminUpdateArtistAlias` | PATCH | `/api/v1/admin/artists/{artist_id}/aliases/{alias_id}` | `catalog.admin.write` | `admin catalog artist alias-update ID ALIAS ... --yes` | not exercised |  |
| `adminArtistArtworkSummary` | GET | `/api/v1/admin/artists/{artist_id}/artwork-summary` | `catalog.admin.read` | `admin artwork artist-summary ID ...` | not exercised |  |
| `adminArtistLocks` | GET | `/api/v1/admin/artists/{artist_id}/locks` | `catalog.admin.read` | `admin catalog artist locks ID` | verified (C6 live) |  |
| `adminReleaseArtistLock` | DELETE | `/api/v1/admin/artists/{artist_id}/locks/{field}` | `catalog.admin.write` | `admin catalog artist unlock ID FIELD` | verified (C6 live) |  |
| `adminSetArtistLock` | PUT | `/api/v1/admin/artists/{artist_id}/locks/{field}` | `catalog.admin.write` | `admin catalog artist lock ID FIELD ...` | verified (C6 live) |  |
| `adminMergeArtist` | POST | `/api/v1/admin/artists/{artist_id}/merge` | `catalog.admin.write` | `admin catalog artist merge ID --target-artist-id ID --reason ... --mappings-file FILE --yes` | mock-verified | one explicit mapping is required per live source Release; targetReleaseId null moves the Release under the target Artist; apply is audit-reasoned and journaled |
| `adminPreviewArtistMerge` | POST | `/api/v1/admin/artists/{artist_id}/merge/preview` | `catalog.admin.write` | `admin catalog artist merge-preview ID --target-artist-id ID` | mock-verified | one explicit mapping is required per live source Release; targetReleaseId null moves the Release under the target Artist; apply is audit-reasoned and journaled |
| `adminListArtistRelationships` | GET | `/api/v1/admin/artists/{artist_id}/relationships` | `catalog.admin.read` | `admin catalog artist relationships ID ...` | not exercised |  |
| `adminCreateArtistRelationship` | POST | `/api/v1/admin/artists/{artist_id}/relationships` | `catalog.admin.write` | `admin catalog artist relationship-create ID ...` | not exercised |  |
| `adminSearchArtworkAlternatives` | POST | `/api/v1/admin/artwork-alternatives` | `catalog.admin.write` | `admin artwork alternatives KIND ID --purpose ... --yes` | not exercised |  |
| `adminPreviewArtworkAlternative` | GET | `/api/v1/admin/artwork-alternatives/{candidate_id}/preview` | `catalog.admin.read` | `admin artwork alternative-preview ID --out FILE` | not exercised |  |
| `adminSelectArtworkAlternative` | POST | `/api/v1/admin/artwork-alternatives/{candidate_id}/select` | `catalog.admin.write` | `admin artwork alternative-select ID ... --yes` | not exercised |  |
| `adminGetArtworkAlternativeRequest` | GET | `/api/v1/admin/artwork-alternatives/{request_id}` | `catalog.admin.read` | `admin artwork alternative-status ID` | not exercised |  |
| `adminListArtworkProviders` | GET | `/api/v1/admin/artwork-providers` | `catalog.admin.read` | `admin artwork providers` | not exercised |  |
| `adminListArtworkSearches` | GET | `/api/v1/admin/artwork-searches` | `catalog.admin.read` | `admin artwork searches` | not exercised |  |
| `adminSubmitArtworkSearch` | POST | `/api/v1/admin/artwork-searches` | `catalog.admin.write` | `admin artwork find ... --yes` | not exercised |  |
| `adminPreviewNightlyArtwork` | GET | `/api/v1/admin/artwork-searches/nightly-preview` | `catalog.admin.read` | `admin artwork nightly-preview` | not exercised |  |
| `adminRunNightlyArtwork` | POST | `/api/v1/admin/artwork-searches/nightly-run` | `catalog.admin.write` | `admin artwork nightly-run --yes` | not exercised |  |
| `adminPreviewArtworkSearch` | POST | `/api/v1/admin/artwork-searches/preview` | `catalog.admin.write` | `admin artwork preview ...` | not exercised |  |
| `adminGetArtworkSearch` | GET | `/api/v1/admin/artwork-searches/{search_id}` | `catalog.admin.read` | `admin artwork search-show ID ...` | not exercised |  |
| `adminCancelArtworkSearch` | POST | `/api/v1/admin/artwork-searches/{search_id}/cancel` | `catalog.admin.write` | `admin artwork search-cancel ID --yes` | not exercised |  |
| `adminListOwnerArtworks` | GET | `/api/v1/admin/artworks` | `catalog.admin.read` | `admin artwork owners ...` | not exercised |  |
| `adminPruneArtwork` | POST | `/api/v1/admin/artworks/prune` | `catalog.admin.write` | `admin artwork prune --yes` | verified (C6 live) |  |
| `adminPruneArtworkCache` | POST | `/api/v1/admin/artworks/prune-cache` | `catalog.admin.write` | `admin artwork prune-cache --max-bytes ... --yes` | verified (C6 live) |  |
| `adminGetOwnerArtwork` | GET | `/api/v1/admin/artworks/{artwork_id}` | `catalog.admin.read` | `admin artwork owner-show ID` | not exercised |  |
| `adminUploadArtwork` | POST | `/api/v1/admin/artworks/{owner_kind}/{owner_id}` | `catalog.admin.write` | `admin artwork upload KIND ID --file ... --yes` | verified (C6 live) | raw JPEG/PNG/WebP body of 1 byte..the server-configured artwork maximum; decoded dimensions are server-bounded to 12,000 px and 80,000,000 pixels |
| `adminListArtworkExclusions` | GET | `/api/v1/admin/artworks/{owner_kind}/{owner_id}/exclusions` | `catalog.admin.read` | `admin artwork exclusions KIND ID` | not exercised |  |
| `adminRevokeArtworkExclusion` | DELETE | `/api/v1/admin/artworks/{owner_kind}/{owner_id}/exclusions/{exclusion_id}` | `catalog.admin.write` | `admin artwork revoke-exclusion KIND ID ... --yes` | not exercised |  |
| `adminFetchProviderArtwork` | POST | `/api/v1/admin/artworks/{owner_kind}/{owner_id}/fetch` | `catalog.admin.write` | `admin artwork fetch KIND ID --url ... --yes` | verified (C6 live) | public HTTPS image URLs are fetched with SSRF bounds; loopback hosts require an explicit provider allowlist; real provider-host qualification is external |
| `adminGetArtworkIdentity` | GET | `/api/v1/admin/artworks/{owner_kind}/{owner_id}/identity` | `catalog.admin.read` | `admin artwork identity KIND ID` | not exercised |  |
| `adminUnlockArtworkPurpose` | DELETE | `/api/v1/admin/artworks/{owner_kind}/{owner_id}/lock` | `catalog.admin.write` | `admin artwork unlock KIND ID ... --yes` | not exercised |  |
| `adminLockArtworkPurpose` | POST | `/api/v1/admin/artworks/{owner_kind}/{owner_id}/lock` | `catalog.admin.write` | `admin artwork lock KIND ID ... --yes` | not exercised |  |
| `adminRestoreArtwork` | POST | `/api/v1/admin/artworks/{owner_kind}/{owner_id}/restore` | `catalog.admin.write` | `admin artwork restore KIND ID ... --yes` | not exercised |  |
| `getAuthMailDiagnostics` | GET | `/api/v1/admin/auth/mail-diagnostics` | — (interactive session) | `admin mail-diagnostics` | not exercised |  |
| `adminGetConfiguration` | GET | `/api/v1/admin/configuration` | `operations.read` | `admin configuration` | mock-verified |  |
| `adminExportCorrections` | GET | `/api/v1/admin/corrections/export` | `catalog.admin.read` | `admin catalog corrections export` | verified (C6 live) |  |
| `adminImportCorrections` | POST | `/api/v1/admin/corrections/import` | `catalog.admin.write` | `admin catalog corrections import FILE [--apply --yes]` | verified (C6 live) |  |
| `adminGetDoctor` | GET | `/api/v1/admin/doctor` | `operations.read` | `admin doctor` | mock-verified |  |
| `adminListDynamicPlaylists` | GET | `/api/v1/admin/dynamic-playlists` | `catalog.admin.read` | `playlist list --scope catalog ...` | not exercised |  |
| `adminCreateDynamicPlaylist` | POST | `/api/v1/admin/dynamic-playlists` | `catalog.admin.write` | `playlist create --scope catalog ...` | not exercised |  |
| `adminPreviewDynamicPlaylistImport` | POST | `/api/v1/admin/dynamic-playlists/imports/preview` | `catalog.admin.write` | `playlist import FILE --format definition --scope catalog --preview` | not exercised |  |
| `adminApplyDynamicPlaylistImport` | POST | `/api/v1/admin/dynamic-playlists/imports/{plan_id}/apply` | `catalog.admin.write` | `playlist import --format definition --scope catalog --plan ID --apply ...` | not exercised |  |
| `adminPreviewDynamicPlaylist` | POST | `/api/v1/admin/dynamic-playlists/preview` | `catalog.admin.read` | `playlist preview --file FILE --scope catalog ...` | not exercised |  |
| `adminDeleteDynamicPlaylist` | DELETE | `/api/v1/admin/dynamic-playlists/{playlist_id}` | `catalog.admin.write` | `playlist delete ID --revision N --yes` | not exercised |  |
| `adminGetDynamicPlaylist` | GET | `/api/v1/admin/dynamic-playlists/{playlist_id}` | `catalog.admin.read` | `playlist show ID --scope catalog` | not exercised |  |
| `adminUpdateDynamicPlaylist` | PUT | `/api/v1/admin/dynamic-playlists/{playlist_id}` | `catalog.admin.write` | `playlist update ID --scope catalog ...` | not exercised |  |
| `adminSetDynamicPlaylistActive` | PUT | `/api/v1/admin/dynamic-playlists/{playlist_id}/active` | `catalog.admin.write` | `playlist activate ID --revision N --scope catalog` | not exercised |  |
| `adminExportDynamicPlaylistDefinition` | GET | `/api/v1/admin/dynamic-playlists/{playlist_id}/definition` | `catalog.admin.read` | `playlist export ID --format definition --scope catalog` | not exercised |  |
| `getAdminEditingVocabulary` | GET | `/api/v1/admin/editing/vocabulary` | `catalog.admin.read` | `admin catalog vocabulary` | not exercised |  |
| `adminGetSidecarInspector` | GET | `/api/v1/admin/ingest/sidecar-inspector` | — (interactive session) | `admin ingest sidecar-inspector` | not exercised |  |
| `adminInspectSidecar` | POST | `/api/v1/admin/ingest/sidecar-inspector/parse` | — (interactive session) | `admin ingest sidecar-inspect FILE` | not exercised |  |
| `adminListJobControls` | GET | `/api/v1/admin/job-controls` | `operations.read` | `admin jobs controls` | verified (C6 live) |  |
| `adminUpdateJobControl` | PUT | `/api/v1/admin/job-controls/{kind}` | `operations.write` | `admin jobs control KIND ...` | verified (C6 live) |  |
| `adminListJobSchedules` | GET | `/api/v1/admin/job-schedules` | `operations.read` | `admin jobs schedules` | verified (C6 live) |  |
| `adminCreateJobSchedule` | POST | `/api/v1/admin/job-schedules` | `operations.write` | `admin jobs schedule-create ...` | verified (C6 live) |  |
| `adminRunDueJobSchedules` | POST | `/api/v1/admin/job-schedules/run-due` | `operations.write` | `admin jobs run-due` | verified (C6 live) |  |
| `adminDeleteJobSchedule` | DELETE | `/api/v1/admin/job-schedules/{schedule_id}` | `operations.write` | `admin jobs schedule-delete ID --yes` | verified (C6 live) | retirement is idempotent, hides the schedule from active listings and retains occurrence/job history |
| `adminUpdateJobSchedule` | PUT | `/api/v1/admin/job-schedules/{schedule_id}` | `operations.write` | `admin jobs schedule-update ID ...` | verified (C6 live) |  |
| `adminListJobs` | GET | `/api/v1/admin/jobs` | `operations.read` | `admin jobs list ...` | verified (C6 live) |  |
| `enqueueIngest` | POST | `/api/v1/admin/jobs/ingest` | `operations.write` | `admin jobs enqueue-ingest VOLUME ...` | verified (C6 live) | requires an active volume and a safety-checked inbound path |
| `enqueueNormalize` | POST | `/api/v1/admin/jobs/normalize` | `operations.write` | `admin jobs enqueue-normalize VOLUME ...` | verified (C6 live) | requires an active volume and a safety-checked inbound path |
| `adminGetJob` | GET | `/api/v1/admin/jobs/{job_id}` | `operations.read` | `admin jobs show ID` | verified (C6 live) | job ids come from schedules/worker state; no job-list endpoint is published |
| `adminCancelJob` | POST | `/api/v1/admin/jobs/{job_id}/cancel` | `operations.write` | `admin jobs cancel ID --reason ... --yes` | verified (C6 live) | job ids come from schedules/worker state; no job-list endpoint is published |
| `adminJobEvents` | GET | `/api/v1/admin/jobs/{job_id}/events` | `operations.read` | `admin jobs events ID \| admin jobs watch ID` | verified (C6 live) | job ids come from schedules/worker state; no job-list endpoint is published |
| `adminUpdateJobProgress` | PUT | `/api/v1/admin/jobs/{job_id}/progress` | `operations.write` | `admin jobs progress ID ...` | verified (C6 live) | job ids come from schedules/worker state; no job-list endpoint is published |
| `adminRetryJob` | POST | `/api/v1/admin/jobs/{job_id}/retry` | `operations.write` | `admin jobs retry ID --reason ...` | verified (C6 live) | job ids come from schedules/worker state; no job-list endpoint is published |
| `adminLegacyPreview` | POST | `/api/v1/admin/legacy/preview` | `catalog.admin.write` | `admin catalog legacy preview FILE` | verified (C6 live) | bounded no-write preview/reconcile only |
| `adminLegacyReconcile` | POST | `/api/v1/admin/legacy/reconcile` | `catalog.admin.write` | `admin catalog legacy reconcile FILE` | verified (C6 live) | bounded no-write preview/reconcile only |
| `adminLegacyTrackFields` | GET | `/api/v1/admin/legacy/track-fields` | `catalog.admin.read` | `admin catalog legacy track-fields` | verified (C6 live) |  |
| `adminRecordMatchDecision` | POST | `/api/v1/admin/match-decisions` | `catalog.admin.write` | `admin catalog match-decision ...` | verified (C6 live) |  |
| `adminListMerges` | GET | `/api/v1/admin/merges` | `catalog.admin.read` | `admin catalog merges ...` | not exercised |  |
| `adminGetMerge` | GET | `/api/v1/admin/merges/{merge_id}` | `catalog.admin.read` | `admin catalog merge-show ID` | not exercised |  |
| `adminSplitMerge` | POST | `/api/v1/admin/merges/{merge_id}/split` | `catalog.admin.write` | `admin catalog split MERGE ... --yes` | verified (C6 live) |  |
| `getMetrics` | GET | `/api/v1/admin/metrics` | `operations.read` | `admin metrics` | verified (C6 live) |  |
| `adminListNotifications` | GET | `/api/v1/admin/notifications` | `operations.read` | `admin notifications list` | verified (C6 live) | requires operations.read/write plus the admin_jobs capability |
| `adminTestNotification` | POST | `/api/v1/admin/notifications/test` | `operations.write` | `admin notifications test --yes` | verified (C6 live) | requires operations.read/write plus the admin_jobs capability |
| `adminNowPlaying` | GET | `/api/v1/admin/now-playing` | `reporting.read` | `admin now-playing ...` | not exercised |  |
| `adminListProviderCircuits` | GET | `/api/v1/admin/providers/circuits` | `providers.read` | `admin providers circuits` | verified (C6 live) |  |
| `adminResetProviderCircuit` | DELETE | `/api/v1/admin/providers/circuits/{host}` | `providers.write` | `admin providers reset HOST --yes` | verified (C6 live) | public HTTPS image URLs are fetched with SSRF bounds; loopback hosts require an explicit provider allowlist; real provider-host qualification is external |
| `adminQualityCalibration` | GET | `/api/v1/admin/quality/calibration` | `catalog.admin.read` | `admin catalog quality calibration` | verified (C6 live) |  |
| `adminReassessQuality` | POST | `/api/v1/admin/quality/reassess` | `catalog.admin.write` | `admin catalog quality reassess` | verified (C6 live) |  |
| `adminListReleaseMerges` | GET | `/api/v1/admin/release-merges` | `catalog.admin.read` | `admin catalog release merges ...` | mock-verified |  |
| `adminGetReleaseMerge` | GET | `/api/v1/admin/release-merges/{merge_id}` | `catalog.admin.read` | `admin catalog release merge-show ID` | mock-verified |  |
| `deleteAdminRelease` | DELETE | `/api/v1/admin/releases/{release_id}` | `catalog.admin.write` | `admin catalog release delete ID [--delete-tracks] --yes` | not exercised | permanent deletion; the optional cascade is explicit and shared Tracks are detached, not deleted |
| `adminUpdateRelease` | PUT | `/api/v1/admin/releases/{release_id}` | `catalog.admin.write` | `admin catalog release update ID --revision N ... --yes` | not exercised |  |
| `adminListReleaseAliases` | GET | `/api/v1/admin/releases/{release_id}/aliases` | `catalog.admin.read` | `admin catalog release alias-list ID ...` | not exercised |  |
| `adminCreateReleaseAlias` | POST | `/api/v1/admin/releases/{release_id}/aliases` | `catalog.admin.write` | `admin catalog release alias-add ID ... --yes` | not exercised |  |
| `adminDeleteReleaseAlias` | DELETE | `/api/v1/admin/releases/{release_id}/aliases/{alias_id}` | `catalog.admin.write` | `admin catalog release alias-delete ID ALIAS --yes` | not exercised |  |
| `adminUpdateReleaseAlias` | PATCH | `/api/v1/admin/releases/{release_id}/aliases/{alias_id}` | `catalog.admin.write` | `admin catalog release alias-update ID ALIAS ... --yes` | not exercised |  |
| `adminSetReleaseClassification` | PUT | `/api/v1/admin/releases/{release_id}/classification` | `catalog.admin.write` | `admin catalog release classify ID ... --yes` | verified (C6 live) |  |
| `adminRepairReleaseFeatures` | POST | `/api/v1/admin/releases/{release_id}/feature-repair` | `catalog.admin.write` | `admin catalog release feature-repair ID --yes` | mock-verified | repairs featured-artist title normalization for one Release and records a journal entry per changed Track |
| `adminReleaseLocks` | GET | `/api/v1/admin/releases/{release_id}/locks` | `catalog.admin.read` | `admin catalog release locks ID` | verified (C6 live) |  |
| `adminReleaseReleaseLock` | DELETE | `/api/v1/admin/releases/{release_id}/locks/{field}` | `catalog.admin.write` | `admin catalog release unlock ID FIELD` | verified (C6 live) |  |
| `adminSetReleaseLock` | PUT | `/api/v1/admin/releases/{release_id}/locks/{field}` | `catalog.admin.write` | `admin catalog release lock ID FIELD ...` | verified (C6 live) |  |
| `adminMergeRelease` | POST | `/api/v1/admin/releases/{release_id}/merge` | `catalog.admin.write` | `admin catalog release merge ID --target-release-id ID --preview-fingerprint HEX --reason ... --yes` | mock-verified | standalone Release merge requires the target Release and the preview fingerprint from a fresh preview; apply is audit-reasoned and journaled |
| `adminPreviewReleaseMerge` | POST | `/api/v1/admin/releases/{release_id}/merge/preview` | `catalog.admin.write` | `admin catalog release merge-preview ID --target-release-id ID` | mock-verified | standalone Release merge requires the target Release and the preview fingerprint from a fresh preview; apply is audit-reasoned and journaled |
| `adminReportMissingArtistArtwork` | GET | `/api/v1/admin/reports/artists/missing-artwork` | `reporting.read` | `admin reports missing-artist-artwork ...` | mock-verified |  |
| `adminReportCatalog` | GET | `/api/v1/admin/reports/catalog` | `reporting.read` | `admin reports catalog` | verified (C6 live) |  |
| `adminReportCompleteness` | GET | `/api/v1/admin/reports/completeness` | `reporting.read` | `admin reports completeness` | not exercised |  |
| `adminReportIngestion` | GET | `/api/v1/admin/reports/ingestion` | `reporting.read` | `admin reports ingestion` | verified (C6 live) | inclusive epoch-ms range defaults to 30 days, maximum 366 days; IANA timezone defaults to UTC and invalid zones are 422 |
| `adminReportJobs` | GET | `/api/v1/admin/reports/jobs` | `reporting.read` | `admin reports jobs` | verified (C6 live) |  |
| `adminReportProviders` | GET | `/api/v1/admin/reports/providers` | `reporting.read` | `admin reports providers` | verified (C6 live) |  |
| `adminReportQuality` | GET | `/api/v1/admin/reports/quality` | `reporting.read` | `admin reports quality` | verified (C6 live) |  |
| `adminReportMissingReleaseArtwork` | GET | `/api/v1/admin/reports/releases/missing-artwork` | `reporting.read` | `admin reports missing-release-artwork ...` | mock-verified |  |
| `adminListReportSnapshots` | GET | `/api/v1/admin/reports/snapshots` | `reporting.read` | `admin reports snapshots` | verified (C6 live) |  |
| `adminCaptureReportSnapshot` | POST | `/api/v1/admin/reports/snapshots` | — (interactive session) | `admin reports capture --kind KIND` | verified (C6 live) |  |
| `adminGetReportSnapshot` | GET | `/api/v1/admin/reports/snapshots/{snapshot_id}` | `reporting.read` | `admin reports snapshot ID` | verified (C6 live) |  |
| `adminReportStorage` | GET | `/api/v1/admin/reports/storage` | `reporting.read` | `admin reports storage` | verified (C6 live) |  |
| `adminListReviews` | GET | `/api/v1/admin/reviews` | `catalog.admin.read` | `admin catalog reviews` | verified (C6 live) | live-verified with one open fixture review; real review-queue scale is external |
| `adminBulkDeleteReviews` | POST | `/api/v1/admin/reviews/bulk-delete` | — (interactive session) | `admin catalog reviews-delete ID ... --yes` | mock-verified |  |
| `adminGetReview` | GET | `/api/v1/admin/reviews/{review_id}` | `catalog.admin.read` | `admin catalog review-show ID` | verified (C6 live) |  |
| `adminResolveReview` | POST | `/api/v1/admin/reviews/{review_id}/resolve` | `catalog.admin.write` | `admin catalog review-resolve ID ... --yes` | verified (C6 live) |  |
| `adminListStorageAssets` | GET | `/api/v1/admin/storage/assets` | — (interactive session) | `admin storage assets ...` | verified (C6 live) |  |
| `adminGetStorageAsset` | GET | `/api/v1/admin/storage/assets/{asset_id}` | — (interactive session) | `admin storage asset ID` | not exercised |  |
| `adminMoveAsset` | POST | `/api/v1/admin/storage/assets/{asset_id}/move` | — (interactive session) | `admin storage move ASSET --target-volume-id ... --yes` | verified (C6 live) | live-verified with two loopback-mounted volumes and a synthetic asset; real NAS/mount-loss qualification is external |
| `adminEnqueueStorageMove` | POST | `/api/v1/admin/storage/assets/{asset_id}/move-jobs` | — (interactive session) | `admin storage enqueue-move ASSET ... --yes` | verified (C6 live) | live-verified with two loopback-mounted volumes and a synthetic asset; real NAS/mount-loss qualification is external |
| `adminQuarantineAsset` | POST | `/api/v1/admin/storage/assets/{asset_id}/quarantine` | — (interactive session) | `admin storage quarantine ASSET --yes` | verified (C6 live) |  |
| `adminReleaseAssetQuarantine` | POST | `/api/v1/admin/storage/assets/{asset_id}/release-quarantine` | — (interactive session) | `admin storage release ASSET` | verified (C6 live) |  |
| `adminBrowseInbound` | GET | `/api/v1/admin/storage/inbound` | — (interactive session) | `admin storage inbound --volume ...` | verified (C6 live) |  |
| `adminInboundAction` | POST | `/api/v1/admin/storage/inbound/actions` | — (interactive session) | `admin storage inbound-action --volume ... --path ... --action retry\|ignore\|unignore\|metadata` | not exercised |  |
| `adminBrowseInboundReviews` | GET | `/api/v1/admin/storage/inbound/reviews` | — (interactive session) | `admin storage inbound-reviews --volume ...` | mock-verified |  |
| `adminListStorageVolumes` | GET | `/api/v1/admin/storage/volumes` | — (interactive session) | `admin storage volumes` | verified (C6 live) |  |
| `adminGetStorageVolumeDetail` | GET | `/api/v1/admin/storage/volumes/{volume_id}` | — (interactive session) | `admin storage show ID` | mock-verified |  |
| `adminUpdateStorageVolume` | PUT | `/api/v1/admin/storage/volumes/{volume_id}` | — (interactive session) | `admin storage volume-update ID ... --yes` | verified (C6 live) |  |
| `deleteAdminTrack` | DELETE | `/api/v1/admin/tracks/{track_id}` | `catalog.admin.write` | `admin catalog track delete ID --yes` | not exercised | permanent deletion; the optional cascade is explicit and shared Tracks are detached, not deleted |
| `adminUpdateTrack` | PUT | `/api/v1/admin/tracks/{track_id}` | `catalog.admin.write` | `admin catalog track update ID --revision N [--title ...] --yes` | not exercised |  |
| `adminReleaseTrackAsset` | DELETE | `/api/v1/admin/tracks/{track_id}/asset-lock` | `catalog.admin.write` | `admin catalog track asset-unlock ID` | verified (C6 live) |  |
| `adminLockTrackAsset` | PUT | `/api/v1/admin/tracks/{track_id}/asset-lock` | `catalog.admin.write` | `admin catalog track asset-lock ID ...` | verified (C6 live) |  |
| `adminReplaceTrackCredits` | PUT | `/api/v1/admin/tracks/{track_id}/credits` | `catalog.admin.write` | `admin catalog track credits ID --revision N --credits-file FILE --yes` | not exercised |  |
| `setTrackGenres` | PUT | `/api/v1/admin/tracks/{track_id}/genres` | `catalog.admin.write` | `admin catalog track genres ID ... --yes` | verified (C6 live) |  |
| `adminTrackLocks` | GET | `/api/v1/admin/tracks/{track_id}/locks` | `catalog.admin.read` | `admin catalog track locks ID` | verified (C6 live) |  |
| `adminReleaseTrackLock` | DELETE | `/api/v1/admin/tracks/{track_id}/locks/{field}` | `catalog.admin.write` | `admin catalog track unlock ID FIELD` | verified (C6 live) |  |
| `adminSetTrackLock` | PUT | `/api/v1/admin/tracks/{track_id}/locks/{field}` | `catalog.admin.write` | `admin catalog track lock ID FIELD ...` | verified (C6 live) |  |
| `adminMergeTrack` | POST | `/api/v1/admin/tracks/{track_id}/merge` | `catalog.admin.write` | `admin catalog track merge ID ... --yes` | verified (C6 live) |  |
| `adminSetPreferredAsset` | POST | `/api/v1/admin/tracks/{track_id}/preferred` | `catalog.admin.write` | `admin catalog track preferred ID ... --yes` | verified (C6 live) |  |
| `adminTrackQuality` | GET | `/api/v1/admin/tracks/{track_id}/quality` | `catalog.admin.read` | `admin catalog track quality ID` | verified (C6 live) |  |
| `adminTrackTags` | GET | `/api/v1/admin/tracks/{track_id}/tags` | `catalog.admin.read` | `admin catalog track tags ID [--membership-id ID]` | not exercised |  |
| `adminWriteTrackTags` | POST | `/api/v1/admin/tracks/{track_id}/tags/write` | `catalog.admin.write` | `admin catalog track write-tags ID --revision N [--membership-id ID] --yes` | not exercised |  |
