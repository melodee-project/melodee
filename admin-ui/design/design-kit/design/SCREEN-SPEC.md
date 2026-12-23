# Screen inventory and API operation mapping

Design kit v1.0.0 · 2026-11-30 historical visual baseline. The kit retains 63 visual references; the current inventory has 76 entries (74 product/action views plus 2 design-only boards), including 13 post-baseline screens with no design-kit render. `Core` means UI scope, not production qualification. `Design-only` is a pattern, not a route. All operation IDs are reconciled to the current pinned OpenAPI `1.7.0` artifact; do not infer a route from the historical illustrations.

| ID | Route / state | Scope | Operation IDs |
|---|---|---|---|
| [overview](../preview/overview.html) | `/` | Core | `healthz`, `getCapabilities`, `adminReportCatalog`, `adminReportJobs`, `adminReportStorage`, `adminReportQuality`, `adminReportIngestion`, `adminListJobs`, `adminListNotifications`, `adminListProviderCircuits` |
| [search](../preview/search.html) | `/search?q=tidal+forms` | Core | `search`, `getTrack`, `getRelease` |
| [tracks](../preview/tracks.html) | `/library/tracks` | Core | `listTracks`, `search`, `getTrack`, `adminReportCatalog` |
| [track-detail](../preview/track-detail.html) | `/library/tracks/:trackId` | Core | `getTrack`, `adminListStorageAssets`, `adminTrackQuality`, `adminTrackLocks`, `adminSetPreferredAsset`, `setTrackGenres`, `adminMergeTrack`, `listGenres`, `adminUpdateTrack`, `adminTrackTags`, `adminWriteTrackTags`, `adminReplaceTrackCredits`, `deleteAdminTrack` |
| [artists](../preview/artists.html) | `/library/artists` | Core | `listArtists`, `search`, `adminArtistLocks`, `adminCreateArtistAlias`, `adminReportCatalog` |
| [artist-detail](../preview/artist-detail.html) | `/library/artists/:artistId` | Core | `listArtists`, `search`, `adminArtistLocks`, `adminSetArtistLock`, `adminReleaseArtistLock`, `adminCreateArtistAlias`, `adminRecordMatchDecision`, `getArtist`, `adminUpdateArtist`, `deleteAdminArtist`, `adminListArtistRelationships`, `adminCreateArtistRelationship`, `adminUpdateArtistRelationship`, `adminDeleteArtistRelationship` |
| `artist-merge` | `/library/artists/:artistId` (dialog action) | Core | `getArtist`, `search`, `adminPreviewArtistMerge`, `adminMergeArtist` |
| `artist-merges` | `/library/artist-merges` | Core | `adminListArtistMerges`, `adminGetArtistMerge` |
| [releases](../preview/releases.html) | `/library/releases` | Core | `listReleases`, `search`, `getRelease`, `adminReportCatalog` |
| [release-detail](../preview/release-detail.html) | `/library/releases/:releaseId` | Core | `getRelease`, `adminSetReleaseClassification`, `adminReleaseLocks`, `adminSetReleaseLock`, `adminReleaseReleaseLock`, `adminUploadArtwork` |
| [virtual-releases](../preview/virtual-releases.html) | `/library/releases/virtual` | Core / limited | `listReleases`, `getRelease`, `search` |
| [reviews](../preview/reviews.html) | `/corrections/reviews` | Core | `adminListReviews`, `adminGetReview`, `adminReportQuality`, `adminBulkDeleteReviews` |
| [review-detail](../preview/review-detail.html) | `/corrections/reviews/:reviewId` | Core | `adminGetReview`, `adminRecordMatchDecision`, `adminResolveReview`, `adminTrackLocks` |
| [metadata-locks](../preview/metadata-locks.html) | `/corrections/locks/:entityKind/:entityId` | Core | `adminTrackLocks`, `adminSetTrackLock`, `adminReleaseTrackLock`, `adminLockTrackAsset`, `adminReleaseTrackAsset`, `adminReleaseLocks`, `adminSetReleaseLock`, `adminReleaseReleaseLock`, `adminArtistLocks`, `adminSetArtistLock`, `adminReleaseArtistLock` |
| [merge-track](../preview/merge-track.html) | `/corrections/merge?source=:trackId` | Core | `adminGetReview`, `getTrack`, `adminMergeTrack` |
| [split-merge](../preview/split-merge.html) | `/corrections/split?mergeId=:mergeId` | Core | `adminSplitMerge`, `adminExportCorrections`, `adminListMerges`, `adminGetMerge` |
| [track-quality](../preview/track-quality.html) | `/library/tracks/:trackId/quality` | Core | `adminTrackQuality`, `adminReassessQuality`, `adminQualityCalibration`, `getTrack` |
| [correction-transfer](../preview/correction-transfer.html) | `/corrections/transfer` | Core | `adminExportCorrections`, `adminImportCorrections` |
| [inbound](../preview/inbound.html) | `/ingest/inbound` | Core | `adminBrowseInbound`, `adminListStorageVolumes`, `enqueueIngest` |
| [jobs](../preview/jobs.html) | `/operations/jobs` | Core | `adminListJobs`, `adminGetJob`, `adminJobEvents`, `adminCancelJob`, `adminRetryJob`, `enqueueIngest`, `enqueueNormalize`, `adminReportJobs` |
| [job-detail](../preview/job-detail.html) | `/operations/jobs/:jobId` | Core | `adminListJobs`, `adminGetJob`, `adminJobEvents`, `adminCancelJob`, `adminRetryJob` |
| [enqueue-ingest](../preview/enqueue-ingest.html) | `/ingest/new` | Core | `adminBrowseInbound`, `adminListStorageVolumes`, `enqueueIngest` |
| [enqueue-normalize](../preview/enqueue-normalize.html) | `/ingest/normalize` | Core | `enqueueNormalize`, `adminBrowseInbound`, `adminListStorageVolumes` |
| [file-inspector](../preview/file-inspector.html) | `/ingest/file-inspector` | Core | `adminGetSidecarInspector`, `adminInspectSidecar` |
| [cancel-job](../preview/cancel-job.html) | `/operations/jobs/:jobId?action=cancel` | Core | `adminCancelJob`, `adminRetryJob`, `adminGetJob` |
| [job-controls](../preview/job-controls.html) | `/operations/job-controls` | Core | `adminListJobControls`, `adminUpdateJobControl` |
| [schedules](../preview/schedules.html) | `/operations/schedules` | Core | `adminListJobSchedules`, `adminCreateJobSchedule`, `adminUpdateJobSchedule`, `adminDeleteJobSchedule`, `adminRunDueJobSchedules` |
| [schedule-editor](../preview/schedule-editor.html) | `/operations/schedules/new` | Core | `adminCreateJobSchedule`, `adminUpdateJobSchedule`, `adminListJobSchedules` |
| [retire-schedule](../preview/retire-schedule.html) | `/operations/schedules/:scheduleId?action=retire` | Core | `adminDeleteJobSchedule`, `adminListJobSchedules` |
| [storage-volumes](../preview/storage-volumes.html) | `/storage/volumes` | Core | `adminListStorageVolumes`, `adminUpdateStorageVolume`, `adminReportStorage` |
| [volume-editor](../preview/volume-editor.html) | `/storage/volumes/:volumeId` | Core | `adminListStorageVolumes`, `adminUpdateStorageVolume` |
| [storage-assets](../preview/storage-assets.html) | `/storage/assets` | Core | `adminListStorageAssets`, `getTrack` |
| [asset-detail](../preview/asset-detail.html) | `/storage/assets/:assetId` | Core | `adminListStorageAssets`, `adminEnqueueStorageMove`, `adminMoveAsset`, `adminQuarantineAsset`, `adminReleaseAssetQuarantine`, `adminSetPreferredAsset`, `adminGetStorageAsset` |
| [move-asset](../preview/move-asset.html) | `/storage/assets/:assetId?action=move` | Core | `adminEnqueueStorageMove`, `adminListStorageVolumes`, `adminListStorageAssets` |
| [quarantine-asset](../preview/quarantine-asset.html) | `/storage/assets/:assetId?action=quarantine` | Core | `adminQuarantineAsset`, `adminReleaseAssetQuarantine`, `adminListStorageAssets` |
| [artwork](../preview/artwork.html) | `/library/artwork/:ownerKind/:ownerId` | Core | `adminUploadArtwork`, `adminFetchProviderArtwork`, `getArtworkVariant`, `adminPruneArtwork`, `adminPruneArtworkCache`, `adminListOwnerArtworks`, `adminGetOwnerArtwork` |
| [artwork-prune](../preview/artwork-prune.html) | `/library/artwork/maintenance` | Core | `adminPruneArtwork`, `adminPruneArtworkCache` |
| [report-catalog](../preview/report-catalog.html) | `/reports/catalog` | Core | `adminReportCatalog`, `adminCaptureReportSnapshot` |
| [report-ingestion](../preview/report-ingestion.html) | `/reports/ingestion` | Core | `adminReportIngestion` |
| [report-storage](../preview/report-storage.html) | `/reports/storage` | Core | `adminReportStorage`, `adminCaptureReportSnapshot` |
| [report-quality](../preview/report-quality.html) | `/reports/quality` | Core | `adminReportQuality`, `adminQualityCalibration`, `adminCaptureReportSnapshot` |
| [report-providers](../preview/report-providers.html) | `/reports/providers` | Core | `adminReportProviders`, `adminCaptureReportSnapshot` |
| [report-jobs](../preview/report-jobs.html) | `/reports/jobs` | Core | `adminReportJobs`, `adminCaptureReportSnapshot` |
| `report-release-missing-artwork` | `/reports/releases/missing-artwork` | Core | `adminReportMissingReleaseArtwork` |
| `report-artist-missing-artwork` | `/reports/artists/missing-artwork` | Core | `adminReportMissingArtistArtwork` |
| `now-playing` | `/reports/now-playing` | Core | `adminNowPlaying` |
| [report-snapshots](../preview/report-snapshots.html) | `/reports/snapshots` | Core | `adminListReportSnapshots`, `adminCaptureReportSnapshot`, `adminGetReportSnapshot` |
| [report-snapshot-detail](../preview/report-snapshot-detail.html) | `/reports/snapshots/:snapshotId` | Core | `adminGetReportSnapshot`, `adminListReportSnapshots` |
| [accounts](../preview/accounts.html) | `/access/accounts` | Core | `listAdminAccounts`, `getAdminAccount`, `setAdminAccountStatus`, `grantAdminAccountCapability`, `revokeAdminAccountCapability`, `revokeAdminAccountSessions`, `listAdminAccountInvitations`, `createAdminAccountInvitation`, `cancelAdminAccountInvitation`, `reissueAdminAccountInvitation`, `updateAdminAccount`, `uploadAdminAccountAvatar` |
| [account-detail](../preview/account-detail.html) | `/access/accounts/:accountId` | Core | `getAdminAccount`, `setAdminAccountStatus`, `grantAdminAccountCapability`, `revokeAdminAccountCapability`, `revokeAdminAccountSessions` |
| `account-profile` | `/access/accounts/:accountId/profile` | Core | `adminGetAccountProfile`, `getProfile` |
| [account-action](../preview/account-action.html) | `/access/accounts/:accountId?action=disable` | Core | `setAdminAccountStatus`, `grantAdminAccountCapability`, `revokeAdminAccountCapability`, `revokeAdminAccountSessions` |
| [devices](../preview/devices.html) | `/access/devices` | Core / limited | `listSessions`, `revokeOtherSessions`, `revokeSession`, `getAuthCapabilities`, `describeDeviceAuthorization`, `logoutSession` |
| [session-revoke](../preview/session-revoke.html) | `/access/devices?action=revoke` | Core | `revokeOtherSessions`, `revokeSession`, `listSessions` |
| [automation-credentials](../preview/automation-credentials.html) | `/integrations/automation` | Core | `listAutomationTokens`, `issueAutomationToken`, `revokeAutomationToken` |
| [automation-issue](../preview/automation-issue.html) | `/integrations/automation/new` | Core | `issueAutomationToken`, `listAutomationTokens`, `getAuthCapabilities` |
| [credential-issued](../preview/credential-issued.html) | `/integrations/automation?state=issued` | Core | `issueAutomationToken` |
| [credential-revoke](../preview/credential-revoke.html) | `/integrations/credentials/:credentialId?action=revoke` | Core | `revokeAutomationToken`, `revokeCompatibilityCredential` |
| [compat-credentials](../preview/compat-credentials.html) | `/access/compatibility` | Core | `listCompatibilityCredentials`, `createCompatibilityCredential`, `revokeCompatibilityCredential` |
| [provider-circuits](../preview/provider-circuits.html) | `/integrations/providers` | Core | `adminListProviderCircuits`, `adminResetProviderCircuit`, `adminReportProviders` |
| [notifications](../preview/notifications.html) | `/system/notifications` | Core | `adminListNotifications`, `adminTestNotification` |
| [notification-test](../preview/notification-test.html) | `/system/notifications?action=test` | Core | `adminTestNotification` |
| [notification-preferences](../preview/notification-preferences.html) | `/settings/notifications` | Core / personal | `getNotificationSubscriptions`, `setNotificationSubscriptions`, `listInboxNotifications`, `markNotificationRead`, `markAllNotificationsRead` |
| [legacy](../preview/legacy.html) | `/system/legacy` | Core | `adminLegacyTrackFields`, `adminLegacyPreview`, `adminLegacyReconcile` |
| [legacy-reconcile](../preview/legacy-reconcile.html) | `/system/legacy/reconcile` | Core | `adminLegacyReconcile`, `adminLegacyPreview` |
| [system](../preview/system.html) | `/system/status` | Core | `healthz`, `getCapabilities`, `getAuthCapabilities`, `getMetrics`, `getOpenApi` |
| `doctor` | `/system/doctor` | Core | `adminGetDoctor` |
| `configuration` | `/system/configuration` | Core | `adminGetConfiguration` |
| [appearance](../preview/appearance.html) | `/settings/appearance` | Local |  |
| [auth-handoff](../preview/auth-handoff.html) | `—` | Superseded |  |
| [states](../preview/states.html) | `—` | Design-only |  |
| [components](../preview/components.html) | `—` | Design-only |  |
| `dynamic-playlists` | `/library/playlists` | Core | `adminListDynamicPlaylists`, `listDynamicPlaylistDefinitions`, `adminSetDynamicPlaylistActive`, `setDynamicPlaylistActive`, `adminDeleteDynamicPlaylist`, `retirePlaylist`, `adminExportDynamicPlaylistDefinition`, `exportDynamicPlaylistDefinition`, `createPlaylistEvaluation`, `getPlaylistEvaluation`, `deletePlaylistEvaluation`, `exportPlaylistEvaluationSnapshot` |
| `dynamic-playlist-detail` | `/library/playlists/:playlistId` | Core | `getPlaylistMetadata`, `createPlaylistEvaluation`, `getPlaylistEvaluation`, `deletePlaylistEvaluation`, `exportPlaylistEvaluationSnapshot`, `adminSetDynamicPlaylistActive`, `setDynamicPlaylistActive`, `adminDeleteDynamicPlaylist`, `retirePlaylist`, `adminExportDynamicPlaylistDefinition`, `exportDynamicPlaylistDefinition` |
| `dynamic-playlist-editor` | `/library/playlists/:playlistId/edit` | Core | `listMqlFields`, `validateMql`, `adminCreateDynamicPlaylist`, `createDynamicPlaylistDefinition`, `adminGetDynamicPlaylist`, `getPlaylistMetadata`, `adminUpdateDynamicPlaylist`, `updatePlaylist`, `adminPreviewDynamicPlaylist`, `previewDynamicPlaylist`, `deletePlaylistEvaluation` |
| `dynamic-playlist-import` | `/library/playlists/import` | Core | `adminPreviewDynamicPlaylistImport`, `previewDynamicPlaylistImport`, `adminApplyDynamicPlaylistImport`, `applyDynamicPlaylistImport` |
| `dynamic-playlist-rating-sharing` | `/library/playlists?action=sharing` | Core | `getCommunityPlaylistSharing`, `setCommunityPlaylistSharing` |

## Per-screen mandatory behavior

### overview — Dashboard Overview
- Route: `/` · scope: **Core**
- Purpose: System health, ingest activity, and catalog status at a glance.
- Visual references: [light](../mockups/light/overview.png) · [dark](../mockups/dark/overview.png) · [HTML](../preview/overview.html).
- Contract and interaction rule: Do not synthesize uptime, latency, storage utilization, alerts or audit feed. Separate permission failures from zero; chart is ingestion rollup, not a fabricated historical library count.
- Required states: loading, ready, empty where applicable, recoverable read error, permission denied, stale data, validation/conflict for mutations. Preserve route, selected record, and filters on recoverable failures.

### search — Search results
- Route: `/search?q=tidal+forms` · scope: **Core**
- Purpose: Search across canonical Tracks, Artists and Releases.
- Visual references: [light](../mockups/light/search.png) · [dark](../mockups/dark/search.png) · [HTML](../preview/search.html).
- Contract and interaction rule: Query and limit only; facets must not silently filter beyond returned scope. Context columns require detail enrichment; otherwise show —.
- Required states: loading, ready, empty where applicable, recoverable read error, permission denied, stale data, validation/conflict for mutations. Preserve route, selected record, and filters on recoverable failures.

### tracks — Library · Tracks
- Route: `/library/tracks` · scope: **Core**
- Purpose: Canonical Tracks are the primary catalog records. Release membership is context.
- Visual references: [light](../mockups/light/tracks.png) · [dark](../mockups/dark/tracks.png) · [HTML](../preview/tracks.html).
- Contract and interaction rule: Native list only limit/cursor; use search for title/artist. Detail-derived columns not guaranteed; use unavailable, not fabricated join. No full-list arbitrary sort/filter until contract supports it.
- Required states: loading, ready, empty where applicable, recoverable read error, permission denied, stale data, validation/conflict for mutations. Preserve route, selected record, and filters on recoverable failures.

### track-detail — Track · Tidal Forms
- Route: `/library/tracks/:trackId` · scope: **Core**
- Purpose: Inspect canonical identity, Release memberships, preferred media and editorial controls.
- Visual references: [light](../mockups/light/track-detail.png) · [dark](../mockups/dark/track-detail.png) · [HTML](../preview/track-detail.html).
- Contract and interaction rule: Use the actual TrackDetail schema. The Curation tab edits Track/Release fields with revision checks; the Media tags panel previews and rewrites the deterministic tag projection; delete is a capability-gated catalog cascade with typed confirmation. Playback is the approved admin audio preview only; no qualified play is fabricated.
- Required states: loading, ready, empty where applicable, recoverable read error, permission denied, stale data, validation/conflict for mutations. Preserve route, selected record, and filters on recoverable failures.

### artists — Library · Artists
- Route: `/library/artists` · scope: **Core**
- Purpose: Browse canonical Artist identities and curated aliases.
- Visual references: [light](../mockups/light/artists.png) · [dark](../mockups/dark/artists.png) · [HTML](../preview/artists.html).
- Contract and interaction rule: Use the list response for the list with its server-side `sort` (`artist` or `created`) and `direction`; the default is most recently created first. Show the returned Created timestamp and open detail by id. Do not invent relationship counts that the API does not return.
- Required states: loading, ready, empty where applicable, recoverable read error, permission denied, stale data, validation/conflict for mutations. Preserve route, selected record, and filters on recoverable failures.

### artist-detail — Artist · Blue District
- Route: `/library/artists/:artistId` · scope: **Core**
- Purpose: Manage canonical Artist name evidence, aliases, locks and relationships.
- Visual references: [light](../mockups/light/artist-detail.png) · [dark](../mockups/dark/artist-detail.png) · [HTML](../preview/artist-detail.html).
- Contract and interaction rule: Loads `getArtist`; aliases, releases, locks and relationships are returned by the API. Create alias, scoped match decision, relationship verify/reject/remove, edit and delete are guarded. Merge is the separate ADR-0074 action below.
- Required states: loading, ready, empty where applicable, recoverable read error, permission denied, stale data, validation/conflict for mutations. Preserve route, selected record, and filters on recoverable failures.

### artist-merge — Merge artist
- Route: `/library/artists/:artistId` (dialog action; no URL state) · scope: **Core**
- Purpose: Merge one Artist into another with explicit Release mapping (ADR-0074).
- Visual references: none yet (post-baseline screen; implementation coverage in `design/evidence/implementation/screen-coverage.md`).
- Contract and interaction rule: Search a distinct live target, map every source Release to a target Release or a plain move, require a reason and the exact phrase `MERGE <first 8 of the source id>`. Target metadata/primary artwork win, same-title/same-position Tracks resolve by preferred-audio quality, different-title position conflicts append as additions, and the source Artist plus absorbed Releases are hard-deleted with no redirect. Show the saved report; never present it as a restore.
- Required states: loading, ready, empty where applicable, recoverable read error, permission denied, stale data, validation/conflict for mutations. Preserve route, selected record, and filters on recoverable failures.

### artist-merges — Artist merges
- Route: `/library/artist-merges` · scope: **Core**
- Purpose: Inspect saved one-way Artist merge reports.
- Visual references: none yet (post-baseline screen; implementation coverage in `design/evidence/implementation/screen-coverage.md`).
- Contract and interaction rule: List `adminListArtistMerges` with cursor paging and read a selected `adminGetArtistMerge`. The report is audit evidence: it records the source/target identities, actor, reason, Release mapping and counts, and cannot undo the merge.
- Required states: loading, ready, empty where applicable, recoverable read error, permission denied, stale data, validation/conflict for mutations. Preserve route, selected record, and filters on recoverable failures.

### releases — Library · Releases
- Route: `/library/releases` · scope: **Core**
- Purpose: Browse canonical Releases and inspect their Track memberships.
- Visual references: [light](../mockups/light/releases.png) · [dark](../mockups/dark/releases.png) · [HTML](../preview/releases.html).
- Contract and interaction rule: Use the list response for the list with its server-side `sort` (`updated` default, `created`, `mainArtist`, `release` or `originalYear`) and `direction`; show the returned Created and Updated timestamps. Original year stays stable; no codec at Release level unless derived from actual assets.
- Required states: loading, ready, empty where applicable, recoverable read error, permission denied, stale data, validation/conflict for mutations. Preserve route, selected record, and filters on recoverable failures.

### release-detail — Release · Tidal Forms
- Route: `/library/releases/:releaseId` · scope: **Core**
- Purpose: Canonical Release metadata, Track membership and classification.
- Visual references: [light](../mockups/light/release-detail.png) · [dark](../mockups/dark/release-detail.png) · [HTML](../preview/release-detail.html).
- Contract and interaction rule: Classification enum and revision from current generated contract/domain; display labels mapped, not raw guessed values.
- Required states: loading, ready, empty where applicable, recoverable read error, permission denied, stale data, validation/conflict for mutations. Preserve route, selected record, and filters on recoverable failures.

### virtual-releases — Library · Virtual Releases
- Route: `/library/releases/virtual` · scope: **Core / limited**
- Purpose: Inspect release references without duplicating audio files.
- Visual references: [light](../mockups/light/virtual-releases.png) · [dark](../mockups/dark/virtual-releases.png) · [HTML](../preview/virtual-releases.html).
- Contract and interaction rule: No separate Virtual Release endpoint verified; filter on returned results only. No direct arbitrary create/membership editor unless API adds operation.
- Required states: loading, ready, empty where applicable, recoverable read error, permission denied, stale data, validation/conflict for mutations. Preserve route, selected record, and filters on recoverable failures.

### dynamic-playlists — Dynamic Playlists
- Route: `/library/playlists` · scope: **Core** · requires `admin_catalog`
- Purpose: Catalog templates (default), My playlists and Shared with me, filtered and paged by the server.
- Visual references: none; implemented from the Operations tokens with the same table, tabs, chips and state blocks as other Library lists.
- Contract and interaction rule: Catalog uses `adminListDynamicPlaylists`; My/Shared use `listDynamicPlaylistDefinitions?view=mine|shared`. Server filters own the result; the UI never downloads all definitions or evaluates a row to populate counts. Search is debounced 300 ms, superseded reads are aborted and any filter change resets the cursor. Row actions follow the server permissions object. Shared hides inactive/private controls. A legacy policy is labeled; `entryCount` is never shown as a dynamic result count.
- Required states: loading, ready, no definitions (with New/Import where permitted), no filter matches (Clear filters), inactive-only empty, service failure with retry, stale read. Desktop table and narrow stacked cards expose the same data and actions.

### dynamic-playlist-detail — Dynamic Playlist · Definition
- Route: `/library/playlists/:playlistId` · scope: **Core**
- Purpose: Metadata-first definition review with an explicit bounded evaluation preview and distinct snapshot export.
- Visual references: none; Operations panels, chips, key/value rows and table.
- Contract and interaction rule: Reading metadata never executes MQL. Preview calls `createPlaylistEvaluation` for an active saved definition or the draft preview route for an inactive one, defaults to explicit selection, and explains the automatic-exclusions mode. Result pages reuse the evaluation id; Next/Previous never start a new shuffle. Refresh cancels the old session and starts a new one; random order is labeled "New shuffle". Expiry, privacy, revision or canonical invalidation keeps the explanation and requires explicit refresh. An empty community result explains the opt-in population; unknown duration is not zero. Legacy policy offers the editor upgrade instead of an empty Track table. Snapshot export labels "Static snapshot of N evaluated Tracks" and uses `.playlist-snapshot.json`; definition download uses `.dynamic-playlist.json`.
- Required states: loading metadata, ready, not found, permission denied, service failure, legacy policy, inactive, empty personal/community result, invalidated evaluation, expired evaluation, snapshot unavailable.

### dynamic-playlist-editor — Dynamic Playlist · Editor
- Route: `/library/playlists/new?scope=catalog|personal` and `/library/playlists/:playlistId/edit` · scope: **Core**
- Purpose: Create, copy and edit a revision-bound definition with server MQL validation, diagnostics and draft preview.
- Visual references: none; Operations form, chips, notices and dialogs.
- Contract and interaction rule: Fields are title, description, management scope (New/Copy only), visibility, active state, mql/1 source, order and maximum Tracks. New defaults are catalog scope, private, inactive, random and 100; personal New chooses personal. Four templates insert the exact section 2.1 predicates; replacing a nonempty source asks for local confirmation. The field picker inserts at the caret and does not parse MQL. Server byte-offset diagnostics are converted to safe JavaScript offsets. Server validation is debounced 400 ms, stale responses are discarded and a prior valid query never authorizes an edited save. Save is available only after current-draft validation; duplicate submissions are blocked. Create retries keep one idempotency key. `revision_conflict` keeps the draft, shows server differences and offers Reload or Reapply to the reviewed revision; a removed resource offers Copy draft to new. Unsaved in-app navigation and browser unload warn; drafts are never stored in localStorage, sessionStorage, URL or console. Scope changes require Copy.
- Required states: loading copy source, ready, invalid local fields, validating, invalid MQL, save pending, save error, revision conflict, removed resource, unsaved-change guard. Personal existing policy is editable through the revision-guarded compatibility update field.

### dynamic-playlist-import — Dynamic Playlist · Import
- Route: `/library/playlists/import?scope=catalog|personal` · scope: **Core**
- Purpose: Preview and apply one JSON definition with server-owned conversion and conflict decisions.
- Visual references: none; Operations panel, key/value rows, notices and acknowledgement checklist.
- Contract and interaction rule: One `.json` file or pasted UTF-8 JSON, maximum 256 KiB. The displayed filename is an untrusted basename. Preview shows source identity, converted MQL/policy, destination scope, differences, warnings, errors and required acknowledgements. Applying requires `canApply`, an unexpired plan and every acknowledgement; apply uses one stable idempotency key. Editing input or changing scope/decision invalidates the plan and Apply. Conflict offers explicitly named Replace with the reviewed revision or Import as copy. A static snapshot is detected, explained and directed to the CLI; this screen never creates a dynamic definition from captured Tracks. Success navigates to the returned identity.
- Required states: empty input, invalid JSON, oversized input, snapshot artifact, previewing, invalid/partial conversion, conflict, noop, expired plan, apply pending, apply error, success.

### dynamic-playlist-rating-sharing — Dynamic Playlist · Rating sharing
- Route: `/library/playlists?action=sharing` (dialog) · scope: **Core**
- Purpose: Current-account community rating-sharing consent with a revision guard.
- Visual references: none; Operations modal and checkbox field.
- Contract and interaction rule: Starts unchecked while the authoritative value loads. Opt-in shares only whether Tracks have ratings, never identity, value or count. Save uses the self-service revision and cannot target another account. Withdrawal explains that community results/evaluations may change. Import never preselects or combines this consent.
- Required states: loading, ready on/off, pending save, revision conflict with re-read, saved, withdrawal explanation.

### reviews — Catalog Corrections
- Route: `/corrections/reviews` · scope: **Core**
- Purpose: Review ingest decisions and resolve catalog quality issues.
- Visual references: [light](../mockups/light/reviews.png) · [dark](../mockups/dark/reviews.png) · [HTML](../preview/reviews.html).
- Contract and interaction rule: List endpoint has no published filter parameters; local filters labeled current page. Do not invent priorities or blanket bulk resolution.
- Required states: loading, ready, empty where applicable, recoverable read error, permission denied, stale data, validation/conflict for mutations. Preserve route, selected record, and filters on recoverable failures.

### review-detail — Review · R-1842
- Route: `/corrections/reviews/:reviewId` · scope: **Core**
- Purpose: Inspect immutable evidence and record a deliberate editorial decision.
- Visual references: [light](../mockups/light/review-detail.png) · [dark](../mockups/dark/review-detail.png) · [HTML](../preview/review-detail.html).
- Contract and interaction rule: Only show actions in availableActions; no AI acceptance without operator confirmation. Validate exact scope namespace/value and subject ID.
- Required states: loading, ready, empty where applicable, recoverable read error, permission denied, stale data, validation/conflict for mutations. Preserve route, selected record, and filters on recoverable failures.

### metadata-locks — Metadata & asset locks
- Route: `/corrections/locks/:entityKind/:entityId` · scope: **Core**
- Purpose: Protect curated values against subsequent automated reconciliation.
- Visual references: [light](../mockups/light/metadata-locks.png) · [dark](../mockups/dark/metadata-locks.png) · [HTML](../preview/metadata-locks.html).
- Contract and interaction rule: Use only supported field names and values; do not offer arbitrary field list from fixture.
- Required states: loading, ready, empty where applicable, recoverable read error, permission denied, stale data, validation/conflict for mutations. Preserve route, selected record, and filters on recoverable failures.

### merge-track — Merge canonical Tracks
- Route: `/corrections/merge?source=:trackId` · scope: **Core**
- Purpose: Explicitly consolidate one duplicate into a retained Track.
- Visual references: [light](../mockups/light/merge-track.png) · [dark](../mockups/dark/merge-track.png) · [HTML](../preview/merge-track.html).
- Contract and interaction rule: Require explicit reason, distinct source/target, current target identity, typed confirmation. No blind batch merge; server returns merge journal ID.
- Required states: loading, ready, empty where applicable, recoverable read error, permission denied, stale data, validation/conflict for mutations. Preserve route, selected record, and filters on recoverable failures.

### split-merge — Reverse a Track merge
- Route: `/corrections/split?mergeId=:mergeId` · scope: **Core**
- Purpose: Use an existing audited merge journal to request a split.
- Visual references: [light](../mockups/light/split-merge.png) · [dark](../mockups/dark/split-merge.png) · [HTML](../preview/split-merge.html).
- Contract and interaction rule: Merge journals are listed at `/corrections/merges` and read with `adminGetMerge`; a split still requires a known journal id, a reason and a typed phrase. Handle conflicts without claiming reversal.
- Required states: loading, ready, empty where applicable, recoverable read error, permission denied, stale data, validation/conflict for mutations. Preserve route, selected record, and filters on recoverable failures.

### track-quality — Track Quality · MQS
- Route: `/library/tracks/:trackId/quality` · scope: **Core**
- Purpose: Inspect revisioned metadata and audio assessments and admission evidence.
- Visual references: [light](../mockups/light/track-quality.png) · [dark](../mockups/dark/track-quality.png) · [HTML](../preview/track-quality.html).
- Contract and interaction rule: Scores absent when missing coverage; do not convert missing to zero. Reassessment is a bounded batch with an operator-chosen maximum; the server reports scanned/reassessed/failed counts.
- Required states: loading, ready, empty where applicable, recoverable read error, permission denied, stale data, validation/conflict for mutations. Preserve route, selected record, and filters on recoverable failures.

### correction-transfer — Correction Import / Export
- Route: `/corrections/transfer` · scope: **Core**
- Purpose: Transfer portable correction records without replaying merge journals.
- Visual references: [light](../mockups/light/correction-transfer.png) · [dark](../mockups/dark/correction-transfer.png) · [HTML](../preview/correction-transfer.html).
- Contract and interaction rule: The server dry run (`?dryRun=true`) validates a document; apply is bound to that exact reviewed result. Never fake a dry run.
- Required states: loading, ready, empty where applicable, recoverable read error, permission denied, stale data, validation/conflict for mutations. Preserve route, selected record, and filters on recoverable failures.

### inbound — Inbound storage browser
- Route: `/ingest/inbound` · scope: **Core**
- Purpose: Browse server-side inbound paths before enqueuing an ingestion.
- Visual references: [light](../mockups/light/inbound.png) · [dark](../mockups/dark/inbound.png) · [HTML](../preview/inbound.html).
- Contract and interaction rule: Use volume/path/limit only; reject traversal and absolute paths on server; directory selection never causes ingest automatically.
- Required states: loading, ready, empty where applicable, recoverable read error, permission denied, stale data, validation/conflict for mutations. Preserve route, selected record, and filters on recoverable failures.

### jobs — Ingest Operations
- Route: `/operations/jobs` · scope: **Core**
- Purpose: Monitor the durable job queue, ingest activity and operational history.
- Visual references: [light](../mockups/light/jobs.png) · [dark](../mockups/dark/jobs.png) · [HTML](../preview/jobs.html).
- Contract and interaction rule: Job kind/state/time/volume/schedule/active are server filters; text search only loaded page. Do not expose worker progress update endpoint as human control. SSE per job only.
- Required states: loading, ready, empty where applicable, recoverable read error, permission denied, stale data, validation/conflict for mutations. Preserve route, selected record, and filters on recoverable failures.

### job-detail — Job · J-48291
- Route: `/operations/jobs/:jobId` · scope: **Core**
- Purpose: Inspect current state, progress and eligible controls for one durable job.
- Visual references: [light](../mockups/light/job-detail.png) · [dark](../mockups/dark/job-detail.png) · [HTML](../preview/job-detail.html).
- Contract and interaction rule: Respect cancelEligible/retryEligible; SSE reconnect or polling fallback only on read. Redact sensitive failure details; no worker controls or invented ETA.
- Required states: loading, ready, empty where applicable, recoverable read error, permission denied, stale data, validation/conflict for mutations. Preserve route, selected record, and filters on recoverable failures.

### enqueue-ingest — Queue inbound ingestion
- Route: `/ingest/new` · scope: **Core**
- Purpose: Choose an inbound source and provide the required ingestion parameters.
- Visual references: [light](../mockups/light/enqueue-ingest.png) · [dark](../mockups/dark/enqueue-ingest.png) · [HTML](../preview/enqueue-ingest.html).
- Contract and interaction rule: Exact required keys: volume, sourcePath, generation, currentYear, mainArtistKind, creditKind. Validate using current authoritative definitions. No browser drag/drop upload.
- Required states: loading, ready, empty where applicable, recoverable read error, permission denied, stale data, validation/conflict for mutations. Preserve route, selected record, and filters on recoverable failures.

### enqueue-normalize — Queue audio normalization
- Route: `/ingest/normalize` · scope: **Core**
- Purpose: Normalize a staged audio source using the server media policy.
- Visual references: [light](../mockups/light/enqueue-normalize.png) · [dark](../mockups/dark/enqueue-normalize.png) · [HTML](../preview/enqueue-normalize.html).
- Contract and interaction rule: Exact required fields volume/sourcePath/outputPath. No arbitrary encoding options or direct file write.
- Required states: loading, ready, empty where applicable, recoverable read error, permission denied, stale data, validation/conflict for mutations. Preserve route, selected record, and filters on recoverable failures.

### file-inspector — File Inspector

- Route: `/ingest/file-inspector` · scope: **Core**
- Purpose: Drop one sidecar to see how Melodee reads it, without storing or applying it.
- Visual references: [light](../mockups/light/file-inspector.png) · [dark](../mockups/dark/file-inspector.png) · [HTML](../preview/file-inspector.html).
- Contract and interaction rule: One multipart file; the server selects the parser, bounds the report and returns diagnostics. Supported malformed content is still a report. Never persist, cache or apply the file.
- Required states: loading, ready, empty where applicable, recoverable read error, permission denied, stale data, validation/conflict for mutations. Preserve route, selected record, and filters on recoverable failures.

### cancel-job — Cancel or retry a job
- Route: `/operations/jobs/:jobId?action=cancel` · scope: **Core**
- Purpose: Require an explicit operator reason and server eligibility.
- Visual references: [light](../mockups/light/cancel-job.png) · [dark](../mockups/dark/cancel-job.png) · [HTML](../preview/cancel-job.html).
- Contract and interaction rule: Retry uses same reason dialog with action-specific copy. No cancel/retry bulk unless explicit individual consent and implemented safe semantics; no local optimistic terminal state.
- Required states: loading, ready, empty where applicable, recoverable read error, permission denied, stale data, validation/conflict for mutations. Preserve route, selected record, and filters on recoverable failures.

### job-controls — Job Controls
- Route: `/operations/job-controls` · scope: **Core**
- Purpose: Configure bounded concurrency, retry policy and pause state by job kind.
- Visual references: [light](../mockups/light/job-controls.png) · [dark](../mockups/dark/job-controls.png) · [HTML](../preview/job-controls.html).
- Contract and interaction rule: Use expectedRevision for optimistic concurrency; 409 displays conflict, reload server values; pause semantics from server.
- Required states: loading, ready, empty where applicable, recoverable read error, permission denied, stale data, validation/conflict for mutations. Preserve route, selected record, and filters on recoverable failures.

### schedules — Job Schedules
- Route: `/operations/schedules` · scope: **Core**
- Purpose: Inspect interval schedules, overlap policy and durable job creation.
- Visual references: [light](../mockups/light/schedules.png) · [dark](../mockups/dark/schedules.png) · [HTML](../preview/schedules.html).
- Contract and interaction rule: Retirement semantics reconcile to current API; no arbitrary run-now selected schedule. User confirms global run-due effect.
- Required states: loading, ready, empty where applicable, recoverable read error, permission denied, stale data, validation/conflict for mutations. Preserve route, selected record, and filters on recoverable failures.

### schedule-editor — Schedule editor
- Route: `/operations/schedules/new` · scope: **Core**
- Purpose: Create a schedule or edit only fields supported by its published contract.
- Visual references: [light](../mockups/light/schedule-editor.png) · [dark](../mockups/dark/schedule-editor.png) · [HTML](../preview/schedule-editor.html).
- Contract and interaction rule: Create and edit are distinct modes; screenshot comparison shows both. Convert local date to ms using displayed zone; never guess DST ambiguity.
- Required states: loading, ready, empty where applicable, recoverable read error, permission denied, stale data, validation/conflict for mutations. Preserve route, selected record, and filters on recoverable failures.

### retire-schedule — Retire schedule
- Route: `/operations/schedules/:scheduleId?action=retire` · scope: **Core / gated**
- Purpose: Confirm schedule removal from future execution while preserving history.
- Visual references: [light](../mockups/light/retire-schedule.png) · [dark](../mockups/dark/retire-schedule.png) · [HTML](../preview/retire-schedule.html).
- Contract and interaction rule: Verified committed soft retire: future execution stops and occurrence/job/audit history is retained; the action is idempotent.
- Required states: loading, ready, empty where applicable, recoverable read error, permission denied, stale data, validation/conflict for mutations. Preserve route, selected record, and filters on recoverable failures.

### storage-volumes — Storage Locations
- Route: `/storage/volumes` · scope: **Core**
- Purpose: Inspect configured physical volumes, placement policy and available storage.
- Visual references: [light](../mockups/light/storage-volumes.png) · [dark](../mockups/dark/storage-volumes.png) · [HTML](../preview/storage-volumes.html).
- Contract and interaction rule: No create/delete volume endpoint verified; configure out-of-band. Use expectedOwnerEpoch and exact raw status enum.
- Required states: loading, ready, empty where applicable, recoverable read error, permission denied, stale data, validation/conflict for mutations. Preserve route, selected record, and filters on recoverable failures.

### volume-editor — Volume · music-primary
- Route: `/storage/volumes/:volumeId` · scope: **Core**
- Purpose: Change placement status, priority and minimum-free-space policy.
- Visual references: [light](../mockups/light/volume-editor.png) · [dark](../mockups/dark/volume-editor.png) · [HTML](../preview/volume-editor.html).
- Contract and interaction rule: No mount-path change from UI. Conflict handling uses owner epoch. Display exact supported status values.
- Required states: loading, ready, empty where applicable, recoverable read error, permission denied, stale data, validation/conflict for mutations. Preserve route, selected record, and filters on recoverable failures.

### storage-assets — Storage Assets
- Route: `/storage/assets` · scope: **Core**
- Purpose: Find preferred, quarantined, locked and unavailable physical media assets.
- Visual references: [light](../mockups/light/storage-assets.png) · [dark](../mockups/dark/storage-assets.png) · [HTML](../preview/storage-assets.html).
- Contract and interaction rule: Use exact supported query parameters incl. track, volume, format, availability, integrity, preferred, quarantined, locked, range. No arbitrary file delete.
- Required states: loading, ready, empty where applicable, recoverable read error, permission denied, stale data, validation/conflict for mutations. Preserve route, selected record, and filters on recoverable failures.

### asset-detail — Asset · A-8162
- Route: `/storage/assets/:assetId` · scope: **Core**
- Purpose: Inspect immutable media attributes, location, verification and lifecycle.
- Visual references: [light](../mockups/light/asset-detail.png) · [dark](../mockups/dark/asset-detail.png) · [HTML](../preview/asset-detail.html).
- Contract and interaction rule: Read with `adminGetStorageAsset`; the selected inventory row is only a fallback. Prefer the durable move job; direct move remains API-only unless authorized.
- Required states: loading, ready, empty where applicable, recoverable read error, permission denied, stale data, validation/conflict for mutations. Preserve route, selected record, and filters on recoverable failures.

### move-asset — Move storage asset
- Route: `/storage/assets/:assetId?action=move` · scope: **Core**
- Purpose: Queue a verified cross-volume move.
- Visual references: [light](../mockups/light/move-asset.png) · [dark](../mockups/dark/move-asset.png) · [HTML](../preview/move-asset.html).
- Contract and interaction rule: Require compatible target volume distinct from source; display job ID returned and navigate. No optimistic move.
- Required states: loading, ready, empty where applicable, recoverable read error, permission denied, stale data, validation/conflict for mutations. Preserve route, selected record, and filters on recoverable failures.

### quarantine-asset — Quarantine storage asset
- Route: `/storage/assets/:assetId?action=quarantine` · scope: **Core**
- Purpose: Explicitly restrict a media asset and surface availability consequences.
- Visual references: [light](../mockups/light/quarantine-asset.png) · [dark](../mockups/dark/quarantine-asset.png) · [HTML](../preview/quarantine-asset.html).
- Contract and interaction rule: Release quarantine uses separate confirm dialog with availability not guaranteed. No extra reason sent if absent in contract.
- Required states: loading, ready, empty where applicable, recoverable read error, permission denied, stale data, validation/conflict for mutations. Preserve route, selected record, and filters on recoverable failures.

### artwork — Artwork Management
- Route: `/library/artwork/:ownerKind/:ownerId` · scope: **Core**
- Purpose: Manage revisioned artwork through documented upload, fetch and prune operations.
- Visual references: [light](../mockups/light/artwork.png) · [dark](../mockups/dark/artwork.png) · [HTML](../preview/artwork.html).
- Contract and interaction rule: List current/retired/additional revisions for the selected owner with cursor pagination and open a revision's detail. Constrain kind to the actual enum; uploads accept JPEG/PNG/WebP up to the server-configured artwork maximum (default 50 MiB); URL fetch accepts public HTTPS image URLs (or configured allowlisted hosts).
- Required states: loading, ready, empty where applicable, recoverable read error, permission denied, stale data, validation/conflict for mutations. Preserve route, selected record, and filters on recoverable failures.

### artwork-prune — Artwork maintenance
- Route: `/library/artwork/maintenance` · scope: **Core**
- Purpose: Confirm scoped derivative maintenance without deleting catalog identity.
- Visual references: [light](../mockups/light/artwork-prune.png) · [dark](../mockups/dark/artwork-prune.png) · [HTML](../preview/artwork-prune.html).
- Contract and interaction rule: Keep 0–100 revisions per owner (default 2) and enforce a derivative-cache byte budget. Report only the server-returned removed/files-removed counts; never assume success.
- Required states: loading, ready, empty where applicable, recoverable read error, permission denied, stale data, validation/conflict for mutations. Preserve route, selected record, and filters on recoverable failures.

### report-catalog — Reports · Catalog
- Route: `/reports/catalog` · scope: **Core**
- Purpose: Canonical identity counts, memberships and playable Track coverage.
- Visual references: [light](../mockups/light/report-catalog.png) · [dark](../mockups/dark/report-catalog.png) · [HTML](../preview/report-catalog.html).
- Contract and interaction rule: No historical growth chart from snapshot alone. JSON and CSV use format parameter; only ingestion report has date range in fetched contract.
- Required states: loading, ready, empty where applicable, recoverable read error, permission denied, stale data, validation/conflict for mutations. Preserve route, selected record, and filters on recoverable failures.

### report-ingestion — Reports · Ingestion
- Route: `/reports/ingestion` · scope: **Core**
- Purpose: Measure replay-safe ingestion outcomes by local day and coverage.
- Visual references: [light](../mockups/light/report-ingestion.png) · [dark](../mockups/dark/report-ingestion.png) · [HTML](../preview/report-ingestion.html).
- Contract and interaction rule: Use fromMillis/toMillis/timezone; display returned fromDay/toDay and watermark, gaps not zero. Snapshot kind ingestion not verified; capture disabled here in implementation.
- Required states: loading, ready, empty where applicable, recoverable read error, permission denied, stale data, validation/conflict for mutations. Preserve route, selected record, and filters on recoverable failures.

### report-storage — Reports · Storage
- Route: `/reports/storage` · scope: **Core**
- Purpose: Inspect lifecycle counts and physical byte accounting.
- Visual references: [light](../mockups/light/report-storage.png) · [dark](../mockups/dark/report-storage.png) · [HTML](../preview/report-storage.html).
- Contract and interaction rule: Do not equate availableBytes with free disk capacity; label exact metric. Group keys dynamic, no guessed lifecycle names in code.
- Required states: loading, ready, empty where applicable, recoverable read error, permission denied, stale data, validation/conflict for mutations. Preserve route, selected record, and filters on recoverable failures.

### report-quality — Reports · Quality / MQS
- Route: `/reports/quality` · scope: **Core**
- Purpose: Review queue age, assessment coverage and reported outcomes.
- Visual references: [light](../mockups/light/report-quality.png) · [dark](../mockups/dark/report-quality.png) · [HTML](../preview/report-quality.html).
- Contract and interaction rule: Use server dictionary and coverage; no arbitrary average quality index or recalculated eligibility.
- Required states: loading, ready, empty where applicable, recoverable read error, permission denied, stale data, validation/conflict for mutations. Preserve route, selected record, and filters on recoverable failures.

### report-providers — Reports · Providers
- Route: `/reports/providers` · scope: **Core**
- Purpose: Inspect provider snapshot/cache health, budgets and circuit status.
- Visual references: [light](../mockups/light/report-providers.png) · [dark](../mockups/dark/report-providers.png) · [HTML](../preview/report-providers.html).
- Contract and interaction rule: No API key editor; display actual provider names and budget windows returned; example hosts are fixtures.
- Required states: loading, ready, empty where applicable, recoverable read error, permission denied, stale data, validation/conflict for mutations. Preserve route, selected record, and filters on recoverable failures.

### report-jobs — Reports · Jobs
- Route: `/reports/jobs` · scope: **Core**
- Purpose: Inspect durable job states, retrying work and recent attempt outcomes.
- Visual references: [light](../mockups/light/report-jobs.png) · [dark](../mockups/dark/report-jobs.png) · [HTML](../preview/report-jobs.html).
- Contract and interaction rule: Use counts returned; no latency percentiles or success rates unless exact denominator available.
- Required states: loading, ready, empty where applicable, recoverable read error, permission denied, stale data, validation/conflict for mutations. Preserve route, selected record, and filters on recoverable failures.

### report-release-missing-artwork — Reports · Releases without artwork
- Route: `/reports/releases/missing-artwork` · scope: **Core**
- Purpose: List active Releases whose current primary artwork is missing.
- Visual references: none yet (post-baseline screen; implementation coverage in `design/evidence/implementation/screen-coverage.md`).
- Contract and interaction rule: A row means no current primary artwork; retired revisions and additional imagery do not satisfy the requirement. Link to the owner artwork page and export CSV; do not fabricate artwork or count additional-only rows as covered.
- Required states: loading, ready, empty where applicable, recoverable read error, permission denied, stale data, validation/conflict for mutations. Preserve route, selected record, and filters on recoverable failures.

### report-artist-missing-artwork — Reports · Artists without artwork
- Route: `/reports/artists/missing-artwork` · scope: **Core**
- Purpose: List active Artists whose current primary artwork is missing.
- Visual references: none yet (post-baseline screen; implementation coverage in `design/evidence/implementation/screen-coverage.md`).
- Contract and interaction rule: Reserved system Artists are excluded; a retired or additional-only image does not satisfy the requirement. Link to the owner artwork page and export CSV.
- Required states: loading, ready, empty where applicable, recoverable read error, permission denied, stale data, validation/conflict for mutations. Preserve route, selected record, and filters on recoverable failures.

### now-playing — Now Playing
- Route: `/reports/now-playing` · scope: **Core**
- Purpose: Show Tracks likely playing across accounts and devices, inferred from scrobble/stream presence.
- Visual references: none yet (post-baseline screen; implementation coverage in `design/evidence/implementation/screen-coverage.md`).
- Contract and interaction rule: A session appears while the last reported position plus the remaining verified duration plus the server `graceMillis` window has not elapsed; an unknown duration falls back to the grace window. Paused and expired sessions are not returned and the view never creates a `listening_event`. Account/device identity is shown only on this `admin_reports` route; refresh every 15 seconds only while visible.
- Required states: loading, ready, empty where applicable, recoverable read error, permission denied, stale data, validation/conflict for mutations. Preserve route, selected record, and filters on recoverable failures.

### report-snapshots — Reports · Snapshots
- Route: `/reports/snapshots` · scope: **Core**
- Purpose: Capture and inspect immutable server-generated report snapshots.
- Visual references: [light](../mockups/light/report-snapshots.png) · [dark](../mockups/dark/report-snapshots.png) · [HTML](../preview/report-snapshots.html).
- Contract and interaction rule: Supported snapshot kinds are catalog/storage/quality/jobs/providers only; no delete/retention editor.
- Required states: loading, ready, empty where applicable, recoverable read error, permission denied, stale data, validation/conflict for mutations. Preserve route, selected record, and filters on recoverable failures.

### report-snapshot-detail — Snapshot · SN-112
- Route: `/reports/snapshots/:snapshotId` · scope: **Core**
- Purpose: Inspect an immutable report and its original dictionary version.
- Visual references: [light](../mockups/light/report-snapshot-detail.png) · [dark](../mockups/dark/report-snapshot-detail.png) · [HTML](../preview/report-snapshot-detail.html).
- Contract and interaction rule: Snapshot payload generic object; display safe JSON fallback with size limit if unknown dictionary/version.
- Required states: loading, ready, empty where applicable, recoverable read error, permission denied, stale data, validation/conflict for mutations. Preserve route, selected record, and filters on recoverable failures.

### accounts — Users & Access
- Route: `/access/accounts` · scope: **Core**
- Purpose: Manage account lifecycle and administrative capabilities.
- Visual references: [light](../mockups/light/accounts.png) · [dark](../mockups/dark/accounts.png) · [HTML](../preview/accounts.html).
- Contract and interaction rule: Account q/limit/cursor supported. No invite/create account endpoint verified; no fabricated role labels or blanket admin grants.
- Required states: loading, ready, empty where applicable, recoverable read error, permission denied, stale data, validation/conflict for mutations. Preserve route, selected record, and filters on recoverable failures.

### account-detail — Account · Library administrator
- Route: `/access/accounts/:accountId` · scope: **Core**
- Purpose: Inspect account capability grants and session lifecycle.
- Visual references: [light](../mockups/light/account-detail.png) · [dark](../mockups/dark/account-detail.png) · [HTML](../preview/account-detail.html).
- Contract and interaction rule: Capability registry from current contract/domain, not display roles. No self-lockout prevention assumed server-side; explicit warning, reconcile 403/409.
- Required states: loading, ready, empty where applicable, recoverable read error, permission denied, stale data, validation/conflict for mutations. Preserve route, selected record, and filters on recoverable failures.

### account-profile — User profile
- Route: `/access/accounts/:accountId/profile` · scope: **Core**
- Purpose: Show one account's profile, all-time listening counts and a bounded 30-day statistics panel.
- Visual references: none yet (post-baseline screen; implementation coverage in `design/evidence/implementation/screen-coverage.md`).
- Contract and interaction rule: Visible to platform administrators holding `admin_accounts` and, through the self route, to the account owner. Display-name (1–200 characters) and JPEG/PNG avatar (≤ the server-configured artwork maximum, default 50 MiB) editing are guarded; no contact addresses, credential secrets or fabricated metrics.
- Required states: loading, ready, empty where applicable, recoverable read error, permission denied, stale data, validation/conflict for mutations. Preserve route, selected record, and filters on recoverable failures.

### account-action — Account security action
- Route: `/access/accounts/:accountId?action=disable` · scope: **Core**
- Purpose: Require deliberate confirmation for a privilege or lifecycle change.
- Visual references: [light](../mockups/light/account-action.png) · [dark](../mockups/dark/account-action.png) · [HTML](../preview/account-action.html).
- Contract and interaction rule: Grant/revoke capability and all-session revocation use same pattern with action-specific target, typed confirmation for high-impact changes. Recent-auth challenge if server requires.
- Required states: loading, ready, empty where applicable, recoverable read error, permission denied, stale data, validation/conflict for mutations. Preserve route, selected record, and filters on recoverable failures.

### devices — Devices & Sessions
- Route: `/access/devices` · scope: **Core / limited**
- Purpose: Manage your own sessions and navigate to the separate Auth UI for device consent.
- Visual references: [light](../mockups/light/devices.png) · [dark](../mockups/dark/devices.png) · [HTML](../preview/devices.html).
- Contract and interaction rule: My-session schema must be verified at implementation. Device approval never appears as admin-wide grant list; link/handoff to configured same-origin Auth UI.
- Required states: loading, ready, empty where applicable, recoverable read error, permission denied, stale data, validation/conflict for mutations. Preserve route, selected record, and filters on recoverable failures.

### session-revoke — Revoke session
- Route: `/access/devices?action=revoke` · scope: **Core**
- Purpose: Invalidate a selected caller-owned session or all other sessions.
- Visual references: [light](../mockups/light/session-revoke.png) · [dark](../mockups/dark/session-revoke.png) · [HTML](../preview/session-revoke.html).
- Contract and interaction rule: Selected-session revoke identifies exact session ID. For current session revocation use documented logout; no token value shown.
- Required states: loading, ready, empty where applicable, recoverable read error, permission denied, stale data, validation/conflict for mutations. Preserve route, selected record, and filters on recoverable failures.

### automation-credentials — Automation Credentials
- Route: `/integrations/automation` · scope: **Core**
- Purpose: Issue and revoke scoped credentials for the signed-in account.
- Visual references: [light](../mockups/light/automation-credentials.png) · [dark](../mockups/dark/automation-credentials.png) · [HTML](../preview/automation-credentials.html).
- Contract and interaction rule: Only caller-owned credentials. Scope values from authoritative enum; no blanket admin scope; elevated recent-auth handled via Auth UI.
- Required states: loading, ready, empty where applicable, recoverable read error, permission denied, stale data, validation/conflict for mutations. Preserve route, selected record, and filters on recoverable failures.

### automation-issue — Issue automation credential
- Route: `/integrations/automation/new` · scope: **Core**
- Purpose: Create a named, expiring credential with explicit least-privilege scopes.
- Visual references: [light](../mockups/light/automation-issue.png) · [dark](../mockups/dark/automation-issue.png) · [HTML](../preview/automation-issue.html).
- Contract and interaction rule: Require exact scope enum and account permission, expiry conversion; never include secret in URL, storage or logs.
- Required states: loading, ready, empty where applicable, recoverable read error, permission denied, stale data, validation/conflict for mutations. Preserve route, selected record, and filters on recoverable failures.

### credential-issued — Credential issued
- Route: `/integrations/automation?state=issued` · scope: **Core**
- Purpose: Show the issued secret once; use an inert fixture in previews.
- Visual references: [light](../mockups/light/credential-issued.png) · [dark](../mockups/dark/credential-issued.png) · [HTML](../preview/credential-issued.html).
- Contract and interaction rule: No real credentials in fixtures. Copy uses clipboard only on click; no auto-copy. Do not show again after close; no analytics/screenshot logging.
- Required states: loading, ready, empty where applicable, recoverable read error, permission denied, stale data, validation/conflict for mutations. Preserve route, selected record, and filters on recoverable failures.

### credential-revoke — Revoke credential
- Route: `/integrations/credentials/:credentialId?action=revoke` · scope: **Core**
- Purpose: Confirm removal of the selected caller-owned credential.
- Visual references: [light](../mockups/light/credential-revoke.png) · [dark](../mockups/dark/credential-revoke.png) · [HTML](../preview/credential-revoke.html).
- Contract and interaction rule: Use exact credential type endpoint; confirmation does not send extra body if absent.
- Required states: loading, ready, empty where applicable, recoverable read error, permission denied, stale data, validation/conflict for mutations. Preserve route, selected record, and filters on recoverable failures.

### compat-credentials — Compatibility Credentials
- Route: `/access/compatibility` · scope: **Core**
- Purpose: Manage per-device OpenSubsonic and Jellyfin credentials for your account.
- Visual references: [light](../mockups/light/compat-credentials.png) · [dark](../mockups/dark/compat-credentials.png) · [HTML](../preview/compat-credentials.html).
- Contract and interaction rule: Map OpenSubsonic label to subsonic enum; no protocol enable/disable setting assumed. One-time username/secret UI uses credential-issued pattern.
- Required states: loading, ready, empty where applicable, recoverable read error, permission denied, stale data, validation/conflict for mutations. Preserve route, selected record, and filters on recoverable failures.

### provider-circuits — Provider Circuits
- Route: `/integrations/providers` · scope: **Core**
- Purpose: Inspect circuit-breaker state and explicitly reset a provider circuit.
- Visual references: [light](../mockups/light/provider-circuits.png) · [dark](../mockups/dark/provider-circuits.png) · [HTML](../preview/provider-circuits.html).
- Contract and interaction rule: Requires `admin_providers`, which gates `/api/v1/admin/providers/*`. Use the actual host returned; do not add arbitrary hosts or provider credentials. Confirmation requires the exact host.
- Required states: loading, ready, empty where applicable, recoverable read error, permission denied, stale data, validation/conflict for mutations. Preserve route, selected record, and filters on recoverable failures.

### notifications — Notification Deliveries
- Route: `/system/notifications` · scope: **Core**
- Purpose: Monitor bounded delivery records and test the configured notification channel.
- Visual references: [light](../mockups/light/notifications.png) · [dark](../mockups/dark/notifications.png) · [HTML](../preview/notifications.html).
- Contract and interaction rule: Limit only verified server parameter. No retry/send arbitrary text or channel configuration endpoint verified; Telegram core; webhooks deferred.
- Required states: loading, ready, empty where applicable, recoverable read error, permission denied, stale data, validation/conflict for mutations. Preserve route, selected record, and filters on recoverable failures.

### notification-test — Test notification delivery
- Route: `/system/notifications?action=test` · scope: **Core**
- Purpose: Confirm a bounded test against the configured channel.
- Visual references: [light](../mockups/light/notification-test.png) · [dark](../mockups/dark/notification-test.png) · [HTML](../preview/notification-test.html).
- Contract and interaction rule: No success until API response confirms result; display redacted failure class.
- Required states: loading, ready, empty where applicable, recoverable read error, permission denied, stale data, validation/conflict for mutations. Preserve route, selected record, and filters on recoverable failures.

### notification-preferences — Notification Preferences
- Route: `/settings/notifications` · scope: **Core / personal**
- Purpose: Manage your own channel subscriptions and in-app notifications.
- Visual references: [light](../mockups/light/notification-preferences.png) · [dark](../mockups/dark/notification-preferences.png) · [HTML](../preview/notification-preferences.html).
- Contract and interaction rule: Only fields supported by actual subscription schema; no editing Telegram credentials. In-app mark read only for caller.
- Required states: loading, ready, empty where applicable, recoverable read error, permission denied, stale data, validation/conflict for mutations. Preserve route, selected record, and filters on recoverable failures.

### legacy — Legacy Migration Preview
- Route: `/system/legacy` · scope: **Core**
- Purpose: Inspect legacy Track fields and reconcile exported data without writes.
- Visual references: [light](../mockups/light/legacy.png) · [dark](../mockups/dark/legacy.png) · [HTML](../preview/legacy.html).
- Contract and interaction rule: Bounded legacy export preview; no real media or account data in fixtures. Do not imply migration writes.
- Required states: loading, ready, empty where applicable, recoverable read error, permission denied, stale data, validation/conflict for mutations. Preserve route, selected record, and filters on recoverable failures.

### legacy-reconcile — Legacy Reconciliation
- Route: `/system/legacy/reconcile` · scope: **Core**
- Purpose: Inspect matched, ambiguous and unmatched legacy references. No writes.
- Visual references: [light](../mockups/light/legacy-reconcile.png) · [dark](../mockups/dark/legacy-reconcile.png) · [HTML](../preview/legacy-reconcile.html).
- Contract and interaction rule: Download client serialization of returned report only; no invented export endpoint.
- Required states: loading, ready, empty where applicable, recoverable read error, permission denied, stale data, validation/conflict for mutations. Preserve route, selected record, and filters on recoverable failures.

### system — System Status
- Route: `/system/status` · scope: **Core**
- Purpose: Inspect verified liveness, service capabilities and bounded metrics.
- Visual references: [light](../mockups/light/system.png) · [dark](../mockups/dark/system.png) · [HTML](../preview/system.html).
- Contract and interaction rule: Liveness ≠ readiness; compare the served OpenAPI SHA-256/version. Doctor and Configuration are separate read-only screens. No server restart, update, log tail, audit feed, backup/restore or configuration mutation exists.
- Required states: loading, ready, empty where applicable, recoverable read error, permission denied, stale data, validation/conflict for mutations. Preserve route, selected record, and filters on recoverable failures.

### doctor — System Doctor
- Route: `/system/doctor` · scope: **Core**
- Purpose: Run bounded, read-only checks of database/pool, migration ledger, clock skew, storage reachability, job backlog, SMTP, providers, compatibility credentials and configuration.
- Visual references: none yet (post-baseline screen; implementation coverage in `design/evidence/implementation/screen-coverage.md`).
- Contract and interaction rule: Requires `admin_jobs`. Each check is `ok`, `warn`, `fail` or `not_configured` with a remediation. Doctor never restarts a service, retries a job or changes configuration.
- Required states: loading, ready, empty where applicable, recoverable read error, permission denied, stale data, validation/conflict for mutations. Preserve route, selected record, and filters on recoverable failures.

### configuration — Configuration
- Route: `/system/configuration` · scope: **Core**
- Purpose: Show the effective environment configuration grouped into sections.
- Visual references: none yet (post-baseline screen; implementation coverage in `design/evidence/implementation/screen-coverage.md`).
- Contract and interaction rule: Requires `admin_jobs`. Non-secret values are visible; a secret is shown only as configured or absent. Startup-validated, so a change requires a restart; there is no write control.
- Required states: loading, ready, empty where applicable, recoverable read error, permission denied, stale data, validation/conflict for mutations. Preserve route, selected record, and filters on recoverable failures.

### appearance — Appearance & Preferences
- Route: `/settings/appearance` · scope: **Local**
- Purpose: Choose light, dark or system mode. Changes apply to every route.
- Visual references: [light](../mockups/light/appearance.png) · [dark](../mockups/dark/appearance.png) · [HTML](../preview/appearance.html).
- Contract and interaction rule: Only display preferences persist locally, never session credentials. System default; theme toggle immediate; no server settings assumed.
- Required states: loading, ready, empty where applicable, recoverable read error, permission denied, stale data, validation/conflict for mutations. Preserve route, selected record, and filters on recoverable failures.

### auth-handoff — Authentication boundary (superseded handoff)
- Route: `—` · scope: **Superseded**
- Purpose: The administration layout stays closed until the API confirms the browser session and administrative authorization.
- Visual references: [light](../mockups/light/auth-handoff.png) · [dark](../mockups/dark/auth-handoff.png) · [HTML](../preview/auth-handoff.html).
- Contract and interaction rule: The implemented behavior is defined by design/design-kit/design/ACCEPTANCE.md and docs/authentication.md; this preview is retained only as historical context and is not a product route.
- Required states: loading, ready, empty where applicable, recoverable read error, permission denied, stale data, validation/conflict for mutations. Preserve route, selected record, and filters on recoverable failures.

### states — Interaction States
- Route: `—` · scope: **Design-only**
- Purpose: Required states for every data surface and mutation.
- Visual references: [light](../mockups/light/states.png) · [dark](../mockups/dark/states.png) · [HTML](../preview/states.html).
- Contract and interaction rule: Required across routes; do not use a production /states route.
- Required states: loading, ready, empty where applicable, recoverable read error, permission denied, stale data, validation/conflict for mutations. Preserve route, selected record, and filters on recoverable failures.

### components — Component Reference
- Route: `—` · scope: **Design-only**
- Purpose: Canonical components and visual hierarchy for implementation parity.
- Visual references: [light](../mockups/light/components.png) · [dark](../mockups/dark/components.png) · [HTML](../preview/components.html).
- Contract and interaction rule: Reference components, not product route.
- Required states: loading, ready, empty where applicable, recoverable read error, permission denied, stale data, validation/conflict for mutations. Preserve route, selected record, and filters on recoverable failures.
