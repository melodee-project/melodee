import { createBrowserRouter } from "react-router";
import { lazyPage } from "./lazyPage";
import { AuthBoundary } from "./AuthBoundary";
const OverviewPage = lazyPage(
  () => import("../features/overview/OverviewPage"),
  "OverviewPage",
);
const AppearancePage = lazyPage(
  () => import("../features/settings/AppearancePage"),
  "AppearancePage",
);
const ProfilePage = lazyPage(
  () => import("../features/profile/ProfilePage"),
  "ProfilePage",
);
const NotFoundPage = lazyPage(
  () => import("../features/system/NotFoundPage"),
  "NotFoundPage",
);
const SearchPage = lazyPage(
  () => import("../features/search/SearchPage"),
  "SearchPage",
);
const TracksPage = lazyPage(
  () => import("../features/catalog/TracksPage"),
  "TracksPage",
);
const SharesPage = lazyPage(
  () => import("../features/sharing/SharesPage"),
  "SharesPage",
);
const DynamicPlaylistsPage = lazyPage(
  () => import("../features/playlists/DynamicPlaylistsPage"),
  "DynamicPlaylistsPage",
);
const DynamicPlaylistDetailPage = lazyPage(
  () => import("../features/playlists/DynamicPlaylistDetailPage"),
  "DynamicPlaylistDetailPage",
);
const DynamicPlaylistEditorPage = lazyPage(
  () => import("../features/playlists/DynamicPlaylistEditorPage"),
  "DynamicPlaylistEditorPage",
);
const DynamicPlaylistImportPage = lazyPage(
  () => import("../features/playlists/DynamicPlaylistImportPage"),
  "DynamicPlaylistImportPage",
);
const TrackDetailPage = lazyPage(
  () => import("../features/catalog/TrackDetailPage"),
  "TrackDetailPage",
);
const ArtistsPage = lazyPage(
  () => import("../features/catalog/ArtistsPage"),
  "ArtistsPage",
);
const ArtistDetailPage = lazyPage(
  () => import("../features/catalog/ArtistDetailPage"),
  "ArtistDetailPage",
);
const ArtistMergeHistoryPage = lazyPage(
  () => import("../features/catalog/ArtistMergeHistoryPage"),
  "ArtistMergeHistoryPage",
);
const ReleaseMergeHistoryPage = lazyPage(
  () => import("../features/catalog/ReleaseMergeHistoryPage"),
  "ReleaseMergeHistoryPage",
);
const ReleasesPage = lazyPage(
  () => import("../features/catalog/ReleasesPage"),
  "ReleasesPage",
);
const ReleaseDetailPage = lazyPage(
  () => import("../features/catalog/ReleaseDetailPage"),
  "ReleaseDetailPage",
);
const VirtualReleasesPage = lazyPage(
  () => import("../features/catalog/VirtualReleasesPage"),
  "VirtualReleasesPage",
);
const MetadataLocksPage = lazyPage(
  () => import("../features/corrections/MetadataLocksPage"),
  "MetadataLocksPage",
);
const ReviewsPage = lazyPage(
  () => import("../features/corrections/ReviewsPage"),
  "ReviewsPage",
);
const ReviewDetailPage = lazyPage(
  () => import("../features/corrections/ReviewDetailPage"),
  "ReviewDetailPage",
);
const MergeTrackPage = lazyPage(
  () => import("../features/corrections/MergeTrackPage"),
  "MergeTrackPage",
);
const SplitMergePage = lazyPage(
  () => import("../features/corrections/SplitMergePage"),
  "SplitMergePage",
);
const CorrectionTransferPage = lazyPage(
  () => import("../features/corrections/CorrectionTransferPage"),
  "CorrectionTransferPage",
);
const TrackQualityPage = lazyPage(
  () => import("../features/quality/TrackQualityPage"),
  "TrackQualityPage",
);
const InboundPage = lazyPage(
  () => import("../features/ingest/InboundPage"),
  "InboundPage",
);
const EnqueueIngestPage = lazyPage(
  () => import("../features/ingest/EnqueueIngestPage"),
  "EnqueueIngestPage",
);
const EnqueueNormalizePage = lazyPage(
  () => import("../features/ingest/EnqueueNormalizePage"),
  "EnqueueNormalizePage",
);
const FileInspectorPage = lazyPage(
  () => import("../features/ingest/FileInspectorPage"),
  "FileInspectorPage",
);
const JobsPage = lazyPage(() => import("../features/jobs/JobsPage"), "JobsPage");
const JobDetailPage = lazyPage(
  () => import("../features/jobs/JobDetailPage"),
  "JobDetailPage",
);
const JobControlsPage = lazyPage(
  () => import("../features/jobs/JobControlsPage"),
  "JobControlsPage",
);
const SchedulesPage = lazyPage(
  () => import("../features/jobs/SchedulesPage"),
  "SchedulesPage",
);
const ScheduleEditorPage = lazyPage(
  () => import("../features/jobs/ScheduleEditorPage"),
  "ScheduleEditorPage",
);
const StorageVolumesPage = lazyPage(
  () => import("../features/storage/StorageVolumesPage"),
  "StorageVolumesPage",
);
const VolumeEditorPage = lazyPage(
  () => import("../features/storage/VolumeEditorPage"),
  "VolumeEditorPage",
);
const StorageAssetsPage = lazyPage(
  () => import("../features/storage/StorageAssetsPage"),
  "StorageAssetsPage",
);
const AssetDetailPage = lazyPage(
  () => import("../features/storage/AssetDetailPage"),
  "AssetDetailPage",
);
const ArtworkPage = lazyPage(
  () => import("../features/catalog/ArtworkPage"),
  "ArtworkPage",
);
const ArtworkMaintenancePage = lazyPage(
  () => import("../features/catalog/ArtworkMaintenancePage"),
  "ArtworkMaintenancePage",
);
const SystemLogsPage = lazyPage(
  () => import("../features/system/SystemLogsPage"),
  "SystemLogsPage",
);
const StatisticsPage = lazyPage(
  () => import("../features/reports/StatisticsPage"),
  "StatisticsPage",
);
const ReportCatalogPage = lazyPage(
  () => import("../features/reports/ReportCatalogPage"),
  "ReportCatalogPage",
);
const ReportCompletenessPage = lazyPage(
  () => import("../features/reports/ReportCompletenessPage"),
  "ReportCompletenessPage",
);
const ReportMissingReleaseArtworkPage = lazyPage(
  () => import("../features/reports/ReportMissingReleaseArtworkPage"),
  "ReportMissingReleaseArtworkPage",
);
const ReportMissingArtistArtworkPage = lazyPage(
  () => import("../features/reports/ReportMissingArtistArtworkPage"),
  "ReportMissingArtistArtworkPage",
);
const ReportStoragePage = lazyPage(
  () => import("../features/reports/ReportStoragePage"),
  "ReportStoragePage",
);
const ReportProvidersPage = lazyPage(
  () => import("../features/reports/ReportProvidersPage"),
  "ReportProvidersPage",
);
const ReportJobsPage = lazyPage(
  () => import("../features/reports/ReportJobsPage"),
  "ReportJobsPage",
);
const NowPlayingPage = lazyPage(
  () => import("../features/reports/NowPlayingPage"),
  "NowPlayingPage",
);
const ReportQualityPage = lazyPage(
  () => import("../features/reports/ReportQualityPage"),
  "ReportQualityPage",
);
const ReportIngestionPage = lazyPage(
  () => import("../features/reports/ReportIngestionPage"),
  "ReportIngestionPage",
);
const ReportSnapshotsPage = lazyPage(
  () => import("../features/reports/ReportSnapshotsPage"),
  "ReportSnapshotsPage",
);
const ReportSnapshotDetailPage = lazyPage(
  () => import("../features/reports/ReportSnapshotDetailPage"),
  "ReportSnapshotDetailPage",
);
const CurationsPage = lazyPage(
  () => import("../features/curations/CurationsPage"),
  "CurationsPage",
);
const CurationDetailPage = lazyPage(
  () => import("../features/curations/CurationDetailPage"),
  "CurationDetailPage",
);
const CurationImportPage = lazyPage(
  () => import("../features/curations/CurationImportPage"),
  "CurationImportPage",
);
const CurationSourcesPage = lazyPage(
  () => import("../features/curations/CurationSourcesPage"),
  "CurationSourcesPage",
);
const CurationReviewsPage = lazyPage(
  () => import("../features/curations/CurationReviewsPage"),
  "CurationReviewsPage",
);
const CurationReferencePage = lazyPage(
  () => import("../features/curations/CurationReferencePage"),
  "CurationReferencePage",
);
const AcclaimReportPage = lazyPage(
  () => import("../features/reports/AcclaimReportPage"),
  "AcclaimReportPage",
);
const CurationsReportPage = lazyPage(
  () => import("../features/reports/CurationsReportPage"),
  "CurationsReportPage",
);
const AccountsPage = lazyPage(
  () => import("../features/access/AccountsPage"),
  "AccountsPage",
);
const AccountDetailPage = lazyPage(
  () => import("../features/access/AccountDetailPage"),
  "AccountDetailPage",
);
const AccountInvitePage = lazyPage(
  () => import("../features/access/AccountInvitePage"),
  "AccountInvitePage",
);
const MailDiagnosticsPage = lazyPage(
  () => import("../features/access/MailDiagnosticsPage"),
  "MailDiagnosticsPage",
);
const MergeHistoryPage = lazyPage(
  () => import("../features/corrections/MergeHistoryPage"),
  "MergeHistoryPage",
);
const CompatibilityCredentialsPage = lazyPage(
  () => import("../features/access/CompatibilityCredentialsPage"),
  "CompatibilityCredentialsPage",
);
const DevicesPage = lazyPage(
  () => import("../features/devices/DevicesPage"),
  "DevicesPage",
);
const AutomationCredentialsPage = lazyPage(
  () => import("../features/integrations/AutomationCredentialsPage"),
  "AutomationCredentialsPage",
);
const AutomationIssuePage = lazyPage(
  () => import("../features/integrations/AutomationIssuePage"),
  "AutomationIssuePage",
);
const CredentialRevokePage = lazyPage(
  () => import("../features/integrations/CredentialRevokePage"),
  "CredentialRevokePage",
);
const ProviderCircuitsPage = lazyPage(
  () => import("../features/integrations/ProviderCircuitsPage"),
  "ProviderCircuitsPage",
);
const MusicbrainzDatabasePage = lazyPage(
  () => import("../features/integrations/MusicbrainzDatabasePage"),
  "MusicbrainzDatabasePage",
);
const NotificationDeliveriesPage = lazyPage(
  () => import("../features/notifications/NotificationDeliveriesPage"),
  "NotificationDeliveriesPage",
);
const NotificationPreferencesPage = lazyPage(
  () => import("../features/notifications/NotificationPreferencesPage"),
  "NotificationPreferencesPage",
);
const LegacyPage = lazyPage(
  () => import("../features/legacy/LegacyPage"),
  "LegacyPage",
);
const LegacyReconcilePage = lazyPage(
  () => import("../features/legacy/LegacyReconcilePage"),
  "LegacyReconcilePage",
);
const UserStateImportPage = lazyPage(
  () => import("../features/legacy/UserStateImportPage"),
  "UserStateImportPage",
);
const SystemStatusPage = lazyPage(
  () => import("../features/system/SystemStatusPage"),
  "SystemStatusPage",
);
const ConfigurationPage = lazyPage(
  () => import("../features/system/ConfigurationPage"),
  "ConfigurationPage",
);
const DoctorPage = lazyPage(
  () => import("../features/system/DoctorPage"),
  "DoctorPage",
);

const basename = import.meta.env.BASE_URL.replace(/\/$/, "");

export const router = createBrowserRouter(
  [
    {
      element: <AuthBoundary />,
      children: [
        { index: true, element: <OverviewPage /> },
        { path: "search", element: <SearchPage /> },
        { path: "library/tracks", element: <TracksPage /> },
        { path: "library/shares", element: <SharesPage /> },
        { path: "library/playlists", element: <DynamicPlaylistsPage /> },
        { path: "library/playlists/new", element: <DynamicPlaylistEditorPage /> },
        {
          path: "library/playlists/import",
          element: <DynamicPlaylistImportPage />,
        },
        {
          path: "library/playlists/:playlistId",
          element: <DynamicPlaylistDetailPage />,
        },
        {
          path: "library/playlists/:playlistId/edit",
          element: <DynamicPlaylistEditorPage />,
        },
        { path: "library/tracks/:trackId", element: <TrackDetailPage /> },
        { path: "library/tracks/:trackId/quality", element: <TrackQualityPage /> },
        { path: "library/artists", element: <ArtistsPage /> },
        { path: "library/artists/:artistId", element: <ArtistDetailPage /> },
        { path: "library/artist-merges", element: <ArtistMergeHistoryPage /> },
        { path: "library/release-merges", element: <ReleaseMergeHistoryPage /> },
        { path: "library/releases", element: <ReleasesPage /> },
        { path: "library/releases/virtual", element: <VirtualReleasesPage /> },
        { path: "library/releases/:releaseId", element: <ReleaseDetailPage /> },
        { path: "library/curations", element: <CurationsPage /> },
        { path: "library/curations/import", element: <CurationImportPage /> },
        { path: "library/curations/sources", element: <CurationSourcesPage /> },
        { path: "library/curations/reviews", element: <CurationReviewsPage /> },
        {
          path: "library/curations/references/:referenceId",
          element: <CurationReferencePage />,
        },
        {
          path: "library/curations/:curationId",
          element: <CurationDetailPage />,
        },
        {
          path: "corrections/locks/:entityKind/:entityId",
          element: <MetadataLocksPage />,
        },
        { path: "corrections/reviews", element: <ReviewsPage /> },
        { path: "corrections/reviews/:reviewId", element: <ReviewDetailPage /> },
        { path: "corrections/merge", element: <MergeTrackPage /> },
        { path: "corrections/split", element: <SplitMergePage /> },
        { path: "corrections/merges", element: <MergeHistoryPage /> },
        { path: "corrections/transfer", element: <CorrectionTransferPage /> },
        { path: "ingest/inbound", element: <InboundPage /> },
        { path: "ingest/new", element: <EnqueueIngestPage /> },
        { path: "ingest/normalize", element: <EnqueueNormalizePage /> },
        { path: "ingest/file-inspector", element: <FileInspectorPage /> },
        { path: "operations/jobs", element: <JobsPage /> },
        { path: "operations/jobs/:jobId", element: <JobDetailPage /> },
        { path: "operations/job-controls", element: <JobControlsPage /> },
        { path: "operations/schedules", element: <SchedulesPage /> },
        { path: "operations/schedules/new", element: <ScheduleEditorPage /> },
        { path: "operations/schedules/:scheduleId", element: <ScheduleEditorPage /> },
        { path: "storage/volumes", element: <StorageVolumesPage /> },
        { path: "storage/volumes/:volumeId", element: <VolumeEditorPage /> },
        { path: "storage/assets", element: <StorageAssetsPage /> },
        { path: "storage/assets/:assetId", element: <AssetDetailPage /> },
        { path: "library/artwork/maintenance", element: <ArtworkMaintenancePage /> },
        { path: "library/artwork/:ownerKind/:ownerId", element: <ArtworkPage /> },
        { path: "reports/statistics", element: <StatisticsPage /> },
        { path: "reports/catalog", element: <ReportCatalogPage /> },
        { path: "reports/completeness", element: <ReportCompletenessPage /> },
        {
          path: "reports/releases/missing-artwork",
          element: <ReportMissingReleaseArtworkPage />,
        },
        {
          path: "reports/artists/missing-artwork",
          element: <ReportMissingArtistArtworkPage />,
        },
        { path: "reports/storage", element: <ReportStoragePage /> },
        { path: "reports/providers", element: <ReportProvidersPage /> },
        { path: "reports/jobs", element: <ReportJobsPage /> },
        { path: "reports/now-playing", element: <NowPlayingPage /> },
        { path: "reports/quality", element: <ReportQualityPage /> },
        { path: "reports/ingestion", element: <ReportIngestionPage /> },
        { path: "reports/snapshots", element: <ReportSnapshotsPage /> },
        { path: "reports/acclaim", element: <AcclaimReportPage /> },
        { path: "reports/curations", element: <CurationsReportPage /> },
        {
          path: "reports/snapshots/:snapshotId",
          element: <ReportSnapshotDetailPage />,
        },
        { path: "access/accounts", element: <AccountsPage /> },
        { path: "access/accounts/invite", element: <AccountInvitePage /> },
        {
          path: "access/accounts/:accountId/profile",
          element: <ProfilePage />,
        },
        { path: "access/accounts/:accountId", element: <AccountDetailPage /> },
        { path: "access/mail-diagnostics", element: <MailDiagnosticsPage /> },
        { path: "access/devices", element: <DevicesPage /> },
        { path: "access/compatibility", element: <CompatibilityCredentialsPage /> },
        { path: "integrations/automation", element: <AutomationCredentialsPage /> },
        { path: "integrations/automation/new", element: <AutomationIssuePage /> },
        {
          path: "integrations/credentials/:credentialId",
          element: <CredentialRevokePage />,
        },
        { path: "integrations/providers", element: <ProviderCircuitsPage /> },
        { path: "integrations/musicbrainz", element: <MusicbrainzDatabasePage /> },
        { path: "system/notifications", element: <NotificationDeliveriesPage /> },
        { path: "system/logs", element: <SystemLogsPage /> },
        { path: "settings/notifications", element: <NotificationPreferencesPage /> },
        { path: "system/legacy", element: <LegacyPage /> },
        { path: "system/legacy/reconcile", element: <LegacyReconcilePage /> },
        { path: "system/legacy/user-state", element: <UserStateImportPage /> },
        { path: "system/status", element: <SystemStatusPage /> },
        { path: "system/configuration", element: <ConfigurationPage /> },
        { path: "system/doctor", element: <DoctorPage /> },
        { path: "settings/appearance", element: <AppearancePage /> },
        { path: "settings/profile", element: <ProfilePage /> },
        { path: "*", element: <NotFoundPage /> },
      ],
    },
  ],
  { basename: basename === "" ? "/" : basename },
);
