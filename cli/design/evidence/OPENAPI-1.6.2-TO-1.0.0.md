# OpenAPI contract diff

From **1.6.2** (`480eb9e0082e0fde6e2a4a0942cca86600f2905e`) to **1.0.0** (`f77dba9ea1b85bece26cb72b19088f3f41087371`).

| Item | Old | New |
|---|---:|---:|
| Paths | 102 | 159 |
| Operations | 114 | 183 |
| Schemas | 92 | 214 |

- Added paths: 57
- Removed paths: 0
- Added operations: 69
- Removed operations: 0
- Changed operations: 9
- Added schemas: 122
- Removed schemas: 0
- Changed schemas: 123
- Security schemes changed: False

## Changed operations

### `GET /api/v1/auth/google/sign-in/callback`

- **response 200** — changed
- **response 303** — added
- **response 400** — changed
- **response 401** — added
- **response 403** — removed
- **response 404** — removed

### `GET /api/v1/auth/passkeys`

- **response 200** — changed
- **response 400** — removed
- **response 403** — changed
- **response 404** — removed
- **response 503** — added

### `POST /api/v1/auth/magic-links/confirm`

- **response 200** — changed
- **response 401** — added
- **response 403** — removed
- **response 404** — removed
- **response 409** — added
- **request content types** — changed
- **request body** — changed

### `POST /api/v1/auth/passkeys/authenticate/finish`

- **response 200** — changed
- **response 422** — added
- **request body** — changed

### `POST /api/v1/auth/passkeys/authenticate/start`

- **response 200** — changed
- **response 409** — added

### `POST /api/v1/auth/passkeys/register/finish`

- **response 200** — changed
- **response 422** — added
- **response 503** — added
- **request body** — changed

### `POST /api/v1/auth/passkeys/register/start`

- **response 200** — changed

### `POST /api/v1/auth/passkeys/sign-in/finish`

- **response 200** — changed
- **response 400** — added
- **response 401** — added
- **response 409** — changed
- **response 422** — changed
- **response 503** — added
- **request body** — changed

### `POST /api/v1/auth/recovery/confirm`

- **response 200** — changed
- **response 401** — added
- **response 403** — removed
- **response 404** — removed
- **response 409** — added
- **request content types** — changed
- **request body** — changed

## Changed component schemas

- `AccountCapability` — added
- `AccountStatusUpdate` — added
- `AdminAccount` — added
- `AdminAccountPage` — added
- `ArtistChartRow` — added
- `AuthCapabilities` — added
- `AutoplayPage` — added
- `AutoplayPolicy` — added
- `BootstrapRequest` — added
- `BrowserSession` — added
- `CompatibilityCredential` — added
- `CompatibilityCredentialCreate` — added
- `CompatibilityCredentialCreated` — added
- `CompatibilityCredentialList` — added
- `Genre` — added
- `GenreRegistry` — added
- `GoogleCapability` — added
- `GoogleSignInNonce` — added
- `GoogleSignInToken` — added
- `HistoryEvent` — added
- `HistoryPage` — added
- `ImportApplyRequest` — added
- `ImportApplyResponse` — added
- `ImportPlan` — added
- `ImportPlanDetail` — added
- `ImportPlanItem` — added
- `ImportPlanList` — added
- `ImportPreviewRequest` — added
- `ImportPreviewResponse` — added
- `InboundEntry` — added
- `InboxNotification` — added
- `JobInventoryItem` — added
- `JobInventoryPage` — added
- `LegacyMapping` — added
- `ListenerPreference` — added
- `ListeningDay` — added
- `ListeningStats` — added
- `ListeningTotals` — added
- `MethodCapability` — added
- `MqlError` — added
- `MqlExecuteRequest` — added
- `MqlExecution` — added
- `MqlField` — added
- `MqlRegistry` — added
- `MqlValidateRequest` — added
- `MqlValidation` — added
- `NativeRefresh` — added
- `NativeSession` — added
- `NotificationDelivery` — added
- `NotificationInbox` — added
- `NotificationMarked` — added
- `NotificationSubscription` — added
- `NotificationSubscriptionBody` — added
- `NotificationSubscriptionList` — added
- `NotificationTest` — added
- `PasskeyAssertionResult` — added
- `PasskeyAuthenticationChallenge` — added
- `PasskeyAuthenticationResponse` — added
- `PasskeyCapability` — added
- `PasskeyLabelUpdate` — added
- `PasskeyRegistrationChallenge` — added
- `PasskeyRegistrationResponse` — added
- `PasskeyRegistrationResult` — added
- `PasskeyStepUpResult` — added
- `PasskeySummary` — added
- `Playlist` — added
- `PlaylistAddedEntry` — added
- `PlaylistConcert` — added
- `PlaylistCreate` — added
- `PlaylistDetail` — added
- `PlaylistEntry` — added
- `PlaylistEntryCreate` — added
- `PlaylistEntryMove` — added
- `PlaylistEvaluation` — added
- `PlaylistExport` — added
- `PlaylistImport` — added
- `PlaylistImportEntry` — added
- `PlaylistImportResult` — added
- `PlaylistPage` — added
- `PlaylistReorder` — added
- `PlaylistRevision` — added
- `PlaylistUpdate` — added
- `PortableConcert` — added
- `PortableDislike` — added
- `PortableFavorite` — added
- `PortableHistory` — added
- `PortableHistoryEvent` — added
- `PortableHistorySummary` — added
- `PortablePlaylist` — added
- `PortablePlaylistEntry` — added
- `PortablePreferences` — added
- `PortableRating` — added
- `PortableSource` — added
- `PortableTrackRef` — added
- `QueuedImportJob` — added
- `RatingUpdate` — added
- `RecentPage` — added
- `RecentTrack` — added
- `RefreshRequest` — added
- `RefreshResponse` — added
- `ReleaseChartRow` — added
- `ResolveReferenceRequest` — added
- `ReviewDecision` — added
- `ReviewDetail` — added
- `ReviewEvidence` — added
- `RevokedSessions` — added
- `SessionResponse` — added
- `ShareCreate` — added
- `ShareCreated` — added
- `ShareList` — added
- `ShareRecipientItem` — added
- `ShareRecipientView` — added
- `ShareSummary` — added
- `StorageAssetInventoryItem` — added
- `StorageAssetInventoryPage` — added
- `TrackChartRow` — added
- `TrackDetail` — changed
- `TrackGenresUpdate` — added
- `TrackListenerState` — added
- `UnresolvedList` — added
- `UnresolvedReference` — added
- `UserStateDocument` — added
- `UserStateExport` — added
