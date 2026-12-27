import type { components, operations } from "./schema";

export type Schemas = components["schemas"];
export type OperationId = keyof operations;

export type Liveness = Schemas["Liveness"];
export type Capabilities = Schemas["Capabilities"];
export type AuthCapabilities = Schemas["AuthCapabilities"];
export type AuthMailDiagnostics = Schemas["AuthMailDiagnostics"];
export type Principal = Schemas["Principal"];
export type ApiErrorBody = Schemas["Error"];

export type Track = Schemas["Track"];
export type TrackDetail = Schemas["TrackDetail"];
export type Artist = Schemas["Artist"];
export type Release = Schemas["Release"];
export type ReleaseDetail = Schemas["ReleaseDetail"];
export type ReleaseAlias = Schemas["ReleaseAlias"];
export type ReleaseAliasPage = Schemas["ReleaseAliasPage"];
export type ReleaseMergePreview = Schemas["ReleaseMergePreview"];
export type ReleaseMergeResult = Schemas["ReleaseMergeResult"];
export type ReleaseMergeReportMeta = Schemas["ReleaseMergeReportMeta"];
export type StandaloneReleaseMergeReport = Schemas["StandaloneReleaseMergeReport"];

export type FeatureRepairReport = Schemas["FeatureRepairReport"];
export type Membership = Schemas["Membership"];
export type PreferredAsset = Schemas["PreferredAsset"];
export type SearchResponse = Schemas["Search"];
export type PageTrack = Schemas["PageTrack"];
export type PageArtist = Schemas["PageArtist"];
export type PageRelease = Schemas["PageRelease"];

export type Lock = Schemas["Lock"];
export type TrackLocks = Schemas["TrackLocks"];
export type ReviewPage = Schemas["ReviewPage"];
export type ReviewDetail = Schemas["ReviewDetail"];
export type ReviewBulkDeleteResult = Schemas["ReviewBulkDeleteResult"];
export type ConfigurationReport = Schemas["ConfigurationReport"];
export type PurgeExtensionsSetting = Schemas["PurgeExtensionsSetting"];
export type DoctorReport = Schemas["DoctorReport"];
export type ReviewDecision = Schemas["ReviewDecision"];
export type Assessment = Schemas["Assessment"];
export type ReassessResult = Schemas["ReassessResult"];
export type CorrectionDocument = Schemas["CorrectionDocument"];
export type CorrectionImportReport = Schemas["CorrectionImportReport"];
export type MergeResult = Schemas["MergeResult"];
export type ArtworkResponse = Schemas["ArtworkResponse"];

export type JobInventoryItem = Schemas["JobInventoryItem"];
export type JobInventoryPage = Schemas["JobInventoryPage"];
export type JobSnapshot = Schemas["JobSnapshot"];
export type JobControl = Schemas["JobControl"];
export type JobSchedule = Schemas["JobSchedule"];
export type QueuedJob = Schemas["QueuedJob"];
export type Revision = Schemas["Revision"];

export type StorageVolume = Schemas["StorageVolume"];
export type StorageVolumeDetail = Schemas["StorageVolumeDetail"];
export type StorageAsset = Schemas["StorageAssetInventoryItem"];
export type StorageAssetPage = Schemas["StorageAssetInventoryPage"];
export type InboundEntry = Schemas["InboundEntry"];
export type InboundReviewSummary = Schemas["InboundReviewSummary"];
export type InboundAction = Schemas["InboundAction"];
export type SidecarInspectionReport = Schemas["SidecarInspectionReport"];
export type SidecarInspectionSection = Schemas["SidecarInspectionSection"];
export type SidecarInspectorManifest = Schemas["SidecarInspectorManifest"];
export type InboundIngestState = Schemas["InboundIngestState"];
export type InboundLatestScan = Schemas["InboundLatestScan"];
export type MoveJobResult = Schemas["MoveJobResult"];
export type MoveResult = Schemas["MoveResult"];

export type ReportCatalog = Schemas["ReportCatalog"];
export type ReportHighlights = Schemas["ReportHighlights"];
export type CatalogStats = Schemas["CatalogStats"];
export type ReportCompletenessPage = Schemas["ReportCompletenessPage"];
export type ReportMissingReleaseArtwork = Schemas["ReportMissingReleaseArtwork"];
export type ReportMissingArtistArtwork = Schemas["ReportMissingArtistArtwork"];
export type ReportStorage = Schemas["ReportStorage"];
export type ReportProviders = Schemas["ReportProviders"];
export type ReportJobs = Schemas["ReportJobs"];
export type ReportQuality = Schemas["ReportQuality"];
export type ReportIngestion = Schemas["ReportIngestion"];
export type ReportSnapshotMeta = Schemas["ReportSnapshotMeta"];
export type SnapshotCreated = Schemas["SnapshotCreated"];
export type NowPlayingItem = Schemas["NowPlayingItem"];
export type NowPlayingList = Schemas["NowPlayingList"];

export type Profile = Schemas["Profile"];
export type ProfileAccount = Schemas["ProfileAccount"];
export type ProfileCounts = Schemas["ProfileCounts"];
export type ProfileStats = Schemas["ProfileStats"];
export type ProfileTotals = Schemas["ProfileTotals"];
export type ProfileDay = Schemas["ProfileDay"];
export type ProfileTrack = Schemas["ProfileTrack"];
export type ProfileArtist = Schemas["ProfileArtist"];
export type ProfileRelease = Schemas["ProfileRelease"];
export type ProfileActivity = Schemas["ProfileActivity"];
export type ProfileSession = Schemas["ProfileSession"];
export type ProfileCredential = Schemas["ProfileCredential"];
export type ProfileNowPlaying = Schemas["ProfileNowPlaying"];
export type ProfileDevices = Schemas["ProfileDevices"];
export type SnapshotKind = "catalog" | "storage" | "quality" | "jobs" | "providers";

export type AdminAccount = Schemas["AdminAccount"];
export type AccountAvatar = Schemas["AccountAvatar"];
export type CatalogDeletionReport = Schemas["CatalogDeletionReport"];
export type AdminAccountPage = Schemas["AdminAccountPage"];
export type AccountCapability = Schemas["AccountCapability"];
export type AccountSession = {
  id: string;
  method: string;
  issuedAtMillis: number;
  rotateAtMillis: number;
  absoluteExpiryMillis: number;
  current: boolean;
};

export type AutomationScope = Schemas["AutomationScope"];
export type AutomationToken = Schemas["AutomationToken"];
export type AutomationTokenIssued = Schemas["AutomationTokenIssued"];
export type CompatibilityCredential = Schemas["CompatibilityCredential"];
export type CompatibilityCredentialCreated = Schemas["CompatibilityCredentialCreated"];
export type CompatibilityCredentialList = Schemas["CompatibilityCredentialList"];
export type CompatibilityProtocol = "subsonic" | "jellyfin";
export type ProviderCircuit = Schemas["ProviderCircuit"];

export type ShareSummary = Schemas["ShareSummary"];
export type ShareCreated = Schemas["ShareCreated"];
export type ShareTargetKind = "playlist" | "release" | "track";
export type Playlist = Schemas["Playlist"];
export type PlaylistPage = Schemas["PlaylistPage"];

export type NotificationDelivery = Schemas["NotificationDelivery"];
export type NotificationSubscriptionList = Schemas["NotificationSubscriptionList"];
export type NotificationSubscription = Schemas["NotificationSubscription"];
export type InboxNotification = Schemas["InboxNotification"];
export type NotificationInbox = Schemas["NotificationInbox"];
export type NotificationMarked = Schemas["NotificationMarked"];
export type NotificationTest = Schemas["NotificationTest"];

export type LegacyInventory = Schemas["LegacyInventory"];
export type LegacyPreview = Schemas["LegacyPreview"];
export type ReconcileReport = Schemas["ReconcileReport"];
export type CalibrationReport = {
  policyRevision: number;
  evidenceScope: string;
  cases: number;
  passed: number;
  failures: string[];
  automaticUpgrades: number;
  automaticUpgradeEnabled: boolean;
};

export type AccountCapabilityName = AccountCapability;
export type Genre = Schemas["Genre"];
export type GenreRegistry = Schemas["GenreRegistry"];

// PROD-01..07 administration capabilities.
export type AdminArtistAlias = Schemas["AdminArtistAlias"];
export type AdminArtistAliasPage = Schemas["AdminArtistAliasPage"];
export type ArtistDetail = Schemas["ArtistDetail"];
export type ArtistAlias = Schemas["ArtistAlias"];
export type ArtistMergePreview = Schemas["ArtistMergePreview"];
export type ArtistMergeReport = Schemas["ArtistMergeReport"];
export type ArtistMergeReportMeta = Schemas["ArtistMergeReportMeta"];
export type ArtistMergeRelease = Schemas["ArtistMergeRelease"];
export type ReleaseMergeReport = Schemas["ReleaseMergeReport"];
export type TrackCredit = Schemas["TrackCredit"];
export type TrackTags = Schemas["TrackTags"];
export type TrackTagWriteResult = Schemas["TrackTagWriteResult"];
export type TrackMembershipRef = Schemas["TrackMembershipRef"];
export type SearchCursors = Schemas["SearchCursors"];
export type AdminInvitation = Schemas["AdminInvitation"];
export type AdminInvitationPage = Schemas["AdminInvitationPage"];
export type AdminInvitationCreated = Schemas["AdminInvitationCreated"];
export type AdminEditingVocabulary = Schemas["AdminEditingVocabulary"];
export type EditResult = Schemas["EditResult"];
export type MergeJournalEntry = Schemas["MergeJournalEntry"];
export type MergeJournalPage = Schemas["MergeJournalPage"];
export type MergeJournalDetail = Schemas["MergeJournalDetail"];
export type OwnerArtwork = Schemas["OwnerArtwork"];
export type OwnerArtworkPage = Schemas["OwnerArtworkPage"];
export type OwnerArtworkDetail = Schemas["OwnerArtworkDetail"];
export type ArtworkDerivative = Schemas["ArtworkDerivative"];
export type ArtworkPruneResult = Schemas["ArtworkPruneResult"];
export type ArtworkCachePruneResult = Schemas["ArtworkCachePruneResult"];
export type ArtworkSearchBatch = Schemas["ArtworkSearchBatch"];
export type ArtworkSearchTarget = Schemas["ArtworkSearchTarget"];
export type ArtworkSearchDetail = Schemas["ArtworkSearchDetail"];
export type ArtworkSearchList = Schemas["ArtworkSearchList"];
export type ArtworkSearchPreview = Schemas["ArtworkSearchPreview"];
export type ArtworkSearchRequest = Schemas["ArtworkSearchRequest"];
export type ArtworkProviders = Schemas["ArtworkProviders"];
export type ArtistArtworkSummary = Schemas["ArtistArtworkSummary"];
export type ArtworkLockResult = Schemas["ArtworkLockResult"];
export type ArtworkRestoreResult = Schemas["ArtworkRestoreResult"];
export type ArtworkNightlyPreview = Schemas["ArtworkNightlyPreview"];
export type ArtworkNightlyRun = Schemas["ArtworkNightlyRun"];
export type ArtworkExclusion = Schemas["ArtworkExclusion"];
export type ArtworkExclusionList = Schemas["ArtworkExclusionList"];
export type ArtworkAlternative = Schemas["ArtworkAlternative"];
export type ArtworkAlternativesResponse = Schemas["ArtworkAlternativesResponse"];
export type ArtworkAlternativeSelectRequest =
  Schemas["ArtworkAlternativeSelectRequest"];
export type ArtworkAlternativeSelected = Schemas["ArtworkAlternativeSelected"];
export type ArtworkIdentityResolution = Schemas["ArtworkIdentityResolution"];
export type ArtworkIdentityState = Schemas["ArtworkIdentityState"];
export type ArtworkAlternativeRequest = Schemas["ArtworkAlternativeRequest"];

// DP-06/DP-07 — dynamic playlist definitions, evaluation and interchange.
export type DynamicPlaylistDefinition = Schemas["DynamicPlaylistDefinition"];
export type DynamicPlaylistPage = Schemas["DynamicPlaylistPage"];
export type DynamicPlaylistCreate = Schemas["DynamicPlaylistCreate"];
export type DynamicPlaylistUpdate = Schemas["DynamicPlaylistUpdate"];
export type DynamicPlaylistActive = Schemas["DynamicPlaylistActive"];
export type DynamicPlaylistRevision = Schemas["DynamicPlaylistRevision"];
export type DynamicPlaylistCreated = Schemas["DynamicPlaylistCreated"];
export type DynamicPlaylistResultPolicy = Schemas["DynamicPlaylistResultPolicy"];
export type DynamicPlaylistPermissions = Schemas["DynamicPlaylistPermissions"];
export type PlaylistEvaluationItem = Schemas["PlaylistEvaluationItem"];
export type PlaylistEvaluationPage = Schemas["PlaylistEvaluationPage"];
export type PlaylistPreviewRequest = Schemas["PlaylistPreviewRequest"];
export type PlaylistEvaluationCreate = Schemas["PlaylistEvaluationCreate"];
export type DynamicPlaylistDefinitionSource =
  Schemas["DynamicPlaylistDefinitionSource"];
export type DynamicPlaylistDefinitionDocument =
  Schemas["DynamicPlaylistDefinitionDocument"];
export type PlaylistSnapshot = Schemas["PlaylistSnapshot"];
export type PlaylistSnapshotTrack = Schemas["PlaylistSnapshotTrack"];
export type DefinitionImportPreview = Schemas["DefinitionImportPreview"];
export type DefinitionImportApplyResult = Schemas["DefinitionImportApplyResult"];
export type DefinitionImportMode = "create" | "replace" | "copy";
export type CommunitySharing = Schemas["CommunitySharing"];
export type MqlField = Schemas["MqlField"];
export type MqlRegistry = Schemas["MqlRegistry"];
export type MqlError = Schemas["MqlError"];
export type MqlValidation = Schemas["MqlValidation"];

// Legacy listener-state import (melodee-user-state/1).
export type UserStateDocument = Schemas["UserStateDocument"];
export type ImportPreviewRequest = Schemas["ImportPreviewRequest"];
export type ImportPreviewResponse = Schemas["ImportPreviewResponse"];
export type ImportPlan = Schemas["ImportPlan"];
export type ImportPlanItem = Schemas["ImportPlanItem"];
export type ImportPlanDetail = Schemas["ImportPlanDetail"];
export type ImportPlanList = Schemas["ImportPlanList"];
export type UnresolvedReference = Schemas["UnresolvedReference"];
export type UnresolvedList = Schemas["UnresolvedList"];
export type ImportApplyResponse = Schemas["ImportApplyResponse"];
export type ImportStats = Schemas["ImportStats"];

// Entity-level listener state (Artist/Release heart and rating).
export type ArtistFavorite = Schemas["ArtistFavorite"];
export type ReleaseFavorite = Schemas["ReleaseFavorite"];
export type ArtistListenerState = Schemas["ArtistListenerState"];
export type ReleaseListenerState = Schemas["ReleaseListenerState"];

// Local MusicBrainz PostgreSQL mirror (ADR-0104).
export type MusicbrainzMirrorCounts = Schemas["MusicbrainzMirrorCounts"];
export type MusicbrainzActiveSyncJob = Schemas["MusicbrainzActiveSyncJob"];
export type MusicbrainzMirrorStatus = Schemas["MusicbrainzMirrorStatus"];
export type MusicbrainzSyncRequest = Schemas["MusicbrainzSyncRequest"];
export type MusicbrainzSyncStarted = Schemas["MusicbrainzSyncStarted"];
export type MusicbrainzArtist = Schemas["MusicbrainzArtist"];
export type MusicbrainzArtistList = Schemas["MusicbrainzArtistList"];
export type MusicbrainzRelease = Schemas["MusicbrainzRelease"];
export type MusicbrainzReleaseList = Schemas["MusicbrainzReleaseList"];
export type MusicbrainzLinkReleaseRequest = Schemas["MusicbrainzLinkReleaseRequest"];
export type MusicbrainzLinkReleaseResult = Schemas["MusicbrainzLinkReleaseResult"];
export type AdminLogEntry = Schemas["AdminLogEntry"];
export type AdminLogsPage = Schemas["AdminLogsPage"];

// Curations, Acclaim and Accolades (ADR-0106–ADR-0109).
export type Curation = Schemas["Curation"];
export type CurationEntry = Schemas["CurationEntry"];
export type CurationEntryPage = Schemas["CurationEntryPage"];
export type CurationEdition = Schemas["CurationEdition"];
export type CurationMutationResult = Schemas["CurationMutationResult"];
export type CurationSource = Schemas["CurationSource"];
export type CurationSourceCreate = Schemas["CurationSourceCreate"];
export type CurationSourceUpdate = Schemas["CurationSourceUpdate"];
export type CurationImportSummary = Schemas["CurationImportSummary"];
export type CurationImportDetail = Schemas["CurationImportDetail"];
export type CurationImportCreate = Schemas["CurationImportCreate"];
export type CurationImportCreated = Schemas["CurationImportCreated"];
export type CurationImportEntry = Schemas["CurationImportEntry"];
export type CurationImportRow = Schemas["CurationImportRow"];
export type CurationImportDiagnostic = Schemas["CurationImportDiagnostic"];
export type CurationMetadata = Schemas["CurationMetadata"];
export type CurationTarget = Schemas["CurationTarget"];
export type PortableCuration = Schemas["PortableCuration"];
export type CurationReference = Schemas["CurationReference"];
export type CurationReferenceMembership = Schemas["CurationReferenceMembership"];
export type CurationPolicy = Schemas["CurationPolicy"];
export type CurationPolicyBody = Schemas["CurationPolicyBody"];
export type CurationPolicyPreview = Schemas["CurationPolicyPreview"];
export type CurationPolicyStateCounts = Schemas["CurationPolicyStateCounts"];
export type CurationRevisionBody = Schemas["CurationRevisionBody"];
export type CurationUpdateBody = Schemas["CurationUpdateBody"];
export type CurationApplyBody = Schemas["CurationApplyBody"];
export type CurationPreferenceBody = Schemas["CurationPreferenceBody"];
export type CurationMergeBody = Schemas["CurationMergeBody"];
export type CurationSplitBody = Schemas["CurationSplitBody"];
export type CurationCandidateDecision = Schemas["CurationCandidateDecision"];
export type CurationCandidateResult = Schemas["CurationCandidateResult"];
export type CurationEntrySplitBody = Schemas["CurationEntrySplitBody"];
export type CurationMissingReport = Schemas["CurationMissingReport"];
export type CurationMissingRow = Schemas["CurationMissingRow"];
export type CurationAcclaimReport = Schemas["CurationAcclaimReport"];
export type CurationAcclaimItem = Schemas["CurationAcclaimItem"];
export type CurationAcclaimExplanation = Schemas["CurationAcclaimExplanation"];
export type CurationCard = Schemas["CurationCard"];
export type CurationCardPage = Schemas["CurationCardPage"];
export type CurationOverview = Schemas["CurationOverview"];
export type CurationCompletionRow = Schemas["CurationCompletionRow"];
export type CurationAppearanceRow = Schemas["CurationAppearanceRow"];
export type CurationMissingArtistRow = Schemas["CurationMissingArtistRow"];
export type CurationByArtistRow = Schemas["CurationByArtistRow"];
export type CurationDecadeGenreRow = Schemas["CurationDecadeGenreRow"];
export type CurationOverlapRow = Schemas["CurationOverlapRow"];
export type CurationSourceRow = Schemas["CurationSourceRow"];
export type CurationProgressReport = Schemas["CurationProgressReport"];
export type CurationAcquisitionPlanRequest = Schemas["CurationAcquisitionPlanRequest"];
export type CurationAcquisitionPlan = Schemas["CurationAcquisitionPlan"];
export type CurationSavedView = Schemas["CurationSavedView"];
export type CurationSavedViewRequest = Schemas["CurationSavedViewRequest"];
export type CurationRepairRequest = Schemas["CurationRepairRequest"];
export type CurationRepairResult = Schemas["CurationRepairResult"];
