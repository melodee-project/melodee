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
export type StorageAsset = Schemas["StorageAssetInventoryItem"];
export type StorageAssetPage = Schemas["StorageAssetInventoryPage"];
export type InboundEntry = Schemas["InboundEntry"];
export type MoveJobResult = Schemas["MoveJobResult"];
export type MoveResult = Schemas["MoveResult"];

export type ReportCatalog = Schemas["ReportCatalog"];
export type ReportStorage = Schemas["ReportStorage"];
export type ReportProviders = Schemas["ReportProviders"];
export type ReportJobs = Schemas["ReportJobs"];
export type ReportQuality = Schemas["ReportQuality"];
export type ReportIngestion = Schemas["ReportIngestion"];
export type ReportSnapshotMeta = Schemas["ReportSnapshotMeta"];
export type SnapshotCreated = Schemas["SnapshotCreated"];
export type SnapshotKind = "catalog" | "storage" | "quality" | "jobs" | "providers";

export type AdminAccount = Schemas["AdminAccount"];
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
export type ArtistDetail = Schemas["ArtistDetail"];
export type ArtistAlias = Schemas["ArtistAlias"];
export type TrackCredit = Schemas["TrackCredit"];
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
