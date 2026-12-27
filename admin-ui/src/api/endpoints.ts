import {
  deleteJson,
  deleteNoContent,
  getBlob,
  getJson,
  getReadiness,
  getText,
  patchJson,
  postBinary,
  postForm,
  postJson,
  postJsonNoBody,
  postNoContent,
  putJson,
  putNoContent,
} from "./transport";
import type {
  AccountAvatar,
  AccountCapability,
  AccountSession,
  OwnerArtworkPage,
  OwnerArtworkDetail,
  MergeJournalPage,
  MergeJournalDetail,
  EditResult,
  AdminArtistAlias,
  AdminArtistAliasPage,
  ArtistDetail,
  ArtistMergePreview,
  ArtistMergeReport,
  ArtistMergeReportMeta,
  AdminEditingVocabulary,
  AdminInvitationPage,
  AdminInvitationCreated,
  AdminAccount,
  AdminAccountPage,
  AdminLogsPage,
  ArtworkResponse,
  ArtworkSearchBatch,
  ArtworkSearchDetail,
  ArtworkSearchList,
  ArtworkSearchPreview,
  ArtworkSearchRequest,
  ArtworkNightlyPreview,
  ArtworkNightlyRun,
  ArtworkExclusionList,
  ArtworkAlternativesResponse,
  ArtworkAlternativeSelectRequest,
  ArtworkAlternativeSelected,
  ArtworkIdentityState,
  ArtworkAlternativeRequest,
  ArtworkProviders,
  ArtistArtworkSummary,
  ArtworkLockResult,
  ArtworkRestoreResult,
  Assessment,
  AuthCapabilities,
  AuthMailDiagnostics,
  AutomationScope,
  AutomationToken,
  AutomationTokenIssued,
  CalibrationReport,
  Capabilities,
  CatalogDeletionReport,
  CompatibilityCredential,
  CompatibilityCredentialCreated,
  CompatibilityCredentialList,
  CompatibilityProtocol,
  CorrectionDocument,
  CorrectionImportReport,
  GenreRegistry,
  ArtistFavorite,
  ArtistListenerState,
  ImportApplyResponse,
  ImportPlan,
  ImportPlanDetail,
  ImportPlanList,
  ImportPreviewResponse,
  InboundAction,
  SidecarInspectionReport,
  SidecarInspectorManifest,
  InboundEntry,
  InboundReviewSummary,
  InboxNotification,
  JobControl,
  JobInventoryPage,
  JobSchedule,
  JobSnapshot,
  LegacyInventory,
  LegacyPreview,
  Liveness,
  Lock,
  MergeResult,
  MoveJobResult,
  MoveResult,
  MusicbrainzArtistList,
  MusicbrainzLinkReleaseRequest,
  MusicbrainzLinkReleaseResult,
  MusicbrainzMirrorStatus,
  MusicbrainzReleaseList,
  MusicbrainzSyncRequest,
  MusicbrainzSyncStarted,
  NotificationDelivery,
  NotificationInbox,
  NotificationMarked,
  NotificationSubscriptionList,
  NotificationTest,
  PageArtist,
  PageRelease,
  PageTrack,
  PreferredAsset,
  Principal,
  Profile,
  ProviderCircuit,
  QueuedJob,
  ReassessResult,
  ReconcileReport,
  ReleaseDetail,
  FeatureRepairReport,
  ReleaseMergePreview,
  ReleaseMergeReportMeta,
  ReleaseMergeResult,
  StandaloneReleaseMergeReport,
  NowPlayingList,
  CatalogStats,
  ReportCatalog,
  ReportHighlights,
  ReportCompletenessPage,
  ReportIngestion,
  ReportMissingArtistArtwork,
  ReportMissingReleaseArtwork,
  ReportJobs,
  ReportProviders,
  ReportQuality,
  ReportSnapshotMeta,
  ReportStorage,
  ReviewBulkDeleteResult,
  ConfigurationReport,
  PurgeExtensionsSetting,
  DoctorReport,
  ReviewDetail,
  ReviewPage,
  Revision,
  PlaylistPage,
  Playlist,
  SearchResponse,
  ReleaseAlias,
  ReleaseAliasPage,
  ShareCreated,
  ShareSummary,
  ShareTargetKind,
  SnapshotCreated,
  SnapshotKind,
  StorageAssetPage,
  StorageAsset,
  StorageVolume,
  StorageVolumeDetail,
  TrackDetail,
  TrackTags,
  TrackTagWriteResult,
  ReleaseFavorite,
  ReleaseListenerState,
  TrackLocks,
  UnresolvedList,
  UserStateDocument,
  DynamicPlaylistDefinition,
  DynamicPlaylistPage,
  DynamicPlaylistCreate,
  DynamicPlaylistResultPolicy,
  DynamicPlaylistCreated,
  DynamicPlaylistRevision,
  PlaylistEvaluationPage,
  PlaylistPreviewRequest,
  DynamicPlaylistDefinitionDocument,
  PlaylistSnapshot,
  DefinitionImportPreview,
  DefinitionImportApplyResult,
  DefinitionImportMode,
  CommunitySharing,
  MqlRegistry,
  MqlValidation,
  Curation,
  CurationEntryPage,
  CurationEdition,
  CurationMutationResult,
  CurationSource,
  CurationSourceCreate,
  CurationSourceUpdate,
  CurationImportSummary,
  CurationImportDetail,
  CurationImportCreate,
  CurationImportCreated,
  CurationReference,
  CurationPolicy,
  CurationPolicyBody,
  CurationPolicyPreview,
  CurationRevisionBody,
  CurationUpdateBody,
  CurationApplyBody,
  CurationPreferenceBody,
  CurationMergeBody,
  CurationCandidateDecision,
  CurationCandidateResult,
  CurationSplitBody,
  CurationEntrySplitBody,
  PortableCuration,
  CurationMissingReport,
  CurationAcclaimReport,
  CurationAcclaimExplanation,
  CurationCardPage,
  CurationOverview,
  CurationCompletionRow,
  CurationAppearanceRow,
  CurationMissingArtistRow,
  CurationByArtistRow,
  CurationDecadeGenreRow,
  CurationOverlapRow,
  CurationSourceRow,
  CurationProgressReport,
  CurationAcquisitionPlanRequest,
  CurationAcquisitionPlan,
  CurationSavedView,
  CurationSavedViewRequest,
  CurationRepairRequest,
  CurationRepairResult,
} from "./types";

const enc = encodeURIComponent;

function query(
  params: Record<string, string | number | boolean | undefined | null>,
): string {
  const search = new URLSearchParams();
  for (const [key, value] of Object.entries(params)) {
    if (value === undefined || value === null || value === "") continue;
    search.set(key, String(value));
  }
  const text = search.toString();
  return text ? `?${text}` : "";
}

// ---------------------------------------------------------------------------
// Session, health and discovery
// ---------------------------------------------------------------------------

export const getCapabilities = (signal?: AbortSignal): Promise<Capabilities> =>
  getJson("getCapabilities", "/api/v1/capabilities", signal);

export const getAuthCapabilities = (signal?: AbortSignal): Promise<AuthCapabilities> =>
  getJson("getAuthCapabilities", "/api/v1/auth/capabilities", signal);

/** Bounded, redacted authentication-mail delivery health for operators. */
export const getAuthMailDiagnostics = (
  signal?: AbortSignal,
): Promise<AuthMailDiagnostics> =>
  getJson("getAuthMailDiagnostics", "/api/v1/admin/auth/mail-diagnostics", signal);

/** One authenticated call supplies the effective current capabilities. The
 * administration boundary uses this instead of probing administrative resource
 * endpoints to infer authority; the API remains the enforcement point. */
export const getAuthPrincipal = (signal?: AbortSignal): Promise<Principal> =>
  getJson("getAuthPrincipal", "/api/v1/auth/principal", signal);

export const getHealth = (signal?: AbortSignal): Promise<Liveness> =>
  getJson("healthz", "/healthz", signal);

export type { Readiness } from "./transport";
export { getReadiness };

export const logout = (): Promise<void> => postNoContent("/api/v1/auth/logout");

/** Fetch the served OpenAPI document as text for the drift comparison. */
export const getServedOpenApi = (signal?: AbortSignal): Promise<string> =>
  getText("/api/v1/openapi.json", signal);

export const getMetrics = (signal?: AbortSignal): Promise<string> =>
  getText("/api/v1/admin/metrics", signal);

// ---------------------------------------------------------------------------
// Catalog
// ---------------------------------------------------------------------------

export const searchCatalog = (
  q: string,
  limit: number,
  signal?: AbortSignal,
): Promise<SearchResponse> =>
  getJson("search", `/api/v1/search${query({ q, limit })}`, signal);

export const listTracks = (
  limit: number,
  cursor: string | null,
  signal?: AbortSignal,
): Promise<PageTrack> =>
  getJson("listTracks", `/api/v1/tracks${query({ limit, cursor })}`, signal);

export const getTrack = (trackId: string, signal?: AbortSignal): Promise<TrackDetail> =>
  getJson("getTrack", `/api/v1/tracks/${enc(trackId)}`, signal);

export type SortDirection = "asc" | "desc";
export type ArtistSort = "artist" | "created";
export type ReleaseSort =
  "mainArtist" | "release" | "originalYear" | "created" | "updated";

export const listArtists = (
  limit: number,
  cursor: string | null,
  signal?: AbortSignal,
  sort?: ArtistSort,
  direction?: SortDirection,
): Promise<PageArtist> =>
  getJson(
    "listArtists",
    `/api/v1/artists${query({ limit, cursor, sort, direction })}`,
    signal,
  );

export const previewArtistMerge = (
  sourceArtistId: string,
  targetArtistId: string,
  signal?: AbortSignal,
): Promise<ArtistMergePreview> =>
  postJson(
    "adminPreviewArtistMerge",
    `/api/v1/admin/artists/${enc(sourceArtistId)}/merge/preview`,
    { targetArtistId },
    { signal },
  );

export const mergeArtist = (
  sourceArtistId: string,
  body: {
    targetArtistId: string;
    reason?: string;
    mappings: { sourceReleaseId: string; targetReleaseId: string | null }[];
  },
): Promise<ArtistMergeReport> =>
  postJson(
    "adminMergeArtist",
    `/api/v1/admin/artists/${enc(sourceArtistId)}/merge`,
    body,
  );

export const listArtistMerges = (
  limit: number,
  cursor: string | null,
  signal?: AbortSignal,
): Promise<{ items: ArtistMergeReportMeta[]; nextCursor?: string | null }> =>
  getJson(
    "adminListArtistMerges",
    `/api/v1/admin/artist-merges${query({ limit, cursor })}`,
    signal,
  );

export const getArtistMerge = (
  mergeId: string,
  signal?: AbortSignal,
): Promise<ArtistMergeReport> =>
  getJson("adminGetArtistMerge", `/api/v1/admin/artist-merges/${enc(mergeId)}`, signal);

export const listReleases = (
  limit: number,
  cursor: string | null,
  signal?: AbortSignal,
  sort?: ReleaseSort,
  direction?: SortDirection,
): Promise<PageRelease> =>
  getJson(
    "listReleases",
    `/api/v1/releases${query({ limit, cursor, sort, direction })}`,
    signal,
  );

export const getRelease = (
  releaseId: string,
  signal?: AbortSignal,
): Promise<ReleaseDetail> =>
  getJson("getRelease", `/api/v1/releases/${enc(releaseId)}`, signal);

export const listGenres = (signal?: AbortSignal): Promise<GenreRegistry> =>
  getJson("listGenres", "/api/v1/genres", signal);

// ---------------------------------------------------------------------------
// Editorial corrections, locks, quality and artwork
// ---------------------------------------------------------------------------

export type LockField = {
  field: string;
  value: string;
  reason: string;
  actor?: string;
};

export const getTrackLocks = (
  trackId: string,
  signal?: AbortSignal,
): Promise<TrackLocks> =>
  getJson("adminTrackLocks", `/api/v1/admin/tracks/${enc(trackId)}/locks`, signal);

export const setTrackLock = (
  trackId: string,
  field: string,
  value: string,
  reason: string,
) =>
  putNoContent(`/api/v1/admin/tracks/${enc(trackId)}/locks/${enc(field)}`, {
    value,
    reason,
  });

export const releaseTrackLock = (trackId: string, field: string) =>
  deleteNoContent(`/api/v1/admin/tracks/${enc(trackId)}/locks/${enc(field)}`);

export const lockTrackAsset = (trackId: string, reason: string) =>
  putNoContent(`/api/v1/admin/tracks/${enc(trackId)}/asset-lock`, { reason });

export const releaseTrackAsset = (trackId: string) =>
  deleteNoContent(`/api/v1/admin/tracks/${enc(trackId)}/asset-lock`);

export const previewReleaseMerge = (
  releaseId: string,
  targetReleaseId: string,
  signal?: AbortSignal,
): Promise<ReleaseMergePreview> =>
  postJson(
    "adminPreviewReleaseMerge",
    `/api/v1/admin/releases/${enc(releaseId)}/merge/preview`,
    { targetReleaseId },
    { signal },
  );

export const mergeRelease = (
  releaseId: string,
  targetReleaseId: string,
  previewFingerprint: string,
  reason?: string,
): Promise<ReleaseMergeResult> =>
  postJson("adminMergeRelease", `/api/v1/admin/releases/${enc(releaseId)}/merge`, {
    targetReleaseId,
    previewFingerprint,
    ...(reason && reason.trim().length > 0 ? { reason: reason.trim() } : {}),
  });

export const listReleaseMerges = (
  limit: number,
  cursor: string | null,
  signal?: AbortSignal,
): Promise<{ items: ReleaseMergeReportMeta[]; nextCursor?: string | null }> =>
  getJson(
    "adminListReleaseMerges",
    `/api/v1/admin/release-merges${query({ limit, cursor })}`,
    signal,
  );

export const getReleaseMerge = (
  mergeId: string,
  signal?: AbortSignal,
): Promise<StandaloneReleaseMergeReport> =>
  getJson(
    "adminGetReleaseMerge",
    `/api/v1/admin/release-merges/${enc(mergeId)}`,
    signal,
  );

export const repairReleaseFeatures = (
  releaseId: string,
): Promise<FeatureRepairReport> =>
  postJsonNoBody(
    "adminRepairReleaseFeatures",
    `/api/v1/admin/releases/${enc(releaseId)}/feature-repair`,
  );

export const listReleaseAliases = (
  releaseId: string,
  limit: number,
  cursor: string | null,
  signal?: AbortSignal,
): Promise<ReleaseAliasPage> =>
  getJson(
    "adminListReleaseAliases",
    `/api/v1/admin/releases/${enc(releaseId)}/aliases${query({ limit, cursor })}`,
    signal,
  );

export const createReleaseAlias = (
  releaseId: string,
  name: string,
  scope: string,
): Promise<ReleaseAlias> =>
  postJson(
    "adminCreateReleaseAlias",
    `/api/v1/admin/releases/${enc(releaseId)}/aliases`,
    { name, scope },
  );

export const updateReleaseAlias = (
  releaseId: string,
  aliasId: string,
  name: string,
  scope: string,
): Promise<ReleaseAlias> =>
  patchJson(
    "adminUpdateReleaseAlias",
    `/api/v1/admin/releases/${enc(releaseId)}/aliases/${enc(aliasId)}`,
    { name, scope },
  );

export const deleteReleaseAlias = (releaseId: string, aliasId: string) =>
  deleteNoContent(`/api/v1/admin/releases/${enc(releaseId)}/aliases/${enc(aliasId)}`);

export const getReleaseLocks = (
  releaseId: string,
  signal?: AbortSignal,
): Promise<Lock[]> =>
  getJson(
    "adminReleaseLocks",
    `/api/v1/admin/releases/${enc(releaseId)}/locks`,
    signal,
  );

export const setReleaseLock = (
  releaseId: string,
  field: string,
  value: string,
  reason: string,
) =>
  putNoContent(`/api/v1/admin/releases/${enc(releaseId)}/locks/${enc(field)}`, {
    value,
    reason,
  });

export const releaseReleaseLock = (releaseId: string, field: string) =>
  deleteNoContent(`/api/v1/admin/releases/${enc(releaseId)}/locks/${enc(field)}`);

export const getArtistLocks = (
  artistId: string,
  signal?: AbortSignal,
): Promise<Lock[]> =>
  getJson("adminArtistLocks", `/api/v1/admin/artists/${enc(artistId)}/locks`, signal);

export const setArtistLock = (
  artistId: string,
  field: string,
  value: string,
  reason: string,
) =>
  putNoContent(`/api/v1/admin/artists/${enc(artistId)}/locks/${enc(field)}`, {
    value,
    reason,
  });

export const releaseArtistLock = (artistId: string, field: string) =>
  deleteNoContent(`/api/v1/admin/artists/${enc(artistId)}/locks/${enc(field)}`);

export const listArtistAliases = (
  artistId: string,
  limit: number,
  cursor: string | null,
  signal?: AbortSignal,
): Promise<AdminArtistAliasPage> =>
  getJson(
    "adminListArtistAliases",
    `/api/v1/admin/artists/${enc(artistId)}/aliases${query({ limit, cursor })}`,
    signal,
  );

export const createArtistAlias = (artistId: string, name: string, scope: string) =>
  postNoContent(`/api/v1/admin/artists/${enc(artistId)}/aliases`, { name, scope });

export const updateArtistAlias = (
  artistId: string,
  aliasId: string,
  name: string,
  scope: string,
): Promise<AdminArtistAlias> =>
  patchJson(
    "adminUpdateArtistAlias",
    `/api/v1/admin/artists/${enc(artistId)}/aliases/${enc(aliasId)}`,
    { name, scope },
  );

export const deleteArtistAlias = (artistId: string, aliasId: string) =>
  deleteNoContent(`/api/v1/admin/artists/${enc(artistId)}/aliases/${enc(aliasId)}`);

export interface ArtistRelationshipEvidenceDto {
  sourceKind: string;
  sourceRef?: string;
  evidenceSummary: string;
  confidence?: string;
  recordedBy?: string;
  createdAtMillis: number;
}

export interface ArtistRelationshipDto {
  id: string;
  direction: string;
  relationshipType: string;
  label: string;
  sourceArtistId: string;
  targetArtistId: string;
  relatedArtistId: string;
  relatedArtistName: string;
  relatedArtistRetired: boolean;
  startYear?: number;
  startMonth?: number;
  startDay?: number;
  endYear?: number;
  endMonth?: number;
  endDay?: number;
  ended: boolean;
  verificationStatus: string;
  verifiedBy?: string;
  verifiedAtMillis?: number;
  notes?: string;
  createdAtMillis: number;
  updatedAtMillis: number;
  evidence?: ArtistRelationshipEvidenceDto[];
}

export interface ArtistRelationshipListDto {
  items: ArtistRelationshipDto[];
}

export const adminListArtistRelationships = (
  artistId: string,
  signal?: AbortSignal,
): Promise<ArtistRelationshipListDto> =>
  getJson(
    "adminListArtistRelationships",
    `/api/v1/admin/artists/${enc(artistId)}/relationships`,
    signal,
  );

export const adminCreateArtistRelationship = (
  artistId: string,
  body: {
    relatedArtistId: string;
    direction?: "outgoing" | "incoming";
    relationshipType: string;
    startYear?: number | null;
    startMonth?: number | null;
    startDay?: number | null;
    endYear?: number | null;
    endMonth?: number | null;
    endDay?: number | null;
    ended?: boolean;
    verificationStatus?: "unverified" | "verified" | "rejected";
    notes?: string | null;
    evidenceSourceKind?: string;
    evidenceSourceRef?: string | null;
    evidenceSummary?: string;
    evidenceConfidence?: string | null;
  },
): Promise<ArtistRelationshipDto> =>
  postJson(
    "adminCreateArtistRelationship",
    `/api/v1/admin/artists/${enc(artistId)}/relationships`,
    body,
  );

export const adminUpdateArtistRelationship = (
  relationshipId: string,
  body: {
    startYear?: number | null;
    startMonth?: number | null;
    startDay?: number | null;
    endYear?: number | null;
    endMonth?: number | null;
    endDay?: number | null;
    updateDates?: boolean;
    ended?: boolean;
    verificationStatus?: "unverified" | "verified" | "rejected";
    notes?: string | null;
    appendEvidenceSummary?: string | null;
  },
): Promise<ArtistRelationshipDto> =>
  patchJson(
    "adminUpdateArtistRelationship",
    `/api/v1/admin/artist-relationships/${enc(relationshipId)}`,
    body,
  );

export const adminDeleteArtistRelationship = (relationshipId: string) =>
  deleteNoContent(`/api/v1/admin/artist-relationships/${enc(relationshipId)}`);

export const recordMatchDecision = (body: {
  scopeNamespace: string;
  scopeValue: string;
  subjectKind: "artist" | "release" | "track";
  subjectId: string;
  decision: "accept" | "reject";
  evidenceRef?: string | null;
  reason: string;
}): Promise<{ id: string; decision: string }> =>
  postJson("adminRecordMatchDecision", "/api/v1/admin/match-decisions", body);

export const listReviews = (
  limit: number,
  cursor: string | null,
  signal?: AbortSignal,
): Promise<ReviewPage> =>
  getJson(
    "adminListReviews",
    `/api/v1/admin/reviews${query({ limit, cursor })}`,
    signal,
  );

export const getReview = (
  reviewId: string,
  signal?: AbortSignal,
): Promise<ReviewDetail> =>
  getJson("adminGetReview", `/api/v1/admin/reviews/${enc(reviewId)}`, signal);

export const resolveReview = (
  reviewId: string,
  state: "resolved" | "rejected",
  note: string,
) => postNoContent(`/api/v1/admin/reviews/${enc(reviewId)}/resolve`, { state, note });

export const bulkDeleteReviews = (
  reviewIds: string[],
  deleteTracks = true,
): Promise<ReviewBulkDeleteResult> =>
  postJson("adminBulkDeleteReviews", "/api/v1/admin/reviews/bulk-delete", {
    reviewIds,
    deleteTracks,
  });

export const getAdminConfiguration = (
  signal?: AbortSignal,
): Promise<ConfigurationReport> =>
  getJson("adminGetConfiguration", "/api/v1/admin/configuration", signal);

export const updateAdminPurgeExtensions = (
  extensions: string,
): Promise<PurgeExtensionsSetting> =>
  putJson(
    "adminUpdatePurgeExtensions",
    "/api/v1/admin/configuration/purge-extensions",
    {
      extensions,
    },
  );

export const getAdminDoctor = (signal?: AbortSignal): Promise<DoctorReport> =>
  getJson("adminGetDoctor", "/api/v1/admin/doctor", signal);

export const getTrackQuality = (
  trackId: string,
  signal?: AbortSignal,
): Promise<Assessment> =>
  getJson("adminTrackQuality", `/api/v1/admin/tracks/${enc(trackId)}/quality`, signal);

/** The reassess endpoint accepts a bounded filter object. Only the documented
 * empty request and a single Track id are used by this UI. */
/**
 * Rewrite a bounded batch of stale Track assessments. The scope is the batch
 * reported in the response; there is no per-Track reassessment contract.
 */
export const reassessQuality = (limit: number): Promise<ReassessResult> =>
  postJsonNoBody<ReassessResult>(
    "adminReassessQuality",
    `/api/v1/admin/quality/reassess${query({ limit })}`,
  );

export const getQualityCalibration = (
  signal?: AbortSignal,
): Promise<CalibrationReport> =>
  getJson("adminQualityCalibration", "/api/v1/admin/quality/calibration", signal);

export const mergeTrack = (
  sourceTrackId: string,
  targetTrackId: string,
  reason: string,
): Promise<MergeResult> =>
  postJson("adminMergeTrack", `/api/v1/admin/tracks/${enc(sourceTrackId)}/merge`, {
    targetTrackId,
    reason,
  });

export const splitMerge = (mergeId: string, reason: string) =>
  postNoContent(`/api/v1/admin/merges/${enc(mergeId)}/split`, { reason });

export const setReleaseClassification = (
  releaseId: string,
  classification: string,
  expectedRevision: number,
  reason: string,
): Promise<Revision> =>
  putJson(
    "adminSetReleaseClassification",
    `/api/v1/admin/releases/${enc(releaseId)}/classification`,
    { classification, expectedRevision, reason },
  );

export const setPreferredAsset = (trackId: string, assetId: string) =>
  postNoContent(`/api/v1/admin/tracks/${enc(trackId)}/preferred`, { assetId });

export const setTrackGenres = (trackId: string, genres: string[]): Promise<string[]> =>
  putJson("setTrackGenres", `/api/v1/admin/tracks/${enc(trackId)}/genres`, { genres });

export const exportCorrections = (signal?: AbortSignal): Promise<CorrectionDocument> =>
  getJson("adminExportCorrections", "/api/v1/admin/corrections/export", signal);

/**
 * Import a portable correction document. The committed API accepts
 * `?dryRun=true|false`, but the pinned OpenAPI does not publish that query
 * parameter. The UI exposes the validated dry run and keeps the applying import
 * disabled until the contract documents preview semantics (`contract-gaps.md`).
 */
export const importCorrections = (
  document: CorrectionDocument,
  dryRun: boolean,
): Promise<CorrectionImportReport> =>
  postJson(
    "adminImportCorrections",
    `/api/v1/admin/corrections/import${query({ dryRun })}`,
    document,
  );

export const uploadArtwork = (
  ownerKind: string,
  ownerId: string,
  file: Blob,
  contentType: "image/jpeg" | "image/png" | "image/webp",
): Promise<ArtworkResponse> =>
  postBinary(
    "adminUploadArtwork",
    `/api/v1/admin/artworks/${enc(ownerKind)}/${enc(ownerId)}`,
    file,
    contentType,
  );

export const fetchProviderArtwork = (
  ownerKind: string,
  ownerId: string,
  url: string,
): Promise<ArtworkResponse> =>
  postJson(
    "adminFetchProviderArtwork",
    `/api/v1/admin/artworks/${enc(ownerKind)}/${enc(ownerId)}/fetch`,
    { url },
  );

export const getArtworkVariant = (
  basePath: string,
  size: number,
  signal?: AbortSignal,
): Promise<Blob> => getBlob(`${basePath}/${size}`, signal);

/** Variant base path for one artwork revision (append a size to fetch bytes). */
export const artworkVariantBase = (artworkId: string, revision: number): string =>
  `/api/v1/artworks/${enc(artworkId)}/${revision}`;

/**
 * Stable current-artwork URL for a catalog owner. The API serves the owner's
 * cover or its built-in placeholder, so an `<img>` source never produces a 404
 * just because no artwork has been registered yet.
 */
export const ownerArtworkUrl = (
  ownerKind: "artist" | "release" | "track" | "playlist" | "curation",
  ownerId: string,
): string => `/api/v1/artworks/${enc(ownerKind)}/${enc(ownerId)}`;

export const pruneArtwork = (keepRevisions: number) =>
  postJson<{ keepRevisions: number; removed: number; filesRemoved: number }>(
    "adminPruneArtwork",
    "/api/v1/admin/artworks/prune",
    { keepRevisions },
  );

export const pruneArtworkCache = (maxBytes: number) =>
  postJson<{
    maxBytes: number;
    beforeBytes: number;
    afterBytes: number;
    removedVariants: number;
    filesRemoved: number;
  }>("adminPruneArtworkCache", "/api/v1/admin/artworks/prune-cache", { maxBytes });

// ---------------------------------------------------------------------------
// Artwork discovery and replacement (ADR-0100)
// ---------------------------------------------------------------------------

export const getArtistArtworkSummary = (
  artistId: string,
  purpose: "front" | "artist_portrait" | "artist_logo" = "front",
  signal?: AbortSignal,
): Promise<ArtistArtworkSummary> =>
  getJson(
    "adminArtistArtworkSummary",
    `/api/v1/admin/artists/${enc(artistId)}/artwork-summary${query({ purpose })}`,
    signal,
  );

export const previewArtworkSearch = (
  body: ArtworkSearchRequest,
): Promise<ArtworkSearchPreview> =>
  postJson("adminPreviewArtworkSearch", "/api/v1/admin/artwork-searches/preview", body);

export const submitArtworkSearch = (
  body: ArtworkSearchRequest,
  idempotencyKey?: string,
): Promise<ArtworkSearchBatch> =>
  postJson(
    "adminSubmitArtworkSearch",
    "/api/v1/admin/artwork-searches",
    body,
    idempotencyKey ? { headers: { "Idempotency-Key": idempotencyKey } } : undefined,
  );

export const getArtworkSearch = (
  searchId: string,
  limit = 50,
  cursor: string | null = null,
  signal?: AbortSignal,
): Promise<ArtworkSearchDetail> =>
  getJson(
    "adminGetArtworkSearch",
    `/api/v1/admin/artwork-searches/${enc(searchId)}${query({ limit, cursor })}`,
    signal,
  );

export const listArtworkSearches = (signal?: AbortSignal): Promise<ArtworkSearchList> =>
  getJson("adminListArtworkSearches", "/api/v1/admin/artwork-searches", signal);

export const previewNightlyArtwork = (
  signal?: AbortSignal,
): Promise<ArtworkNightlyPreview> =>
  getJson(
    "adminPreviewNightlyArtwork",
    "/api/v1/admin/artwork-searches/nightly-preview",
    signal,
  );

export const runNightlyArtwork = (): Promise<ArtworkNightlyRun> =>
  postJsonNoBody(
    "adminRunNightlyArtwork",
    "/api/v1/admin/artwork-searches/nightly-run",
  );

export const searchArtworkAlternatives = (body: {
  ownerKind: "artist" | "release";
  ownerId: string;
  purpose: "front" | "artist_portrait" | "artist_logo";
}): Promise<ArtworkAlternativeRequest> =>
  postJson(
    "adminSearchArtworkAlternatives",
    "/api/v1/admin/artwork-alternatives",
    body,
  );

export const getArtworkAlternatives = (
  requestId: string,
  signal?: AbortSignal,
): Promise<ArtworkAlternativesResponse> =>
  getJson(
    "adminGetArtworkAlternativeRequest",
    `/api/v1/admin/artwork-alternatives/${enc(requestId)}`,
    signal,
  );

export const selectArtworkAlternative = (
  candidateId: string,
  body: ArtworkAlternativeSelectRequest,
): Promise<ArtworkAlternativeSelected> =>
  postJson(
    "adminSelectArtworkAlternative",
    `/api/v1/admin/artwork-alternatives/${enc(candidateId)}/select`,
    body,
  );

export const cancelArtworkSearch = (searchId: string): Promise<ArtworkSearchBatch> =>
  postJsonNoBody(
    "adminCancelArtworkSearch",
    `/api/v1/admin/artwork-searches/${enc(searchId)}/cancel`,
  );

export const getArtworkProviders = (signal?: AbortSignal): Promise<ArtworkProviders> =>
  getJson("adminListArtworkProviders", "/api/v1/admin/artwork-providers", signal);

export const lockArtworkPurpose = (
  ownerKind: "artist" | "release",
  ownerId: string,
  purpose: "front" | "artist_portrait" | "artist_logo",
  reason: string,
): Promise<ArtworkLockResult> =>
  postJson(
    "adminLockArtworkPurpose",
    `/api/v1/admin/artworks/${enc(ownerKind)}/${enc(ownerId)}/lock`,
    { purpose, reason },
  );

export const unlockArtworkPurpose = (
  ownerKind: "artist" | "release",
  ownerId: string,
  purpose: "front" | "artist_portrait" | "artist_logo",
): Promise<ArtworkLockResult> =>
  deleteJson(
    "adminUnlockArtworkPurpose",
    `/api/v1/admin/artworks/${enc(ownerKind)}/${enc(ownerId)}/lock${query({ purpose })}`,
  );

export const getOwnerIdentity = (
  ownerKind: "artist" | "release",
  ownerId: string,
  signal?: AbortSignal,
): Promise<ArtworkIdentityState> =>
  getJson(
    "adminGetArtworkIdentity",
    `/api/v1/admin/artworks/${ownerKind}/${enc(ownerId)}/identity`,
    signal,
  );

export const listArtworkExclusions = (
  ownerKind: "artist" | "release",
  ownerId: string,
  signal?: AbortSignal,
): Promise<ArtworkExclusionList> =>
  getJson(
    "adminListArtworkExclusions",
    `/api/v1/admin/artworks/${enc(ownerKind)}/${enc(ownerId)}/exclusions`,
    signal,
  );

export const revokeArtworkExclusion = (
  ownerKind: "artist" | "release",
  ownerId: string,
  exclusionId: string,
): Promise<{ revoked: boolean }> =>
  deleteJson(
    "adminRevokeArtworkExclusion",
    `/api/v1/admin/artworks/${enc(ownerKind)}/${enc(ownerId)}/exclusions/${enc(exclusionId)}`,
  );

export const restoreArtwork = (
  ownerKind: "artist" | "release",
  ownerId: string,
  body: { artworkId: string; expectedArtworkId: string; expectedRevision: number },
): Promise<ArtworkRestoreResult> =>
  postJson(
    "adminRestoreArtwork",
    `/api/v1/admin/artworks/${enc(ownerKind)}/${enc(ownerId)}/restore`,
    body,
  );

// ---------------------------------------------------------------------------
// Jobs, schedules and controls
// ---------------------------------------------------------------------------

export type JobFilters = {
  state?: string;
  kind?: string;
  schedule?: string;
  volume?: string;
  active?: boolean;
  fromMillis?: number;
  toMillis?: number;
};

export const listJobs = (
  limit: number,
  cursor: string | null,
  filters: JobFilters,
  signal?: AbortSignal,
): Promise<JobInventoryPage> =>
  getJson(
    "adminListJobs",
    `/api/v1/admin/jobs${query({ limit, cursor, ...filters })}`,
    signal,
  );

export const getJob = (jobId: string, signal?: AbortSignal): Promise<JobSnapshot> =>
  getJson("adminGetJob", `/api/v1/admin/jobs/${enc(jobId)}`, signal);

export const cancelJob = (jobId: string, reason: string): Promise<JobSnapshot> =>
  postJson("adminCancelJob", `/api/v1/admin/jobs/${enc(jobId)}/cancel`, { reason });

export const retryJob = (jobId: string, reason: string): Promise<JobSnapshot> =>
  postJson("adminRetryJob", `/api/v1/admin/jobs/${enc(jobId)}/retry`, { reason });

export const enqueueIngest = (body: {
  volume: string;
  sourcePath: string;
  generation: number;
  currentYear: number;
  mainArtistKind: string;
  creditKind: string;
}): Promise<QueuedJob> => postJson("enqueueIngest", "/api/v1/admin/jobs/ingest", body);

export const enqueueNormalize = (body: {
  volume: string;
  sourcePath: string;
  outputPath: string;
}): Promise<QueuedJob> =>
  postJson("enqueueNormalize", "/api/v1/admin/jobs/normalize", body);

export const listJobControls = (signal?: AbortSignal): Promise<JobControl[]> =>
  getJson("adminListJobControls", "/api/v1/admin/job-controls", signal);

export const updateJobControl = (
  kind: string,
  body: {
    enabled: boolean;
    paused: boolean;
    maxRunning: number;
    priorityDelta: number;
    timeoutMs: number;
    maxAttempts: number;
    retryDelayMs: number;
    batchSize: number;
    expectedRevision: number;
  },
): Promise<Revision> =>
  putJson("adminUpdateJobControl", `/api/v1/admin/job-controls/${enc(kind)}`, body);

export const listJobSchedules = (signal?: AbortSignal): Promise<JobSchedule[]> =>
  getJson("adminListJobSchedules", "/api/v1/admin/job-schedules", signal);

export const createJobSchedule = (body: {
  kind: string;
  intervalMs: number;
  nextRunAtMillis: number;
  overlapPolicy?: string;
  payload?: string | null;
}): Promise<JobSchedule> =>
  postJson("adminCreateJobSchedule", "/api/v1/admin/job-schedules", body);

export const updateJobSchedule = (
  scheduleId: string,
  enabled: boolean,
  expectedRevision: number,
): Promise<Revision> =>
  putJson("adminUpdateJobSchedule", `/api/v1/admin/job-schedules/${enc(scheduleId)}`, {
    enabled,
    expectedRevision,
  });

export const deleteJobSchedule = (scheduleId: string): Promise<void> =>
  deleteNoContent(`/api/v1/admin/job-schedules/${enc(scheduleId)}`);

export const runDueJobSchedules = (): Promise<{ enqueued: number }> =>
  postJson("adminRunDueJobSchedules", "/api/v1/admin/job-schedules/run-due", {});

// ---------------------------------------------------------------------------
// Storage
// ---------------------------------------------------------------------------

export const listStorageVolumes = (signal?: AbortSignal): Promise<StorageVolume[]> =>
  getJson("adminListStorageVolumes", "/api/v1/admin/storage/volumes", signal);

export const getStorageVolume = (
  volumeId: string,
  signal?: AbortSignal,
): Promise<StorageVolumeDetail> =>
  getJson(
    "adminGetStorageVolumeDetail",
    `/api/v1/admin/storage/volumes/${enc(volumeId)}`,
    signal,
  );

export const updateStorageVolume = (
  volumeId: string,
  body: {
    status: string;
    priority: number;
    minFreeBytes?: number;
    expectedOwnerEpoch: number;
  },
): Promise<StorageVolume> =>
  putJson(
    "adminUpdateStorageVolume",
    `/api/v1/admin/storage/volumes/${enc(volumeId)}`,
    body,
  );

export type AssetFilters = {
  volume?: string;
  format?: string;
  availability?: string;
  integrity?: string;
  preferred?: boolean;
  quarantined?: boolean;
  locked?: boolean;
  track?: string;
  fromMillis?: number;
  toMillis?: number;
};

export const listStorageAssets = (
  limit: number,
  cursor: string | null,
  filters: AssetFilters,
  signal?: AbortSignal,
): Promise<StorageAssetPage> =>
  getJson(
    "adminListStorageAssets",
    `/api/v1/admin/storage/assets${query({ limit, cursor, ...filters })}`,
    signal,
  );

export const browseInbound = (
  volume: string,
  path: string,
  limit: number,
  signal?: AbortSignal,
): Promise<InboundEntry[]> =>
  getJson(
    "adminBrowseInbound",
    `/api/v1/admin/storage/inbound${query({ volume, path, limit })}`,
    signal,
  );

export const browseInboundReviews = (
  volume: string,
  path: string,
  limit: number,
  reviewLimit: number,
  signal?: AbortSignal,
): Promise<InboundReviewSummary> =>
  getJson(
    "adminBrowseInboundReviews",
    `/api/v1/admin/storage/inbound/reviews${query({
      volume,
      path,
      limit,
      reviewLimit,
    })}`,
    signal,
  );

export const inboundAction = (
  volume: string,
  path: string,
  action: "retry" | "ignore" | "unignore" | "metadata",
  reason?: string,
  metadata?: Record<string, unknown>,
  signal?: AbortSignal,
): Promise<InboundAction> =>
  postJson(
    "adminInboundAction",
    `/api/v1/admin/storage/inbound/actions`,
    {
      volume,
      path,
      action,
      reason: reason ?? null,
      metadata: metadata ?? null,
    },
    { signal },
  );

export const enqueueStorageMove = (
  assetId: string,
  targetVolumeId: string,
): Promise<MoveJobResult> =>
  postJson(
    "adminEnqueueStorageMove",
    `/api/v1/admin/storage/assets/${enc(assetId)}/move-jobs`,
    { targetVolumeId },
  );

/** Direct synchronous move. The UI prefers the durable move-job endpoint and
 * exposes this only with a documented warning. */
export const moveAssetDirect = (
  assetId: string,
  targetVolumeId: string,
  targetOwnerEpoch: number,
): Promise<MoveResult> =>
  postJson("adminMoveAsset", `/api/v1/admin/storage/assets/${enc(assetId)}/move`, {
    targetVolumeId,
    targetOwnerEpoch,
  });

export const quarantineAsset = (assetId: string): Promise<void> =>
  postNoContent(`/api/v1/admin/storage/assets/${enc(assetId)}/quarantine`);

export const releaseAssetQuarantine = (assetId: string): Promise<void> =>
  postNoContent(`/api/v1/admin/storage/assets/${enc(assetId)}/release-quarantine`);

// ---------------------------------------------------------------------------
// Reports
// ---------------------------------------------------------------------------

export type ReportRange = {
  fromMillis?: number;
  toMillis?: number;
  timezone?: string;
};

function reportParams(range: ReportRange): string {
  return query({
    format: "json",
    fromMillis: range.fromMillis,
    toMillis: range.toMillis,
    timezone: range.timezone,
  });
}

export const getCatalogStats = (signal?: AbortSignal): Promise<CatalogStats> =>
  getJson("catalogStatistics", "/api/v1/stats/catalog", signal);

export const getReportCatalog = (signal?: AbortSignal): Promise<ReportCatalog> =>
  getJson(
    "adminReportCatalog",
    `/api/v1/admin/reports/catalog${query({ format: "json" })}`,
    signal,
  );

export const getReportHighlights = (signal?: AbortSignal): Promise<ReportHighlights> =>
  getJson("adminReportHighlights", "/api/v1/admin/reports/highlights", signal);

export const getReportCompleteness = (
  signal?: AbortSignal,
): Promise<ReportCompletenessPage> =>
  getJson(
    "adminReportCompleteness",
    `/api/v1/admin/reports/completeness${query({ format: "json" })}`,
    signal,
  );

export const getReportMissingReleaseArtwork = (
  signal?: AbortSignal,
): Promise<ReportMissingReleaseArtwork> =>
  getJson(
    "adminReportMissingReleaseArtwork",
    `/api/v1/admin/reports/releases/missing-artwork${query({ format: "json" })}`,
    signal,
  );

export const getReportMissingArtistArtwork = (
  signal?: AbortSignal,
): Promise<ReportMissingArtistArtwork> =>
  getJson(
    "adminReportMissingArtistArtwork",
    `/api/v1/admin/reports/artists/missing-artwork${query({ format: "json" })}`,
    signal,
  );

export const getReportStorage = (signal?: AbortSignal): Promise<ReportStorage> =>
  getJson(
    "adminReportStorage",
    `/api/v1/admin/reports/storage${query({ format: "json" })}`,
    signal,
  );

export const getReportProviders = (signal?: AbortSignal): Promise<ReportProviders> =>
  getJson(
    "adminReportProviders",
    `/api/v1/admin/reports/providers${query({ format: "json" })}`,
    signal,
  );

export const getReportJobs = (signal?: AbortSignal): Promise<ReportJobs> =>
  getJson(
    "adminReportJobs",
    `/api/v1/admin/reports/jobs${query({ format: "json" })}`,
    signal,
  );

/** Instance-wide likely-playing sessions inferred from scrobble presence. */
export const getAdminNowPlaying = (signal?: AbortSignal): Promise<NowPlayingList> =>
  getJson("adminNowPlaying", "/api/v1/admin/now-playing", signal);

/** The signed-in account's own custom avatar, when one is set. */
export const getOwnAvatar = (signal?: AbortSignal): Promise<Blob> =>
  getBlob(`/api/v1/profile/avatar`, signal);

/** The signed-in account's own profile. Interactive sessions only. */
export const getOwnProfile = (
  timezone?: string,
  signal?: AbortSignal,
): Promise<Profile> =>
  getJson("getProfile", `/api/v1/profile${query({ timezone })}`, signal);

/** An administrator view of another account's profile (`admin_accounts`). */
export const getAdminAccountProfile = (
  accountId: string,
  timezone?: string,
  signal?: AbortSignal,
): Promise<Profile> =>
  getJson(
    "adminGetAccountProfile",
    `/api/v1/admin/accounts/${enc(accountId)}/profile${query({ timezone })}`,
    signal,
  );

export const getReportQuality = (signal?: AbortSignal): Promise<ReportQuality> =>
  getJson(
    "adminReportQuality",
    `/api/v1/admin/reports/quality${query({ format: "json" })}`,
    signal,
  );

export const getReportIngestion = (
  range: ReportRange,
  signal?: AbortSignal,
): Promise<ReportIngestion> =>
  getJson(
    "adminReportIngestion",
    `/api/v1/admin/reports/ingestion${reportParams(range)}`,
    signal,
  );

export const fetchReportCsv = (
  kind:
    | "catalog"
    | "completeness"
    | "releases/missing-artwork"
    | "artists/missing-artwork"
    | "storage"
    | "providers"
    | "jobs"
    | "quality"
    | "ingestion",
  range: ReportRange = {},
): Promise<string> =>
  getText(
    `/api/v1/admin/reports/${kind}${query({
      format: "csv",
      fromMillis: range.fromMillis,
      toMillis: range.toMillis,
      timezone: range.timezone,
    })}`,
  );

export const listReportSnapshots = (
  signal?: AbortSignal,
): Promise<ReportSnapshotMeta[]> =>
  getJson("adminListReportSnapshots", "/api/v1/admin/reports/snapshots", signal);

export const captureReportSnapshot = (kind: SnapshotKind): Promise<SnapshotCreated> =>
  postJson("adminCaptureReportSnapshot", "/api/v1/admin/reports/snapshots", { kind });

/** Snapshot payloads are a generic object in the pinned contract. The caller
 * renders a bounded JSON fallback rather than inventing a schema. */
export const getReportSnapshot = (
  snapshotId: string,
  signal?: AbortSignal,
): Promise<Record<string, unknown>> =>
  getJson(
    "adminGetReportSnapshot",
    `/api/v1/admin/reports/snapshots/${enc(snapshotId)}`,
    signal,
  );

// ---------------------------------------------------------------------------
// Accounts, sessions and credentials
// ---------------------------------------------------------------------------

export const listAdminAccounts = (
  limit: number,
  cursor: string | null,
  q: string,
  signal?: AbortSignal,
): Promise<AdminAccountPage> =>
  getJson(
    "listAdminAccounts",
    `/api/v1/admin/accounts${query({ limit, cursor, q })}`,
    signal,
  );

export const getAdminAccount = (
  accountId: string,
  signal?: AbortSignal,
): Promise<AdminAccount> =>
  getJson("getAdminAccount", `/api/v1/admin/accounts/${enc(accountId)}`, signal);

export const updateAdminAccount = (
  accountId: string,
  displayName: string,
): Promise<AdminAccount> =>
  putJson("updateAdminAccount", `/api/v1/admin/accounts/${enc(accountId)}`, {
    displayName,
  });

export const uploadAdminAccountAvatar = (
  accountId: string,
  file: Blob,
  contentType: string,
): Promise<AccountAvatar> =>
  postBinary(
    "uploadAdminAccountAvatar",
    `/api/v1/admin/accounts/${enc(accountId)}/avatar`,
    file,
    contentType,
  );

export const getAdminAccountAvatar = (
  accountId: string,
  signal?: AbortSignal,
): Promise<Blob> => getBlob(`/api/v1/admin/accounts/${enc(accountId)}/avatar`, signal);

export const deleteAdminAccountAvatar = (accountId: string): Promise<void> =>
  deleteNoContent(`/api/v1/admin/accounts/${enc(accountId)}/avatar`);

export const setAdminAccountStatus = (
  accountId: string,
  status: "active" | "disabled",
): Promise<AdminAccount> =>
  putJson("setAdminAccountStatus", `/api/v1/admin/accounts/${enc(accountId)}/status`, {
    status,
  });

export const grantAdminAccountCapability = (
  accountId: string,
  capability: AccountCapability,
): Promise<void> =>
  putNoContent(
    `/api/v1/admin/accounts/${enc(accountId)}/capabilities/${enc(capability)}`,
  );

export const revokeAdminAccountCapability = (
  accountId: string,
  capability: AccountCapability,
): Promise<void> =>
  deleteNoContent(
    `/api/v1/admin/accounts/${enc(accountId)}/capabilities/${enc(capability)}`,
  );

export const revokeAdminAccountSessions = (
  accountId: string,
): Promise<{ revoked: number }> =>
  deleteJson(
    "revokeAdminAccountSessions",
    `/api/v1/admin/accounts/${enc(accountId)}/sessions`,
  );

export const listSessions = (signal?: AbortSignal): Promise<AccountSession[]> =>
  getJson("listSessions", "/api/v1/auth/sessions", signal);

export const revokeSession = (sessionId: string): Promise<void> =>
  deleteNoContent(`/api/v1/auth/sessions/${enc(sessionId)}`);

/** Returns the server-reported count when present; never used for authorization. */
export const revokeOtherSessions = async (): Promise<number> => {
  await deleteNoContent("/api/v1/auth/sessions");
  return 0;
};

export const listAutomationTokens = (
  signal?: AbortSignal,
): Promise<AutomationToken[]> =>
  getJson("listAutomationTokens", "/api/v1/auth/automation-tokens", signal);

export const issueAutomationToken = (body: {
  name: string;
  purpose: string;
  expiresAtMillis: number;
  scopes: AutomationScope[];
}): Promise<AutomationTokenIssued> =>
  postJson("issueAutomationToken", "/api/v1/auth/automation-tokens", body);

export const revokeAutomationToken = (tokenId: string): Promise<void> =>
  deleteNoContent(`/api/v1/auth/automation-tokens/${enc(tokenId)}`);

export const listCompatibilityCredentials = (
  protocol: CompatibilityProtocol | null,
  signal?: AbortSignal,
): Promise<CompatibilityCredential[]> =>
  getJson<CompatibilityCredentialList>(
    "listCompatibilityCredentials",
    `/api/v1/auth/compatibility-credentials${query({ protocol })}`,
    signal,
  ).then((page) => page.items);

export const createCompatibilityCredential = (
  protocol: CompatibilityProtocol,
  label: string,
): Promise<CompatibilityCredentialCreated> =>
  postJson("createCompatibilityCredential", "/api/v1/auth/compatibility-credentials", {
    protocol,
    label,
  });

export const revokeCompatibilityCredential = (credentialId: string): Promise<void> =>
  deleteNoContent(`/api/v1/auth/compatibility-credentials/${enc(credentialId)}`);

export const listProviderCircuits = (
  signal?: AbortSignal,
): Promise<ProviderCircuit[]> =>
  getJson("adminListProviderCircuits", "/api/v1/admin/providers/circuits", signal);

export const resetProviderCircuit = (host: string): Promise<void> =>
  deleteNoContent(`/api/v1/admin/providers/circuits/${enc(host)}`);

// ---------------------------------------------------------------------------
// Notifications
// ---------------------------------------------------------------------------

export const listNotificationDeliveries = (
  limit: number,
  signal?: AbortSignal,
): Promise<NotificationDelivery[]> =>
  getJson(
    "adminListNotifications",
    `/api/v1/admin/notifications${query({ limit })}`,
    signal,
  );

export const testNotification = (): Promise<NotificationTest> =>
  postJson("adminTestNotification", "/api/v1/admin/notifications/test", {});

export const getNotificationSubscriptions = (
  signal?: AbortSignal,
): Promise<NotificationSubscriptionList> =>
  getJson(
    "getNotificationSubscriptions",
    "/api/v1/auth/notification-subscriptions",
    signal,
  );

export const setNotificationSubscriptions = (
  items: NotificationSubscriptionList["items"],
): Promise<NotificationSubscriptionList> =>
  putJson("setNotificationSubscriptions", "/api/v1/auth/notification-subscriptions", {
    items,
  });

export const listInbox = (
  limit: number,
  unreadOnly: boolean,
  signal?: AbortSignal,
): Promise<NotificationInbox> =>
  getJson(
    "listInboxNotifications",
    `/api/v1/notifications${query({ limit, unreadOnly })}`,
    signal,
  );

export const markNotificationRead = (notificationId: string): Promise<void> =>
  putNoContent(`/api/v1/notifications/${enc(notificationId)}/read`);

export const markAllNotificationsRead = (): Promise<NotificationMarked> =>
  putJson("markAllNotificationsRead", "/api/v1/notifications/read-all", {});

// ---------------------------------------------------------------------------
// Artist and Release listener state
// ---------------------------------------------------------------------------

export const getArtistListenerState = (
  artistId: string,
  signal?: AbortSignal,
): Promise<ArtistListenerState> =>
  getJson(
    "getArtistListenerState",
    `/api/v1/artists/${enc(artistId)}/listener-state`,
    signal,
  );

export const setArtistFavorite = (artistId: string): Promise<ArtistFavorite> =>
  putJson("setArtistFavorite", `/api/v1/artists/${enc(artistId)}/favorite`, {});

export const removeArtistFavorite = (artistId: string): Promise<ArtistFavorite> =>
  deleteJson("removeArtistFavorite", `/api/v1/artists/${enc(artistId)}/favorite`);

export const setArtistRating = (artistId: string, rating: number): Promise<void> =>
  putNoContent(`/api/v1/artists/${enc(artistId)}/rating`, { rating });

export const clearArtistRating = (artistId: string): Promise<void> =>
  deleteNoContent(`/api/v1/artists/${enc(artistId)}/rating`);

export const getReleaseListenerState = (
  releaseId: string,
  signal?: AbortSignal,
): Promise<ReleaseListenerState> =>
  getJson(
    "getReleaseListenerState",
    `/api/v1/releases/${enc(releaseId)}/listener-state`,
    signal,
  );

export const setReleaseFavorite = (releaseId: string): Promise<ReleaseFavorite> =>
  putJson("setReleaseFavorite", `/api/v1/releases/${enc(releaseId)}/favorite`, {});

export const removeReleaseFavorite = (releaseId: string): Promise<ReleaseFavorite> =>
  deleteJson("removeReleaseFavorite", `/api/v1/releases/${enc(releaseId)}/favorite`);

export const setReleaseRating = (releaseId: string, rating: number): Promise<void> =>
  putNoContent(`/api/v1/releases/${enc(releaseId)}/rating`, { rating });

export const clearReleaseRating = (releaseId: string): Promise<void> =>
  deleteNoContent(`/api/v1/releases/${enc(releaseId)}/rating`);

// ---------------------------------------------------------------------------
// Legacy migration preview
// ---------------------------------------------------------------------------

export const getLegacyTrackFields = (signal?: AbortSignal): Promise<LegacyInventory> =>
  getJson("adminLegacyTrackFields", "/api/v1/admin/legacy/track-fields", signal);

export const previewLegacy = (
  document: Record<string, unknown>,
): Promise<LegacyPreview> =>
  postJson("adminLegacyPreview", "/api/v1/admin/legacy/preview", document);

export const reconcileLegacy = (
  document: Record<string, unknown>,
): Promise<ReconcileReport> =>
  postJson("adminLegacyReconcile", "/api/v1/admin/legacy/reconcile", document);

// ---------------------------------------------------------------------------
// Legacy listener-state import (melodee-user-state/1)
// ---------------------------------------------------------------------------

export const previewUserStateImport = (
  document: UserStateDocument,
  targetAccountId: string,
  idempotencyKey: string,
): Promise<ImportPreviewResponse> =>
  postJson("previewUserStateImport", "/api/v1/user-state/import/preview", {
    document,
    targetAccountId,
    idempotencyKey,
  });

export const listUserStateImports = (
  limit: number,
  signal?: AbortSignal,
): Promise<ImportPlanList> =>
  getJson(
    "listUserStateImports",
    `/api/v1/user-state/imports${query({ limit })}`,
    signal,
  );

export const getUserStateImport = (
  planId: string,
  signal?: AbortSignal,
): Promise<ImportPlanDetail> =>
  getJson("getUserStateImport", `/api/v1/user-state/imports/${enc(planId)}`, signal);

export const applyUserStateImport = (
  planId: string,
  planRevision: number,
  limit: number,
): Promise<ImportApplyResponse> =>
  postJson("applyUserStateImport", `/api/v1/user-state/imports/${enc(planId)}/apply`, {
    planRevision,
    limit,
  });

export const listUserStateUnresolved = (
  limit: number,
  signal?: AbortSignal,
): Promise<UnresolvedList> =>
  getJson(
    "listUserStateUnresolved",
    `/api/v1/user-state/unresolved${query({ limit })}`,
    signal,
  );

export type {
  AccountAvatar,
  AccountCapability,
  AccountSession,
  AdminAccount,
  AdminAccountPage,
  AdminLogsPage,
  ArtworkResponse,
  Assessment,
  AuthCapabilities,
  AutomationScope,
  AutomationToken,
  AutomationTokenIssued,
  CalibrationReport,
  Capabilities,
  CatalogDeletionReport,
  CompatibilityCredential,
  CompatibilityCredentialCreated,
  CompatibilityCredentialList,
  CompatibilityProtocol,
  CorrectionDocument,
  CorrectionImportReport,
  GenreRegistry,
  ArtistFavorite,
  ArtistListenerState,
  ImportApplyResponse,
  ImportPlan,
  ImportPlanDetail,
  ImportPlanList,
  ImportPreviewResponse,
  InboundEntry,
  InboxNotification,
  JobControl,
  JobInventoryPage,
  JobSchedule,
  JobSnapshot,
  LegacyInventory,
  LegacyPreview,
  Liveness,
  Lock,
  MergeResult,
  MoveJobResult,
  MoveResult,
  MusicbrainzArtistList,
  MusicbrainzLinkReleaseRequest,
  MusicbrainzLinkReleaseResult,
  MusicbrainzMirrorStatus,
  MusicbrainzReleaseList,
  MusicbrainzSyncRequest,
  MusicbrainzSyncStarted,
  NotificationDelivery,
  NotificationInbox,
  NotificationMarked,
  NotificationSubscriptionList,
  NotificationTest,
  PageArtist,
  PageRelease,
  PageTrack,
  PreferredAsset,
  Principal,
  Profile,
  ProviderCircuit,
  QueuedJob,
  ReassessResult,
  ReconcileReport,
  ReleaseDetail,
  FeatureRepairReport,
  ReleaseMergePreview,
  ReleaseMergeReportMeta,
  ReleaseMergeResult,
  StandaloneReleaseMergeReport,
  NowPlayingList,
  CatalogStats,
  ReportCatalog,
  ReportHighlights,
  ReportCompletenessPage,
  ReportIngestion,
  ReportMissingArtistArtwork,
  ReportMissingReleaseArtwork,
  ReportJobs,
  ReportProviders,
  ReportQuality,
  ReportSnapshotMeta,
  ReportStorage,
  ReviewBulkDeleteResult,
  ReviewDetail,
  ReviewPage,
  Revision,
  PlaylistPage,
  SearchResponse,
  ShareCreated,
  ShareSummary,
  ShareTargetKind,
  SnapshotCreated,
  SnapshotKind,
  StorageAssetPage,
  StorageAsset,
  StorageVolume,
  StorageVolumeDetail,
  TrackDetail,
  ReleaseFavorite,
  ReleaseListenerState,
  TrackLocks,
  UnresolvedList,
  UserStateDocument,
};

// ---------------------------------------------------------------------------
// Public sharing (owner side)
// ---------------------------------------------------------------------------

/** The owner inventory is bounded by the API and has no page cursor. */
export const listShares = (signal?: AbortSignal): Promise<ShareSummary[]> =>
  getJson("listShares", `/api/v1/shares${query({ limit: 100 })}`, signal).then(
    (page) => (page as { items: ShareSummary[] }).items,
  );

export const createShare = (input: {
  targetKind: ShareTargetKind;
  targetId: string;
  expiresInDays: number;
  maxUses?: number;
}): Promise<ShareCreated> =>
  postJson("createShare", "/api/v1/shares", {
    targetKind: input.targetKind,
    targetId: input.targetId,
    expiresInDays: input.expiresInDays,
    ...(input.maxUses === undefined ? {} : { maxUses: input.maxUses }),
  });

export const revokeShare = (shareId: string): Promise<void> =>
  deleteNoContent(`/api/v1/shares/${enc(shareId)}`);

export const listPlaylists = (
  limit: number,
  cursor: string | null,
  signal?: AbortSignal,
): Promise<PlaylistPage> =>
  getJson("listPlaylists", `/api/v1/playlists${query({ limit, cursor })}`, signal);

// ---------------------------------------------------------------------------
// PROD-01 — account provisioning invitations
// ---------------------------------------------------------------------------

export const listAccountInvitations = (
  limit: number,
  cursor: string | null,
  signal?: AbortSignal,
): Promise<AdminInvitationPage> =>
  getJson(
    "listAdminAccountInvitations",
    `/api/v1/admin/accounts/invitations${query({ limit, cursor })}`,
    signal,
  );

export const createAccountInvitation = (body: {
  displayName: string;
  capabilities: AccountCapability[];
  expiresInHours?: number;
}): Promise<AdminInvitationCreated> =>
  postJson("createAdminAccountInvitation", "/api/v1/admin/accounts/invitations", body);

export const cancelAccountInvitation = (invitationId: string): Promise<void> =>
  deleteNoContent(`/api/v1/admin/accounts/invitations/${enc(invitationId)}`);

/**
 * Issue a replacement enrollment invitation for an account that was provisioned
 * but never enrolled a verified contact, passkey or linked identity. The account
 * keeps its id, profile and capability grants; the server refuses an account
 * that already has a verified sign-in path with `409 sign_in_path_exists`.
 */
export const reissueAccountInvitation = (
  accountId: string,
  body: { expiresInHours?: number } = {},
): Promise<AdminInvitationCreated> =>
  postJson(
    "reissueAdminAccountInvitation",
    `/api/v1/admin/accounts/${enc(accountId)}/invitations`,
    body,
  );

// ---------------------------------------------------------------------------
// PROD-02 — canonical metadata corrections
// ---------------------------------------------------------------------------

export const getEditingVocabulary = (
  signal?: AbortSignal,
): Promise<AdminEditingVocabulary> =>
  getJson("getAdminEditingVocabulary", "/api/v1/admin/editing/vocabulary", signal);

export const updateArtist = (
  artistId: string,
  body: {
    revision: number;
    displayName?: string;
    sortName?: string | null;
    kind?: string;
    musicbrainzId?: string;
    wikidataId?: string;
  },
): Promise<EditResult> =>
  putJson("adminUpdateArtist", `/api/v1/admin/artists/${enc(artistId)}`, body);

export const updateRelease = (
  releaseId: string,
  body: {
    revision: number;
    title?: string;
    originalYear?: number;
    mainArtistId?: string;
    classification?: string;
    kind?: string;
    musicbrainzReleaseId?: string;
    musicbrainzReleaseGroupId?: string;
  },
): Promise<EditResult> =>
  putJson("adminUpdateRelease", `/api/v1/admin/releases/${enc(releaseId)}`, body);

export type TrackEditInput = {
  revision: number;
  title?: string;
  sortTitle?: string;
  comment?: string;
  bpm?: number | null;
  membership?: {
    id: string;
    discNumber?: number;
    position?: number;
    displayTitle?: string;
    isAddition?: boolean;
  };
  release?: {
    id: string;
    revision: number;
    title?: string;
    originalYear?: number;
    mainArtistId?: string;
    classification?: string;
  };
};

export const updateTrack = (
  trackId: string,
  body: TrackEditInput,
): Promise<EditResult> =>
  putJson("adminUpdateTrack", `/api/v1/admin/tracks/${enc(trackId)}`, body);

export const getTrackTags = (
  trackId: string,
  membershipId?: string,
  signal?: AbortSignal,
): Promise<TrackTags> =>
  getJson(
    "adminTrackTags",
    `/api/v1/admin/tracks/${enc(trackId)}/tags${query({ membershipId })}`,
    signal,
  );

export const writeTrackTags = (
  trackId: string,
  body: { revision: number; membershipId?: string },
): Promise<TrackTagWriteResult> =>
  postJson(
    "adminWriteTrackTags",
    `/api/v1/admin/tracks/${enc(trackId)}/tags/write`,
    body,
  );

export const deleteAdminArtist = (
  artistId: string,
  deleteReleases: boolean,
): Promise<CatalogDeletionReport> =>
  deleteJson(
    "deleteAdminArtist",
    `/api/v1/admin/artists/${enc(artistId)}${query({ deleteReleases })}`,
  );

export const deleteAdminRelease = (
  releaseId: string,
  deleteTracks: boolean,
): Promise<CatalogDeletionReport> =>
  deleteJson(
    "deleteAdminRelease",
    `/api/v1/admin/releases/${enc(releaseId)}${query({ deleteTracks })}`,
  );

export const deleteAdminTrack = (trackId: string): Promise<CatalogDeletionReport> =>
  deleteJson("deleteAdminTrack", `/api/v1/admin/tracks/${enc(trackId)}`);

export const replaceTrackCredits = (
  trackId: string,
  body: {
    revision: number;
    credits: Array<{
      artistId: string;
      role: string;
      position: number;
      billingText?: string | null;
    }>;
  },
): Promise<EditResult> =>
  putJson(
    "adminReplaceTrackCredits",
    `/api/v1/admin/tracks/${enc(trackId)}/credits`,
    body,
  );

// ---------------------------------------------------------------------------
// PROD-03/PROD-04/PROD-05 — self-contained detail, filters, continuation
// ---------------------------------------------------------------------------

export type TrackFilters = {
  limit: number;
  cursor?: string | null;
  q?: string;
  artist?: string;
  release?: string;
  genre?: string;
  year?: number;
  sort?: "title" | "artist" | "release" | "year";
  direction?: "asc" | "desc";
};

export const listTracksFiltered = (
  filters: TrackFilters,
  signal?: AbortSignal,
): Promise<PageTrack> =>
  getJson("listTracks", `/api/v1/tracks${query({ ...filters })}`, signal);

export const getArtist = (
  artistId: string,
  limit: number,
  cursor: string | null,
  artwork: "all" | "missing" = "all",
  signal?: AbortSignal,
): Promise<ArtistDetail> =>
  getJson(
    "getArtist",
    `/api/v1/artists/${enc(artistId)}${query({ limit, cursor, artwork })}`,
    signal,
  );

export const searchCatalogPage = (
  q: string,
  type: "artists" | "releases" | "tracks",
  limit: number,
  cursor: string | null,
  signal?: AbortSignal,
): Promise<SearchResponse> =>
  getJson("search", `/api/v1/search${query({ q, type, limit, cursor })}`, signal);

// ---------------------------------------------------------------------------
// PROD-06 — asset, merge journal and owner artwork
// ---------------------------------------------------------------------------

export const getStorageAsset = (
  assetId: string,
  signal?: AbortSignal,
): Promise<StorageAsset> =>
  getJson(
    "adminGetStorageAsset",
    `/api/v1/admin/storage/assets/${enc(assetId)}`,
    signal,
  );

export const listMerges = (
  limit: number,
  cursor: string | null,
  signal?: AbortSignal,
): Promise<MergeJournalPage> =>
  getJson("adminListMerges", `/api/v1/admin/merges${query({ limit, cursor })}`, signal);

export const getMerge = (
  mergeId: string,
  signal?: AbortSignal,
): Promise<MergeJournalDetail> =>
  getJson("adminGetMerge", `/api/v1/admin/merges/${enc(mergeId)}`, signal);

export const listOwnerArtworks = (
  filters: {
    ownerKind?: "artist" | "release" | "track" | "curation";
    ownerId?: string;
    current?: "primary";
    role?: "primary" | "additional";
  },
  limit: number,
  cursor: string | null,
  signal?: AbortSignal,
): Promise<OwnerArtworkPage> =>
  getJson(
    "adminListOwnerArtworks",
    `/api/v1/admin/artworks${query({ ...filters, limit, cursor })}`,
    signal,
  );

export const getOwnerArtwork = (
  artworkId: string,
  signal?: AbortSignal,
): Promise<OwnerArtworkDetail> =>
  getJson("adminGetOwnerArtwork", `/api/v1/admin/artworks/${enc(artworkId)}`, signal);

// ---------------------------------------------------------------------------
// DP-06/DP-07 — dynamic playlist definitions, evaluation and interchange
// ---------------------------------------------------------------------------

export type DynamicPlaylistListFilters = {
  q?: string;
  state?: "active" | "inactive" | "all";
  visibility?: "private" | "public";
  order?: DynamicPlaylistResultPolicy["order"];
  listSort?: "title_asc" | "updated_desc";
  limit?: number;
  cursor?: string | null;
};

const playlistFilterQuery = (filters: DynamicPlaylistListFilters): string =>
  query({ ...filters });

/** Catalog-scope management list. The server owns filtering and ordering. */
export const listAdminDynamicPlaylists = (
  filters: DynamicPlaylistListFilters,
  signal?: AbortSignal,
): Promise<DynamicPlaylistPage> =>
  getJson(
    "adminListDynamicPlaylists",
    `/api/v1/admin/dynamic-playlists${playlistFilterQuery(filters)}`,
    signal,
  );

/** Personal definitions visible to the caller; `view` selects mine or shared. */
export const listDynamicPlaylistDefinitions = (
  filters: DynamicPlaylistListFilters & { view?: "mine" | "shared" },
  signal?: AbortSignal,
): Promise<DynamicPlaylistPage> =>
  getJson(
    "listDynamicPlaylistDefinitions",
    `/api/v1/playlists/definitions${playlistFilterQuery(filters)}`,
    signal,
  );

const idempotent = (key: string): { headers: Record<string, string> } => ({
  headers: { "Idempotency-Key": key },
});

export const adminCreateDynamicPlaylist = (
  body: DynamicPlaylistCreate,
  idempotencyKey: string,
): Promise<DynamicPlaylistCreated> =>
  postJson(
    "adminCreateDynamicPlaylist",
    "/api/v1/admin/dynamic-playlists",
    body,
    idempotent(idempotencyKey),
  );

export const createDynamicPlaylistDefinition = (
  body: DynamicPlaylistCreate,
  idempotencyKey: string,
): Promise<DynamicPlaylistCreated> =>
  postJson(
    "createDynamicPlaylistDefinition",
    "/api/v1/playlists/definitions",
    body,
    idempotent(idempotencyKey),
  );

/** Readable definition metadata. This route never evaluates the query. */
export const getPlaylistMetadata = (
  playlistId: string,
  signal?: AbortSignal,
): Promise<DynamicPlaylistDefinition> =>
  getJson(
    "getPlaylistMetadata",
    `/api/v1/playlists/${enc(playlistId)}/metadata`,
    signal,
  );

export const adminGetDynamicPlaylist = (
  playlistId: string,
  signal?: AbortSignal,
): Promise<DynamicPlaylistDefinition> =>
  getJson(
    "adminGetDynamicPlaylist",
    `/api/v1/admin/dynamic-playlists/${enc(playlistId)}`,
    signal,
  );

export const adminUpdateDynamicPlaylist = (
  playlistId: string,
  body: DynamicPlaylistCreate & { revision: number },
): Promise<DynamicPlaylistDefinition> =>
  putJson(
    "adminUpdateDynamicPlaylist",
    `/api/v1/admin/dynamic-playlists/${enc(playlistId)}`,
    body,
  );

/** Personal compatibility mutation. It carries only the fields the existing
 * owner route defines; the result policy and lifecycle use their own routes. */
export const updateDynamicPlaylistDefinition = (
  playlistId: string,
  body: {
    revision: number;
    title?: string;
    description?: string | null;
    visibility?: "private" | "public";
    mqlQuery?: string;
    resultPolicy?: { order: string; maxTracks: number };
  },
): Promise<Playlist> =>
  putJson("updatePlaylist", `/api/v1/playlists/${enc(playlistId)}`, body);

export const setDynamicPlaylistActive = (
  playlistId: string,
  body: { revision: number; isActive: boolean },
): Promise<DynamicPlaylistRevision> =>
  putJson(
    "setDynamicPlaylistActive",
    `/api/v1/playlists/${enc(playlistId)}/active`,
    body,
  );

export const adminSetDynamicPlaylistActive = (
  playlistId: string,
  body: { revision: number; isActive: boolean },
): Promise<DynamicPlaylistRevision> =>
  putJson(
    "adminSetDynamicPlaylistActive",
    `/api/v1/admin/dynamic-playlists/${enc(playlistId)}/active`,
    body,
  );

export const adminDeleteDynamicPlaylist = (
  playlistId: string,
  revision: number,
): Promise<void> =>
  deleteNoContent(
    `/api/v1/admin/dynamic-playlists/${enc(playlistId)}${query({ revision })}`,
  );

export const retireDynamicPlaylistDefinition = (
  playlistId: string,
  revision: number,
): Promise<void> =>
  deleteNoContent(`/api/v1/playlists/${enc(playlistId)}${query({ revision })}`);

export const adminExportDynamicPlaylistDefinition = (
  playlistId: string,
  revision: number | null,
  signal?: AbortSignal,
): Promise<DynamicPlaylistDefinitionDocument> =>
  getJson(
    "adminExportDynamicPlaylistDefinition",
    `/api/v1/admin/dynamic-playlists/${enc(playlistId)}/definition${query({ revision })}`,
    signal,
  );

export const exportDynamicPlaylistDefinition = (
  playlistId: string,
  revision: number | null,
  signal?: AbortSignal,
): Promise<DynamicPlaylistDefinitionDocument> =>
  getJson(
    "exportDynamicPlaylistDefinition",
    `/api/v1/playlists/${enc(playlistId)}/definition${query({ revision })}`,
    signal,
  );

export const previewDynamicPlaylist = (
  body: PlaylistPreviewRequest,
  signal?: AbortSignal,
): Promise<PlaylistEvaluationPage> =>
  postJson("previewDynamicPlaylist", "/api/v1/playlists/preview", body, { signal });

export const adminPreviewDynamicPlaylist = (
  body: PlaylistPreviewRequest,
  signal?: AbortSignal,
): Promise<PlaylistEvaluationPage> =>
  postJson(
    "adminPreviewDynamicPlaylist",
    "/api/v1/admin/dynamic-playlists/preview",
    body,
    {
      signal,
    },
  );

export const createPlaylistEvaluation = (
  playlistId: string,
  body: { revision: number; mode?: "explicit" | "automatic"; pageSize?: number },
  idempotencyKey?: string,
  signal?: AbortSignal,
): Promise<PlaylistEvaluationPage> =>
  postJson(
    "createPlaylistEvaluation",
    `/api/v1/playlists/${enc(playlistId)}/evaluations`,
    body,
    { ...(idempotencyKey ? idempotent(idempotencyKey) : {}), signal },
  );

export const getPlaylistEvaluation = (
  evaluationId: string,
  pageSize: number,
  cursor: string | null,
  signal?: AbortSignal,
): Promise<PlaylistEvaluationPage> =>
  getJson(
    "getPlaylistEvaluation",
    `/api/v1/playlist-evaluations/${enc(evaluationId)}${query({ pageSize, cursor })}`,
    signal,
  );

export const deletePlaylistEvaluation = (evaluationId: string): Promise<void> =>
  deleteNoContent(`/api/v1/playlist-evaluations/${enc(evaluationId)}`);

export const exportPlaylistEvaluationSnapshot = (
  evaluationId: string,
  signal?: AbortSignal,
): Promise<PlaylistSnapshot> =>
  getJson(
    "exportPlaylistEvaluationSnapshot",
    `/api/v1/playlist-evaluations/${enc(evaluationId)}/snapshot`,
    signal,
  );

export type DefinitionImportPreviewInput = {
  document: Record<string, unknown>;
  mode?: DefinitionImportMode;
  targetPlaylistId?: string | null;
  revision?: number | null;
  sourceOverride?: { namespace: string; instance: string } | null;
};

export const previewDynamicPlaylistImport = (
  body: DefinitionImportPreviewInput,
  signal?: AbortSignal,
): Promise<DefinitionImportPreview> =>
  postJson(
    "previewDynamicPlaylistImport",
    "/api/v1/playlists/definition-imports/preview",
    body,
    {
      signal,
    },
  );

export const adminPreviewDynamicPlaylistImport = (
  body: DefinitionImportPreviewInput,
  signal?: AbortSignal,
): Promise<DefinitionImportPreview> =>
  postJson(
    "adminPreviewDynamicPlaylistImport",
    "/api/v1/admin/dynamic-playlists/imports/preview",
    body,
    { signal },
  );

export const applyDynamicPlaylistImport = (
  planId: string,
  acknowledgements: string[],
  idempotencyKey: string,
): Promise<DefinitionImportApplyResult> =>
  postJson(
    "applyDynamicPlaylistImport",
    `/api/v1/playlists/definition-imports/${enc(planId)}/apply`,
    { acknowledgements },
    idempotent(idempotencyKey),
  );

export const adminApplyDynamicPlaylistImport = (
  planId: string,
  acknowledgements: string[],
  idempotencyKey: string,
): Promise<DefinitionImportApplyResult> =>
  postJson(
    "adminApplyDynamicPlaylistImport",
    `/api/v1/admin/dynamic-playlists/imports/${enc(planId)}/apply`,
    { acknowledgements },
    idempotent(idempotencyKey),
  );

export const getCommunityPlaylistSharing = (
  signal?: AbortSignal,
): Promise<CommunitySharing> =>
  getJson("getCommunityPlaylistSharing", "/api/v1/listener/community-sharing", signal);

export const setCommunityPlaylistSharing = (
  shareRatingsWithCommunity: boolean,
  revision: number,
): Promise<CommunitySharing> =>
  putJson("setCommunityPlaylistSharing", "/api/v1/listener/community-sharing", {
    shareRatingsWithCommunity,
    revision,
  });

export const listMqlFields = (signal?: AbortSignal): Promise<MqlRegistry> =>
  getJson("listMqlFields", "/api/v1/mql/fields", signal);

export const validateMql = (
  query: string,
  signal?: AbortSignal,
): Promise<MqlValidation> =>
  postJson("validateMql", "/api/v1/mql/validate", { query }, { signal });

export const trackStreamUrl = (trackId: string): string =>
  `/api/v1/tracks/${enc(trackId)}/stream`;

/** Read the supported sidecar formats and limits. */
export const getSidecarInspectorManifest = (
  signal?: AbortSignal,
): Promise<SidecarInspectorManifest> =>
  getJson("adminGetSidecarInspector", "/api/v1/admin/ingest/sidecar-inspector", signal);

/** Inspect one local sidecar through the API. The file is sent in the request
 * body and is never retained by the Admin UI or the API. */
export const inspectSidecar = (
  file: File,
  signal?: AbortSignal,
): Promise<SidecarInspectionReport> => {
  const form = new FormData();
  form.append("file", file, file.name);
  return postForm(
    "adminInspectSidecar",
    "/api/v1/admin/ingest/sidecar-inspector/parse",
    form,
    signal,
  );
};

// Local MusicBrainz PostgreSQL mirror (ADR-0104).

export const getMusicbrainzStatus = (
  signal?: AbortSignal,
): Promise<MusicbrainzMirrorStatus> =>
  getJson("adminMusicbrainzStatus", "/api/v1/admin/musicbrainz/status", signal);

export const triggerMusicbrainzSync = (
  body?: MusicbrainzSyncRequest,
): Promise<MusicbrainzSyncStarted> =>
  postJson("adminTriggerMusicbrainzSync", "/api/v1/admin/musicbrainz/sync", body ?? {});

export const searchMusicbrainzArtists = (
  q: string,
  limit = 25,
  signal?: AbortSignal,
): Promise<MusicbrainzArtistList> => {
  const params = new URLSearchParams({ q, limit: String(limit) });
  return getJson(
    "adminSearchMusicbrainzArtists",
    `/api/v1/admin/musicbrainz/artists?${params.toString()}`,
    signal,
  );
};

export const listMusicbrainzArtistReleases = (
  artistMbid: string,
  limit = 100,
  signal?: AbortSignal,
): Promise<MusicbrainzReleaseList> => {
  const params = new URLSearchParams({ limit: String(limit) });
  return getJson(
    "adminListMusicbrainzArtistReleases",
    `/api/v1/admin/musicbrainz/artists/${enc(artistMbid)}/releases?${params.toString()}`,
    signal,
  );
};

export const linkReleaseMusicbrainz = (
  releaseId: string,
  body: MusicbrainzLinkReleaseRequest,
): Promise<MusicbrainzLinkReleaseResult> =>
  postJson(
    "adminLinkReleaseMusicbrainz",
    `/api/v1/admin/releases/${enc(releaseId)}/musicbrainz`,
    body,
  );

export const listAdminLogs = (
  params: {
    q?: string;
    level?: string;
    target?: string;
    cursor?: string;
    limit?: number;
  } = {},
  signal?: AbortSignal,
): Promise<AdminLogsPage> =>
  getJson(
    "adminListLogs",
    `/api/v1/admin/logs${query({
      q: params.q,
      level: params.level,
      target: params.target,
      cursor: params.cursor,
      limit: params.limit,
    })}`,
    signal,
  );

// ---------------------------------------------------------------------------
// Curations, Acclaim and Accolades (ADR-0106–ADR-0109)
// ---------------------------------------------------------------------------

export type CurationListQuery = {
  sourceId?: string;
  state?: string;
  q?: string;
};

export type CurationEntryQuery = {
  editionId?: string;
  generationId?: string;
  rankLte?: number;
  tier?: string;
  status?: string;
  preference?: string;
  tab?: string;
  q?: string;
  sort?: string;
  limit?: number;
  offset?: number;
};

export type CurationCardQuery = {
  includeHistorical?: boolean;
  limit?: number;
};

export type CurationMissingQuery = {
  minCurations?: number;
  includeIgnored?: boolean;
};

export type CurationAcclaimQuery = {
  scoreScope?: "global" | "selected";
  curationIds?: readonly string[];
  limit?: number;
  missing?: boolean;
  genre?: string;
  minSupport?: number;
  includeBoundaryTies?: boolean;
};

export type CurationPolicyQuery = {
  scopeKind?: string;
  scopeId?: string;
};

function curationAcclaimQuery(params: CurationAcclaimQuery): string {
  const search = new URLSearchParams();
  if (params.scoreScope) search.set("scoreScope", params.scoreScope);
  for (const id of params.curationIds ?? []) search.append("curationId", id);
  if (params.limit !== undefined) search.set("limit", String(params.limit));
  if (params.missing) search.set("missing", "true");
  if (params.genre) search.set("genre", params.genre);
  if (params.minSupport !== undefined)
    search.set("minSupport", String(params.minSupport));
  if (params.includeBoundaryTies) search.set("includeBoundaryTies", "true");
  const text = search.toString();
  return text ? `?${text}` : "";
}

export const listAdminCurations = (
  params: CurationListQuery = {},
  signal?: AbortSignal,
): Promise<Curation[]> =>
  getJson(
    "adminListCurations",
    `/api/v1/admin/curations${query({
      sourceId: params.sourceId,
      state: params.state,
      q: params.q,
    })}`,
    signal,
  );

export const getAdminCuration = (
  curationId: string,
  signal?: AbortSignal,
): Promise<Curation> =>
  getJson("adminGetCuration", `/api/v1/admin/curations/${enc(curationId)}`, signal);

export const updateAdminCuration = (
  curationId: string,
  body: CurationUpdateBody,
): Promise<CurationMutationResult> =>
  patchJson("adminUpdateCuration", `/api/v1/admin/curations/${enc(curationId)}`, body);

export const listAdminCurationEntries = (
  curationId: string,
  params: CurationEntryQuery = {},
  signal?: AbortSignal,
): Promise<CurationEntryPage> =>
  getJson(
    "adminListCurationEntries",
    `/api/v1/admin/curations/${enc(curationId)}/entries${query({
      editionId: params.editionId,
      generationId: params.generationId,
      rankLte: params.rankLte,
      tier: params.tier,
      status: params.status,
      preference: params.preference,
      tab: params.tab,
      q: params.q,
      sort: params.sort,
      limit: params.limit,
      offset: params.offset,
    })}`,
    signal,
  );

export const listAdminCurationEditions = (
  curationId: string,
  signal?: AbortSignal,
): Promise<CurationEdition[]> =>
  getJson(
    "adminListCurationEditions",
    `/api/v1/admin/curations/${enc(curationId)}/editions`,
    signal,
  );

export const activateAdminCurationEdition = (
  curationId: string,
  editionId: string,
  body: CurationRevisionBody,
): Promise<CurationMutationResult> =>
  postJson(
    "adminActivateCurationEdition",
    `/api/v1/admin/curations/${enc(curationId)}/editions/${enc(editionId)}/activate`,
    body,
  );

export const archiveAdminCuration = (
  curationId: string,
  body: CurationRevisionBody,
): Promise<CurationMutationResult> =>
  postJson(
    "adminArchiveCuration",
    `/api/v1/admin/curations/${enc(curationId)}/archive`,
    body,
  );

export const restoreAdminCuration = (
  curationId: string,
  body: CurationRevisionBody,
): Promise<CurationMutationResult> =>
  postJson(
    "adminRestoreCuration",
    `/api/v1/admin/curations/${enc(curationId)}/restore`,
    body,
  );

export const exportAdminCuration = (
  curationId: string,
  signal?: AbortSignal,
): Promise<PortableCuration> =>
  getJson(
    "adminExportCuration",
    `/api/v1/admin/curations/${enc(curationId)}/export`,
    signal,
  );

export const splitAdminCurationEntry = (
  curationId: string,
  entryId: string,
  body: CurationEntrySplitBody,
): Promise<CurationMutationResult> =>
  postJson(
    "adminSplitCurationEntry",
    `/api/v1/admin/curations/${enc(curationId)}/entries/${enc(entryId)}/split`,
    body,
  );

export const listAdminCurationSources = (
  signal?: AbortSignal,
): Promise<CurationSource[]> =>
  getJson("adminListCurationSources", "/api/v1/admin/curation-sources", signal);

export const createAdminCurationSource = (
  body: CurationSourceCreate,
): Promise<CurationSource> =>
  postJson("adminCreateCurationSource", "/api/v1/admin/curation-sources", body);

export const getAdminCurationSource = (
  sourceId: string,
  signal?: AbortSignal,
): Promise<CurationSource> =>
  getJson(
    "adminGetCurationSource",
    `/api/v1/admin/curation-sources/${enc(sourceId)}`,
    signal,
  );

export const updateAdminCurationSource = (
  sourceId: string,
  body: CurationSourceUpdate,
): Promise<CurationSource> =>
  patchJson(
    "adminUpdateCurationSource",
    `/api/v1/admin/curation-sources/${enc(sourceId)}`,
    body,
  );

export const listAdminCurationImports = (
  signal?: AbortSignal,
): Promise<CurationImportSummary[]> =>
  getJson("adminListCurationImports", "/api/v1/admin/curation-imports", signal);

export const createAdminCurationImport = (
  body: CurationImportCreate,
): Promise<CurationImportCreated> =>
  postJson("adminCreateCurationImport", "/api/v1/admin/curation-imports", body);

export const getAdminCurationImport = (
  importId: string,
  signal?: AbortSignal,
): Promise<CurationImportDetail> =>
  getJson(
    "adminGetCurationImport",
    `/api/v1/admin/curation-imports/${enc(importId)}`,
    signal,
  );

export const applyAdminCurationImport = (
  importId: string,
  body: CurationApplyBody,
): Promise<CurationMutationResult> =>
  postJson(
    "adminApplyCurationImport",
    `/api/v1/admin/curation-imports/${enc(importId)}/apply`,
    body,
  );

export const cancelAdminCurationImport = (
  importId: string,
): Promise<CurationImportDetail> =>
  postJson(
    "adminCancelCurationImport",
    `/api/v1/admin/curation-imports/${enc(importId)}/cancel`,
    {},
  );

export const getAdminCurationReference = (
  referenceId: string,
  signal?: AbortSignal,
): Promise<CurationReference> =>
  getJson(
    "adminGetCurationReference",
    `/api/v1/admin/curation-references/${enc(referenceId)}`,
    signal,
  );

export const setAdminCurationPreference = (
  referenceId: string,
  body: CurationPreferenceBody,
): Promise<CurationMutationResult> =>
  putJson(
    "adminSetCurationPreference",
    `/api/v1/admin/curation-references/${enc(referenceId)}/preference`,
    body,
  );

export const mergeAdminCurationReferences = (
  referenceId: string,
  body: CurationMergeBody,
): Promise<CurationMutationResult> =>
  postJson(
    "adminMergeCurationReferences",
    `/api/v1/admin/curation-references/${enc(referenceId)}/merge`,
    body,
  );

export const splitAdminCurationReference = (
  referenceId: string,
  body: CurationSplitBody,
): Promise<CurationMutationResult> =>
  postJson(
    "adminSplitCurationReference",
    `/api/v1/admin/curation-references/${enc(referenceId)}/split`,
    body,
  );

export const rejectAdminCurationCandidate = (
  referenceId: string,
  body: CurationCandidateDecision,
): Promise<CurationCandidateResult> =>
  postJson(
    "adminRejectCurationCandidate",
    `/api/v1/admin/curation-references/${enc(referenceId)}/reject-candidate`,
    body,
  );

export const confirmAdminCurationCandidate = (
  referenceId: string,
  body: CurationCandidateDecision,
): Promise<CurationCandidateResult> =>
  postJson(
    "adminConfirmCurationCandidate",
    `/api/v1/admin/curation-references/${enc(referenceId)}/confirm-candidate`,
    body,
  );

export const getAdminCurationPolicy = (
  params: CurationPolicyQuery = {},
  signal?: AbortSignal,
): Promise<CurationPolicy> =>
  getJson(
    "adminGetCurationPolicy",
    `/api/v1/admin/curation-policies${query({
      scopeKind: params.scopeKind,
      scopeId: params.scopeId,
    })}`,
    signal,
  );

export const setAdminCurationPolicy = (
  body: CurationPolicyBody,
): Promise<CurationPolicy> =>
  putJson("adminSetCurationPolicy", "/api/v1/admin/curation-policies", body);

export const previewAdminCurationPolicy = (
  body: CurationPolicyBody,
): Promise<CurationPolicyPreview> =>
  postJson(
    "adminPreviewCurationPolicy",
    "/api/v1/admin/curation-policies/preview",
    body,
  );

export const getAdminCurationMissingReport = (
  params: CurationMissingQuery = {},
  signal?: AbortSignal,
): Promise<CurationMissingReport> =>
  getJson(
    "adminReportCurationMissing",
    `/api/v1/admin/reports/curation-missing${query({
      format: "json",
      minCurations: params.minCurations,
      includeIgnored: params.includeIgnored,
    })}`,
    signal,
  );

export const getAdminAcclaimReport = (
  params: CurationAcclaimQuery = {},
  signal?: AbortSignal,
): Promise<CurationAcclaimReport> =>
  getJson(
    "adminReportAcclaim",
    `/api/v1/admin/reports/acclaim${curationAcclaimQuery(params)}`,
    signal,
  );

export const explainAdminAcclaim = (
  referenceId: string,
  signal?: AbortSignal,
): Promise<CurationAcclaimExplanation> =>
  getJson(
    "adminExplainAcclaim",
    `/api/v1/admin/reports/acclaim/${enc(referenceId)}`,
    signal,
  );

export const listAdminReleaseCurations = (
  releaseId: string,
  params: CurationCardQuery = {},
  signal?: AbortSignal,
): Promise<CurationCardPage> =>
  getJson(
    "adminListReleaseCurations",
    `/api/v1/admin/releases/${enc(releaseId)}/curations${query({
      includeHistorical: params.includeHistorical,
      limit: params.limit,
    })}`,
    signal,
  );

export const listAdminArtistCurations = (
  artistId: string,
  params: CurationCardQuery = {},
  signal?: AbortSignal,
): Promise<CurationCardPage> =>
  getJson(
    "adminListArtistCurations",
    `/api/v1/admin/artists/${enc(artistId)}/curations${query({
      includeHistorical: params.includeHistorical,
      limit: params.limit,
    })}`,
    signal,
  );

export const listAdminReferenceCurations = (
  referenceId: string,
  params: CurationCardQuery = {},
  signal?: AbortSignal,
): Promise<CurationCardPage> =>
  getJson(
    "adminListReferenceCurations",
    `/api/v1/admin/curation-references/${enc(referenceId)}/curations${query({
      includeHistorical: params.includeHistorical,
      limit: params.limit,
    })}`,
    signal,
  );

export const getAdminCurationOverview = (
  signal?: AbortSignal,
): Promise<CurationOverview> =>
  getJson("adminCurationOverview", "/api/v1/admin/reports/curations/overview", signal);

export const getAdminCurationCompletion = (
  signal?: AbortSignal,
): Promise<CurationCompletionRow[]> =>
  getJson(
    "adminCurationCompletion",
    "/api/v1/admin/reports/curations/completion",
    signal,
  );

export const getAdminCurationAppearances = (
  params: { limit?: number } = {},
  signal?: AbortSignal,
): Promise<CurationAppearanceRow[]> =>
  getJson(
    "adminCurationAppearances",
    `/api/v1/admin/reports/curations/appearances${query({ limit: params.limit })}`,
    signal,
  );

export const getAdminCurationMissingArtists = (
  signal?: AbortSignal,
): Promise<CurationMissingArtistRow[]> =>
  getJson(
    "adminCurationMissingArtists",
    "/api/v1/admin/reports/curations/missing-artists",
    signal,
  );

export const getAdminCurationByArtist = (
  signal?: AbortSignal,
): Promise<CurationByArtistRow[]> =>
  getJson("adminCurationByArtist", "/api/v1/admin/reports/curations/by-artist", signal);

export const getAdminCurationDecadeGenre = (
  signal?: AbortSignal,
): Promise<CurationDecadeGenreRow[]> =>
  getJson(
    "adminCurationDecadeGenre",
    "/api/v1/admin/reports/curations/decade-genre",
    signal,
  );

export const getAdminCurationOverlap = (
  signal?: AbortSignal,
): Promise<CurationOverlapRow[]> =>
  getJson("adminCurationOverlap", "/api/v1/admin/reports/curations/overlap", signal);

export const getAdminCurationSourcesReport = (
  signal?: AbortSignal,
): Promise<CurationSourceRow[]> =>
  getJson("adminCurationSources", "/api/v1/admin/reports/curations/sources", signal);

export const getAdminCurationProgress = (
  signal?: AbortSignal,
): Promise<CurationProgressReport> =>
  getJson("adminCurationProgress", "/api/v1/admin/reports/curations/progress", signal);

export const planAdminCurationAcquisitions = (
  body: CurationAcquisitionPlanRequest,
): Promise<CurationAcquisitionPlan> =>
  postJson(
    "adminCurationAcquisitionPlan",
    "/api/v1/admin/reports/curations/acquisition-plan",
    body,
  );

export const listAdminCurationViews = (
  signal?: AbortSignal,
): Promise<CurationSavedView[]> =>
  getJson("adminListCurationViews", "/api/v1/admin/reports/curations/views", signal);

export const createAdminCurationView = (
  body: CurationSavedViewRequest,
): Promise<CurationSavedView> =>
  postJson("adminCreateCurationView", "/api/v1/admin/reports/curations/views", body);

export const deleteAdminCurationView = (viewId: string): Promise<void> =>
  deleteNoContent(`/api/v1/admin/reports/curations/views/${enc(viewId)}`);

export const reconcileAdminCurations = (
  body: CurationRepairRequest,
): Promise<CurationRepairResult> =>
  postJson("adminReconcileCurations", "/api/v1/admin/curations/reconcile", body);

export const recalculateAdminCurations = (
  body: CurationRepairRequest,
): Promise<CurationRepairResult> =>
  postJson("adminRecalculateCurations", "/api/v1/admin/curations/recalculate", body);
