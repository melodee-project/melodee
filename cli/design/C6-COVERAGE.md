# Administrative operation coverage — native API 1.0.1

Generated from `melodee admin coverage` against the pinned 1.0.1 artifact: **89** of **199** operations are administrative. Every row has a reviewed named command path; `admin api` is only the last-resort typed dispatch.

| Operation | Method | Path | Scope | CLI command | Live | Limitations |
|---|---|---|---|---|---|---|
| `listAdminAccounts` | GET | `/api/v1/admin/accounts` | `operations.read` | `admin accounts list ...` | verified (C6 live) |  |
| `listAdminAccountInvitations` | GET | `/api/v1/admin/accounts/invitations` | `operations.read` | `admin accounts invitations ...` | not exercised |  |
| `createAdminAccountInvitation` | POST | `/api/v1/admin/accounts/invitations` | `operations.write` | `admin accounts invite --display-name NAME --out FILE --yes` | not exercised |  |
| `cancelAdminAccountInvitation` | DELETE | `/api/v1/admin/accounts/invitations/{invitation_id}` | `operations.write` | `admin accounts cancel-invitation ID --yes` | not exercised |  |
| `getAdminAccount` | GET | `/api/v1/admin/accounts/{account_id}` | `operations.read` | `admin accounts show ID` | verified (C6 live) |  |
| `revokeAdminAccountCapability` | DELETE | `/api/v1/admin/accounts/{account_id}/capabilities/{capability}` | `operations.write` | `admin accounts revoke ID ... --yes` | verified (C6 live) |  |
| `grantAdminAccountCapability` | PUT | `/api/v1/admin/accounts/{account_id}/capabilities/{capability}` | `operations.write` | `admin accounts grant ID ... --yes` | verified (C6 live) |  |
| `revokeAdminAccountSessions` | DELETE | `/api/v1/admin/accounts/{account_id}/sessions` | `operations.write` | `admin accounts revoke-sessions ID --yes` | verified (C6 live) |  |
| `setAdminAccountStatus` | PUT | `/api/v1/admin/accounts/{account_id}/status` | `operations.write` | `admin accounts status ID ... --yes` | verified (C6 live) |  |
| `adminUpdateArtist` | PUT | `/api/v1/admin/artists/{artist_id}` | `catalog.admin.write` | `admin catalog artist update ID --revision N ... --yes` | not exercised |  |
| `adminCreateArtistAlias` | POST | `/api/v1/admin/artists/{artist_id}/aliases` | `catalog.admin.write` | `admin catalog artist alias ID ...` | verified (C6 live) |  |
| `adminArtistLocks` | GET | `/api/v1/admin/artists/{artist_id}/locks` | `catalog.admin.read` | `admin catalog artist locks ID` | verified (C6 live) |  |
| `adminReleaseArtistLock` | DELETE | `/api/v1/admin/artists/{artist_id}/locks/{field}` | `catalog.admin.write` | `admin catalog artist unlock ID FIELD` | verified (C6 live) |  |
| `adminSetArtistLock` | PUT | `/api/v1/admin/artists/{artist_id}/locks/{field}` | `catalog.admin.write` | `admin catalog artist lock ID FIELD ...` | verified (C6 live) |  |
| `adminListOwnerArtworks` | GET | `/api/v1/admin/artworks` | `catalog.admin.read` | `admin artwork owners ...` | not exercised |  |
| `adminPruneArtwork` | POST | `/api/v1/admin/artworks/prune` | `catalog.admin.write` | `admin artwork prune --yes` | verified (C6 live) |  |
| `adminPruneArtworkCache` | POST | `/api/v1/admin/artworks/prune-cache` | `catalog.admin.write` | `admin artwork prune-cache --max-bytes ... --yes` | verified (C6 live) |  |
| `adminGetOwnerArtwork` | GET | `/api/v1/admin/artworks/{artwork_id}` | `catalog.admin.read` | `admin artwork owner-show ID` | not exercised |  |
| `adminUploadArtwork` | POST | `/api/v1/admin/artworks/{owner_kind}/{owner_id}` | `catalog.admin.write` | `admin artwork upload KIND ID --file ... --yes` | verified (C6 live) | raw JPEG/PNG body of 1 byte..10 MiB; decoded dimensions are server-bounded to 12,000 px and 80,000,000 pixels |
| `adminFetchProviderArtwork` | POST | `/api/v1/admin/artworks/{owner_kind}/{owner_id}/fetch` | `catalog.admin.write` | `admin artwork fetch KIND ID --url ... --yes` | verified (C6 live) | live-verified with a loopback allowlisted provider host; real provider-host qualification is external |
| `adminExportCorrections` | GET | `/api/v1/admin/corrections/export` | `catalog.admin.read` | `admin catalog corrections export` | verified (C6 live) |  |
| `adminImportCorrections` | POST | `/api/v1/admin/corrections/import` | `catalog.admin.write` | `admin catalog corrections import FILE [--apply --yes]` | verified (C6 live) |  |
| `getAdminEditingVocabulary` | GET | `/api/v1/admin/editing/vocabulary` | `catalog.admin.read` | `admin catalog vocabulary` | not exercised |  |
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
| `adminJobEvents` | GET | `/api/v1/admin/jobs/{job_id}/events` | `operations.read` | `admin jobs events ID | admin jobs watch ID` | verified (C6 live) | job ids come from schedules/worker state; no job-list endpoint is published |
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
| `adminListProviderCircuits` | GET | `/api/v1/admin/providers/circuits` | `providers.read` | `admin providers circuits` | verified (C6 live) |  |
| `adminResetProviderCircuit` | DELETE | `/api/v1/admin/providers/circuits/{host}` | `providers.write` | `admin providers reset HOST --yes` | verified (C6 live) | live-verified with a loopback allowlisted provider host; real provider-host qualification is external |
| `adminQualityCalibration` | GET | `/api/v1/admin/quality/calibration` | `catalog.admin.read` | `admin catalog quality calibration` | verified (C6 live) |  |
| `adminReassessQuality` | POST | `/api/v1/admin/quality/reassess` | `catalog.admin.write` | `admin catalog quality reassess` | verified (C6 live) |  |
| `adminUpdateRelease` | PUT | `/api/v1/admin/releases/{release_id}` | `catalog.admin.write` | `admin catalog release update ID --revision N ... --yes` | not exercised |  |
| `adminSetReleaseClassification` | PUT | `/api/v1/admin/releases/{release_id}/classification` | `catalog.admin.write` | `admin catalog release classify ID ... --yes` | verified (C6 live) |  |
| `adminReleaseLocks` | GET | `/api/v1/admin/releases/{release_id}/locks` | `catalog.admin.read` | `admin catalog release locks ID` | verified (C6 live) |  |
| `adminReleaseReleaseLock` | DELETE | `/api/v1/admin/releases/{release_id}/locks/{field}` | `catalog.admin.write` | `admin catalog release unlock ID FIELD` | verified (C6 live) |  |
| `adminSetReleaseLock` | PUT | `/api/v1/admin/releases/{release_id}/locks/{field}` | `catalog.admin.write` | `admin catalog release lock ID FIELD ...` | verified (C6 live) |  |
| `adminReportCatalog` | GET | `/api/v1/admin/reports/catalog` | `reporting.read` | `admin reports catalog` | verified (C6 live) |  |
| `adminReportIngestion` | GET | `/api/v1/admin/reports/ingestion` | `reporting.read` | `admin reports ingestion` | verified (C6 live) | inclusive epoch-ms range defaults to 30 days, maximum 366 days; IANA timezone defaults to UTC and invalid zones are 422 |
| `adminReportJobs` | GET | `/api/v1/admin/reports/jobs` | `reporting.read` | `admin reports jobs` | verified (C6 live) |  |
| `adminReportProviders` | GET | `/api/v1/admin/reports/providers` | `reporting.read` | `admin reports providers` | verified (C6 live) |  |
| `adminReportQuality` | GET | `/api/v1/admin/reports/quality` | `reporting.read` | `admin reports quality` | verified (C6 live) |  |
| `adminListReportSnapshots` | GET | `/api/v1/admin/reports/snapshots` | `reporting.read` | `admin reports snapshots` | verified (C6 live) |  |
| `adminCaptureReportSnapshot` | POST | `/api/v1/admin/reports/snapshots` | `operations.write` | `admin reports capture --kind KIND` | verified (C6 live) |  |
| `adminGetReportSnapshot` | GET | `/api/v1/admin/reports/snapshots/{snapshot_id}` | `reporting.read` | `admin reports snapshot ID` | verified (C6 live) |  |
| `adminReportStorage` | GET | `/api/v1/admin/reports/storage` | `reporting.read` | `admin reports storage` | verified (C6 live) |  |
| `adminListReviews` | GET | `/api/v1/admin/reviews` | `catalog.admin.read` | `admin catalog reviews` | verified (C6 live) | live-verified with one open fixture review; real review-queue scale is external |
| `adminGetReview` | GET | `/api/v1/admin/reviews/{review_id}` | `catalog.admin.read` | `admin catalog review-show ID` | verified (C6 live) |  |
| `adminResolveReview` | POST | `/api/v1/admin/reviews/{review_id}/resolve` | `catalog.admin.write` | `admin catalog review-resolve ID ... --yes` | verified (C6 live) |  |
| `adminListStorageAssets` | GET | `/api/v1/admin/storage/assets` | `operations.read` | `admin storage assets ...` | verified (C6 live) |  |
| `adminGetStorageAsset` | GET | `/api/v1/admin/storage/assets/{asset_id}` | `operations.read` | `admin storage asset ID` | not exercised |  |
| `adminMoveAsset` | POST | `/api/v1/admin/storage/assets/{asset_id}/move` | `operations.write` | `admin storage move ASSET --target-volume-id ... --yes` | verified (C6 live) | live-verified with two loopback-mounted volumes and a synthetic asset; real NAS/mount-loss qualification is external |
| `adminEnqueueStorageMove` | POST | `/api/v1/admin/storage/assets/{asset_id}/move-jobs` | `operations.write` | `admin storage enqueue-move ASSET ... --yes` | verified (C6 live) | live-verified with two loopback-mounted volumes and a synthetic asset; real NAS/mount-loss qualification is external |
| `adminQuarantineAsset` | POST | `/api/v1/admin/storage/assets/{asset_id}/quarantine` | `operations.write` | `admin storage quarantine ASSET --yes` | verified (C6 live) |  |
| `adminReleaseAssetQuarantine` | POST | `/api/v1/admin/storage/assets/{asset_id}/release-quarantine` | `operations.write` | `admin storage release ASSET` | verified (C6 live) |  |
| `adminBrowseInbound` | GET | `/api/v1/admin/storage/inbound` | `operations.read` | `admin storage inbound --volume ...` | verified (C6 live) |  |
| `adminListStorageVolumes` | GET | `/api/v1/admin/storage/volumes` | `operations.read` | `admin storage volumes` | verified (C6 live) |  |
| `adminUpdateStorageVolume` | PUT | `/api/v1/admin/storage/volumes/{volume_id}` | `operations.write` | `admin storage volume-update ID ... --yes` | verified (C6 live) |  |
| `adminUpdateTrack` | PUT | `/api/v1/admin/tracks/{track_id}` | `catalog.admin.write` | `admin catalog track update ID --revision N --title ... --yes` | not exercised |  |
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

Notes:

- The matrix is validated by the gate: every published administrative operation has a named CLI command path (no generic `admin api` fallback) and every row keeps the published scope.
- Live status reflects positive exercise in the disposable suite with synthetic fixtures; newly added catalog-editing, invitation, merge, artwork and storage-detail commands are covered by deterministic loopback mock tests (positive request shape, confirmation-before-request, and 403 scope/capability mapping). Real-scale/provider/NAS/review-queue qualification remains external.
- `adminListNotifications`/`adminTestNotification` now require `operations.read|write` plus the `admin_jobs` capability under the current authorization table.
