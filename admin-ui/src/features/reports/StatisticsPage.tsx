import { useMemo, useState, type ReactNode } from "react";
import { NavLink } from "react-router";
import {
  IconActivity,
  IconCalendar,
  IconClock,
  IconCloud,
  IconDatabase,
  IconDisc,
  IconDownload,
  IconHeadphones,
  IconMusic,
  IconPlayerPlay,
  IconRefresh,
  IconServer,
  IconSparkles,
  IconTrophy,
  IconUsers,
} from "@tabler/icons-react";
import {
  getAdminNowPlaying,
  getCatalogStats,
  getMusicbrainzStatus,
  getReportCatalog,
  getReportHighlights,
  getReportIngestion,
  getReportJobs,
  getReportMissingArtistArtwork,
  getReportMissingReleaseArtwork,
  getReportProviders,
  getReportQuality,
  getReportStorage,
} from "../../api/endpoints";
import { useApiResource } from "../../shared/useApiResource";
import { usePageTitle } from "../../shared/usePageTitle";
import { downloadJson } from "../../shared/download";
import {
  formatBytes,
  formatCount,
  formatDateTime,
  formatDuration,
  formatInterval,
  humanizeToken,
  parseTimestamp,
} from "../../shared/format";
import {
  KeyValueList,
  PageHeader,
  Panel,
  ProgressBar,
  StatusPill,
} from "../../design-system/layout";
import { Button, LinkButton } from "../../design-system/Button";
import { AsyncBoundary } from "../../design-system/AsyncBoundary";
import { MetricGrid } from "../../design-system/MetricGrid";
import { BarChart, LineChart, type ChartDatum } from "../../design-system/Charts";
import { useToast } from "../../design-system/Toast";

type WindowDays = 7 | 30 | 90;

const WINDOW_OPTIONS: ReadonlyArray<WindowDays> = [7, 30, 90];

function dayRange(days: WindowDays) {
  const now = new Date();
  const to = now.getTime();
  const from = to - days * 86_400_000;
  return {
    fromMillis: from,
    toMillis: to,
    timezone: Intl.DateTimeFormat().resolvedOptions().timeZone || "UTC",
  };
}

function mapToChartData(values: Record<string, number> | undefined): ChartDatum[] {
  if (!values) return [];
  return Object.entries(values)
    .filter(([, value]) => value > 0)
    .sort((a, b) => b[1] - a[1])
    .map(([label, value]) => ({ label: humanizeToken(label), value }));
}

function percentOf(numerator: number, denominator: number): number | null {
  if (denominator <= 0) return null;
  return Math.max(0, Math.min(100, Math.round((numerator / denominator) * 1000) / 10));
}

function formatDaysHours(ms: number): string {
  const totalHours = Math.floor(ms / 3_600_000);
  const days = Math.floor(totalHours / 24);
  const hours = totalHours % 24;
  if (days > 0) return `${days.toLocaleString()}d ${hours}h of audio`;
  if (totalHours > 0) return `${totalHours}h of audio`;
  return formatDuration(ms);
}

function CoverageRow({
  label,
  covered,
  total,
  missingLabel,
  to,
}: {
  label: string;
  covered: number;
  total: number;
  missingLabel?: string;
  to?: string;
}) {
  const pct = percentOf(covered, total);
  const missing = Math.max(0, total - covered);
  return (
    <div
      style={{
        display: "flex",
        flexDirection: "column",
        gap: 6,
        padding: "10px 0",
        borderBottom: "1px solid var(--border)",
      }}
    >
      <div
        style={{
          display: "flex",
          justifyContent: "space-between",
          alignItems: "baseline",
          gap: 12,
        }}
      >
        <span className="row-strong">{label}</span>
        <span className="small">
          {pct !== null ? <strong>{pct.toFixed(1)}%</strong> : "—"} ·{" "}
          {formatCount(covered)} / {formatCount(total)}
          {missing > 0 && missingLabel ? (
            <>
              {" "}
              (
              {to ? (
                <NavLink to={to}>
                  {formatCount(missing)} {missingLabel}
                </NavLink>
              ) : (
                `${formatCount(missing)} ${missingLabel}`
              )}
              )
            </>
          ) : null}
        </span>
      </div>
      <ProgressBar percent={pct ?? 0} label={label} />
    </div>
  );
}

function HighlightCard({
  icon,
  label,
  stat,
  title,
  to,
  subtitle,
  emptyLabel = "No data yet",
}: {
  icon: ReactNode;
  label: string;
  stat?: string;
  title?: string;
  to?: string;
  subtitle?: ReactNode;
  emptyLabel?: string;
}) {
  return (
    <div
      style={{
        display: "flex",
        flexDirection: "column",
        gap: 6,
        padding: "12px 14px",
        borderRadius: 10,
        border: "1px solid var(--border)",
        background: "var(--surface-raised, rgba(255, 255, 255, 0.02))",
        minWidth: 0,
      }}
    >
      <div
        style={{
          display: "flex",
          alignItems: "center",
          justifyContent: "space-between",
          gap: 8,
        }}
      >
        <span
          className="small subtle"
          style={{ display: "inline-flex", alignItems: "center", gap: 6 }}
        >
          {icon}
          {label}
        </span>
        {stat ? (
          <span className="small" style={{ fontWeight: 700, whiteSpace: "nowrap" }}>
            {stat}
          </span>
        ) : null}
      </div>
      {title && to ? (
        <NavLink
          to={to}
          className="row-strong"
          style={{
            overflow: "hidden",
            textOverflow: "ellipsis",
            whiteSpace: "nowrap",
          }}
          title={title}
        >
          {title}
        </NavLink>
      ) : (
        <span className="small subtle">{emptyLabel}</span>
      )}
      {subtitle ? (
        <div
          className="small subtle"
          style={{
            overflow: "hidden",
            textOverflow: "ellipsis",
            whiteSpace: "nowrap",
          }}
        >
          {subtitle}
        </div>
      ) : null}
    </div>
  );
}

export function StatisticsPage() {
  usePageTitle("Reports · Statistics");
  const { notify } = useToast();
  const [windowDays, setWindowDays] = useState<WindowDays>(30);
  const [selectedMetric, setSelectedMetric] = useState<string>("");
  const [jobsChartMode, setJobsChartMode] = useState<"kind" | "state">("kind");

  const range = useMemo(() => dayRange(windowDays), [windowDays]);

  const catalog = useApiResource((s) => getReportCatalog(s), "stats-report-catalog");
  const highlights = useApiResource(
    (s) => getReportHighlights(s),
    "stats-report-highlights",
  );
  const catalogStats = useApiResource((s) => getCatalogStats(s), "stats-catalog-plays");
  const storage = useApiResource((s) => getReportStorage(s), "stats-report-storage");
  const quality = useApiResource((s) => getReportQuality(s), "stats-report-quality");
  const jobs = useApiResource((s) => getReportJobs(s), "stats-report-jobs");
  const providers = useApiResource(
    (s) => getReportProviders(s),
    "stats-report-providers",
  );
  const ingestion = useApiResource(
    (s) => getReportIngestion(range, s),
    `stats-report-ingestion:${windowDays}`,
  );
  const missingReleaseArt = useApiResource(
    (s) => getReportMissingReleaseArtwork(s),
    "stats-missing-release-art",
  );
  const missingArtistArt = useApiResource(
    (s) => getReportMissingArtistArtwork(s),
    "stats-missing-artist-art",
  );
  const nowPlaying = useApiResource((s) => getAdminNowPlaying(s), "stats-now-playing");
  const musicbrainz = useApiResource(
    (s) => getMusicbrainzStatus(s),
    "stats-musicbrainz-status",
  );

  const refreshing =
    catalog.refreshing ||
    highlights.refreshing ||
    catalogStats.refreshing ||
    storage.refreshing ||
    quality.refreshing ||
    jobs.refreshing ||
    providers.refreshing ||
    ingestion.refreshing ||
    missingReleaseArt.refreshing ||
    missingArtistArt.refreshing ||
    nowPlaying.refreshing ||
    musicbrainz.refreshing;

  const reloadAll = () => {
    catalog.reload();
    highlights.reload();
    catalogStats.reload();
    storage.reload();
    quality.reload();
    jobs.reload();
    providers.reload();
    ingestion.reload();
    missingReleaseArt.reload();
    missingArtistArt.reload();
    nowPlaying.reload();
    musicbrainz.reload();
  };

  const ingestionMetrics = useMemo(() => {
    const totals = ingestion.data?.totals ?? {};
    return Object.entries(totals).sort((a, b) => b[1] - a[1]);
  }, [ingestion.data]);

  const activeMetric = useMemo(() => {
    if (
      selectedMetric &&
      ingestionMetrics.some(([metric]) => metric === selectedMetric)
    ) {
      return selectedMetric;
    }
    return ingestionMetrics[0]?.[0] ?? "";
  }, [selectedMetric, ingestionMetrics]);

  const ingestionSeries: ChartDatum[] = useMemo(() => {
    if (!ingestion.data || !activeMetric) return [];
    return ingestion.data.days.map((day) => ({
      label: day.day.slice(5),
      value: day.metrics[activeMetric] ?? 0,
    }));
  }, [ingestion.data, activeMetric]);

  const catalogData = catalog.data;
  const highlightsData = highlights.data;
  const storageData = storage.data;
  const qualityData = quality.data;
  const jobsData = jobs.data;
  const providersData = providers.data;
  const mbData = musicbrainz.data;
  const liveCount = nowPlaying.data?.items.length ?? 0;

  const playablePct = catalogData
    ? percentOf(catalogData.playableTracks, catalogData.tracks)
    : null;
  const avgTracksPerRelease =
    catalogData && catalogData.releases > 0
      ? (catalogData.tracks / catalogData.releases).toFixed(1)
      : null;

  const activeVolumes = storageData
    ? Object.entries(storageData.volumes).reduce(
        (sum, [key, count]) => (key === "active" ? sum + count : sum),
        0,
      )
    : 0;
  const totalVolumes = storageData
    ? Object.values(storageData.volumes).reduce((sum, count) => sum + count, 0)
    : 0;

  const assetLifecycleChart = useMemo(
    () => mapToChartData(storageData?.assetsByLifecycle),
    [storageData],
  );
  const locationStateChart = useMemo(
    () => mapToChartData(storageData?.locationsByState),
    [storageData],
  );
  const jobsChart = useMemo(
    () =>
      mapToChartData(jobsChartMode === "kind" ? jobsData?.byKind : jobsData?.byState),
    [jobsData, jobsChartMode],
  );
  const providersChart = useMemo(
    () => mapToChartData(providersData?.snapshotsByProvider),
    [providersData],
  );

  const exportSnapshot = () => {
    downloadJson("melodee-system-statistics.json", {
      exportedAt: new Date().toISOString(),
      windowDays,
      catalog: catalogData,
      highlights: highlightsData,
      catalogStats: catalogStats.data,
      storage: storageData,
      quality: qualityData,
      jobs: jobsData,
      providers: providersData,
      ingestion: ingestion.data,
      missingReleaseArtworkCount: missingReleaseArt.data?.count ?? null,
      missingArtistArtworkCount: missingArtistArt.data?.count ?? null,
      nowPlayingCount: liveCount,
      musicbrainz: mbData,
    });
    notify({ tone: "success", title: "System statistics exported as JSON" });
  };

  return (
    <>
      <PageHeader
        title="Statistics"
        description="System-wide catalog, listening, artwork coverage, storage, ingestion, quality, jobs, external providers and MusicBrainz mirror metrics."
        actions={
          <div className="button-row">
            <Button
              icon={<IconRefresh size={15} />}
              pending={refreshing}
              onClick={reloadAll}
            >
              Refresh all
            </Button>
            <Button
              icon={<IconDownload size={15} />}
              disabled={!catalogData}
              onClick={exportSnapshot}
            >
              Export JSON
            </Button>
          </div>
        }
      />

      <AsyncBoundary
        status={catalog.status}
        error={catalog.error}
        data={catalogData}
        onRetry={catalog.reload}
        forbiddenCapability="admin_reports"
        stale={catalog.stale}
        updatedAt={catalog.updatedAt}
        loadingLabel="Loading system statistics"
      >
        {catalogData ? (
          <div className="stack">
            <MetricGrid
              metrics={[
                {
                  label: "Tracks",
                  value: formatCount(catalogData.tracks),
                  note:
                    playablePct !== null
                      ? `${playablePct.toFixed(1)}% playable (${formatCount(catalogData.playableTracks)})`
                      : "Canonical Tracks",
                  icon: <IconMusic size={22} />,
                  tone: "success",
                  to: "/library/tracks",
                },
                {
                  label: "Releases",
                  value: formatCount(catalogData.releases),
                  note: avgTracksPerRelease
                    ? `${avgTracksPerRelease} avg Tracks / Release`
                    : "Active Releases",
                  icon: <IconDisc size={22} />,
                  tone: "info",
                  to: "/library/releases",
                },
                {
                  label: "Artists",
                  value: formatCount(catalogData.artists),
                  note:
                    catalogData.systemArtists > 0
                      ? `+ ${formatCount(catalogData.systemArtists)} system`
                      : "Canonical Artists",
                  icon: <IconUsers size={22} />,
                  to: "/library/artists",
                },
                {
                  label: "Total runtime",
                  value: formatDuration(catalogData.totalDurationMs),
                  note: formatDaysHours(catalogData.totalDurationMs),
                  icon: <IconClock size={22} />,
                },
                {
                  label: "Qualified plays",
                  value: catalogStats.data ? formatCount(catalogStats.data.plays) : "—",
                  note:
                    liveCount > 0
                      ? `${formatCount(liveCount)} active stream${liveCount === 1 ? "" : "s"} now`
                      : "All-time qualified live plays",
                  icon: <IconPlayerPlay size={22} />,
                  tone: liveCount > 0 ? "success" : "info",
                  to: "/reports/now-playing",
                },
                {
                  label: "Library storage",
                  value: storageData ? formatBytes(storageData.availableBytes) : "—",
                  note: storageData
                    ? `${formatCount(activeVolumes)} of ${formatCount(totalVolumes)} volume${totalVolumes === 1 ? "" : "s"} active`
                    : "Loading storage…",
                  icon: <IconDatabase size={22} />,
                  to: "/reports/storage",
                },
              ]}
            />

            <Panel title="Library records & highlights">
              {highlightsData ? (
                <div className="grid3">
                  <HighlightCard
                    icon={<IconTrophy size={15} />}
                    label="Artist with most Releases"
                    stat={
                      highlightsData.artistMostReleases
                        ? `${formatCount(highlightsData.artistMostReleases.releaseCount)} Releases`
                        : undefined
                    }
                    title={highlightsData.artistMostReleases?.artistName}
                    to={
                      highlightsData.artistMostReleases
                        ? `/library/artists/${highlightsData.artistMostReleases.artistId}`
                        : undefined
                    }
                    subtitle={
                      highlightsData.artistMostReleases
                        ? `${formatCount(highlightsData.artistMostReleases.trackCount)} Tracks`
                        : undefined
                    }
                  />

                  <HighlightCard
                    icon={<IconUsers size={15} />}
                    label="Artist with most Tracks"
                    stat={
                      highlightsData.artistMostTracks
                        ? `${formatCount(highlightsData.artistMostTracks.trackCount)} Tracks`
                        : undefined
                    }
                    title={highlightsData.artistMostTracks?.artistName}
                    to={
                      highlightsData.artistMostTracks
                        ? `/library/artists/${highlightsData.artistMostTracks.artistId}`
                        : undefined
                    }
                    subtitle={
                      highlightsData.artistMostTracks
                        ? `${formatCount(highlightsData.artistMostTracks.releaseCount)} Releases`
                        : undefined
                    }
                  />

                  <HighlightCard
                    icon={<IconDisc size={15} />}
                    label="Release with most Tracks"
                    stat={
                      highlightsData.releaseMostTracks
                        ? `${formatCount(highlightsData.releaseMostTracks.trackCount)} Tracks`
                        : undefined
                    }
                    title={highlightsData.releaseMostTracks?.releaseTitle}
                    to={
                      highlightsData.releaseMostTracks
                        ? `/library/releases/${highlightsData.releaseMostTracks.releaseId}`
                        : undefined
                    }
                    subtitle={
                      highlightsData.releaseMostTracks ? (
                        <>
                          <NavLink
                            to={`/library/artists/${highlightsData.releaseMostTracks.artistId}`}
                          >
                            {highlightsData.releaseMostTracks.artistName}
                          </NavLink>
                          {" · "}
                          {highlightsData.releaseMostTracks.originalYear}
                          {highlightsData.releaseMostTracks.totalDurationMs > 0
                            ? ` · ${formatDuration(highlightsData.releaseMostTracks.totalDurationMs)}`
                            : ""}
                        </>
                      ) : undefined
                    }
                  />

                  <HighlightCard
                    icon={<IconClock size={15} />}
                    label="Longest Release"
                    stat={
                      highlightsData.longestRelease
                        ? formatDuration(highlightsData.longestRelease.totalDurationMs)
                        : undefined
                    }
                    title={highlightsData.longestRelease?.releaseTitle}
                    to={
                      highlightsData.longestRelease
                        ? `/library/releases/${highlightsData.longestRelease.releaseId}`
                        : undefined
                    }
                    subtitle={
                      highlightsData.longestRelease ? (
                        <>
                          <NavLink
                            to={`/library/artists/${highlightsData.longestRelease.artistId}`}
                          >
                            {highlightsData.longestRelease.artistName}
                          </NavLink>
                          {" · "}
                          {formatCount(highlightsData.longestRelease.trackCount)} Tracks
                          · {highlightsData.longestRelease.originalYear}
                        </>
                      ) : undefined
                    }
                  />

                  <HighlightCard
                    icon={<IconMusic size={15} />}
                    label="Longest Track"
                    stat={
                      highlightsData.longestTrack
                        ? formatDuration(highlightsData.longestTrack.durationMs)
                        : undefined
                    }
                    title={highlightsData.longestTrack?.trackTitle}
                    to={
                      highlightsData.longestTrack
                        ? `/library/tracks/${highlightsData.longestTrack.trackId}`
                        : undefined
                    }
                    subtitle={
                      highlightsData.longestTrack ? (
                        <>
                          {highlightsData.longestTrack.artistId &&
                          highlightsData.longestTrack.artistName ? (
                            <NavLink
                              to={`/library/artists/${highlightsData.longestTrack.artistId}`}
                            >
                              {highlightsData.longestTrack.artistName}
                            </NavLink>
                          ) : null}
                          {highlightsData.longestTrack.artistName &&
                          highlightsData.longestTrack.releaseTitle
                            ? " · "
                            : null}
                          {highlightsData.longestTrack.releaseId &&
                          highlightsData.longestTrack.releaseTitle ? (
                            <NavLink
                              to={`/library/releases/${highlightsData.longestTrack.releaseId}`}
                            >
                              {highlightsData.longestTrack.releaseTitle}
                            </NavLink>
                          ) : null}
                        </>
                      ) : undefined
                    }
                  />

                  <div
                    style={{
                      display: "flex",
                      flexDirection: "column",
                      gap: 8,
                      padding: "12px 14px",
                      borderRadius: 10,
                      border: "1px solid var(--border)",
                      background: "var(--surface-raised, rgba(255, 255, 255, 0.02))",
                      minWidth: 0,
                    }}
                  >
                    <span
                      className="small subtle"
                      style={{ display: "inline-flex", alignItems: "center", gap: 6 }}
                    >
                      <IconCalendar size={15} />
                      Catalog span
                    </span>
                    <div
                      style={{
                        display: "flex",
                        flexDirection: "column",
                        gap: 4,
                        minWidth: 0,
                      }}
                    >
                      {highlightsData.oldestRelease ? (
                        <div
                          className="small"
                          style={{
                            overflow: "hidden",
                            textOverflow: "ellipsis",
                            whiteSpace: "nowrap",
                          }}
                        >
                          <span className="subtle">
                            Oldest ({highlightsData.oldestRelease.originalYear}):{" "}
                          </span>
                          <NavLink
                            to={`/library/releases/${highlightsData.oldestRelease.releaseId}`}
                            className="row-strong"
                          >
                            {highlightsData.oldestRelease.releaseTitle}
                          </NavLink>
                          <span className="subtle">
                            {" · "}
                            {highlightsData.oldestRelease.artistName}
                          </span>
                        </div>
                      ) : (
                        <span className="small subtle">Oldest: —</span>
                      )}
                      {highlightsData.newestRelease ? (
                        <div
                          className="small"
                          style={{
                            overflow: "hidden",
                            textOverflow: "ellipsis",
                            whiteSpace: "nowrap",
                          }}
                        >
                          <span className="subtle">
                            Newest ({highlightsData.newestRelease.originalYear}):{" "}
                          </span>
                          <NavLink
                            to={`/library/releases/${highlightsData.newestRelease.releaseId}`}
                            className="row-strong"
                          >
                            {highlightsData.newestRelease.releaseTitle}
                          </NavLink>
                          <span className="subtle">
                            {" · "}
                            {highlightsData.newestRelease.artistName}
                          </span>
                        </div>
                      ) : (
                        <span className="small subtle">Newest: —</span>
                      )}
                    </div>
                  </div>

                  <HighlightCard
                    icon={<IconPlayerPlay size={15} />}
                    label="Most played Artist"
                    stat={
                      highlightsData.mostPlayedArtist
                        ? `${formatCount(highlightsData.mostPlayedArtist.playCount)} plays`
                        : undefined
                    }
                    title={highlightsData.mostPlayedArtist?.artistName}
                    to={
                      highlightsData.mostPlayedArtist
                        ? `/library/artists/${highlightsData.mostPlayedArtist.artistId}`
                        : undefined
                    }
                    emptyLabel="No qualified plays yet"
                  />

                  <HighlightCard
                    icon={<IconPlayerPlay size={15} />}
                    label="Most played Release"
                    stat={
                      highlightsData.mostPlayedRelease
                        ? `${formatCount(highlightsData.mostPlayedRelease.playCount)} plays`
                        : undefined
                    }
                    title={highlightsData.mostPlayedRelease?.releaseTitle}
                    to={
                      highlightsData.mostPlayedRelease
                        ? `/library/releases/${highlightsData.mostPlayedRelease.releaseId}`
                        : undefined
                    }
                    subtitle={
                      highlightsData.mostPlayedRelease ? (
                        <>
                          <NavLink
                            to={`/library/artists/${highlightsData.mostPlayedRelease.artistId}`}
                          >
                            {highlightsData.mostPlayedRelease.artistName}
                          </NavLink>
                          {" · "}
                          {highlightsData.mostPlayedRelease.originalYear}
                        </>
                      ) : undefined
                    }
                    emptyLabel="No qualified plays yet"
                  />

                  <HighlightCard
                    icon={<IconPlayerPlay size={15} />}
                    label="Most played Track"
                    stat={
                      highlightsData.mostPlayedTrack
                        ? `${formatCount(highlightsData.mostPlayedTrack.playCount)} plays`
                        : undefined
                    }
                    title={highlightsData.mostPlayedTrack?.trackTitle}
                    to={
                      highlightsData.mostPlayedTrack
                        ? `/library/tracks/${highlightsData.mostPlayedTrack.trackId}`
                        : undefined
                    }
                    subtitle={
                      highlightsData.mostPlayedTrack ? (
                        <>
                          {highlightsData.mostPlayedTrack.artistId &&
                          highlightsData.mostPlayedTrack.artistName ? (
                            <NavLink
                              to={`/library/artists/${highlightsData.mostPlayedTrack.artistId}`}
                            >
                              {highlightsData.mostPlayedTrack.artistName}
                            </NavLink>
                          ) : null}
                          {highlightsData.mostPlayedTrack.artistName &&
                          highlightsData.mostPlayedTrack.releaseTitle
                            ? " · "
                            : null}
                          {highlightsData.mostPlayedTrack.releaseId &&
                          highlightsData.mostPlayedTrack.releaseTitle ? (
                            <NavLink
                              to={`/library/releases/${highlightsData.mostPlayedTrack.releaseId}`}
                            >
                              {highlightsData.mostPlayedTrack.releaseTitle}
                            </NavLink>
                          ) : null}
                        </>
                      ) : undefined
                    }
                    emptyLabel="No qualified plays yet"
                  />
                </div>
              ) : (
                <p className="small subtle">Loading library highlights…</p>
              )}
            </Panel>

            <div className="grid2">
              <Panel
                title="Catalog & artwork coverage"
                actions={<LinkButton to="/reports/catalog">Catalog report</LinkButton>}
              >
                <div style={{ display: "flex", flexDirection: "column" }}>
                  <CoverageRow
                    label="Playable Track coverage"
                    covered={catalogData.playableTracks}
                    total={catalogData.tracks}
                    missingLabel="unplayable"
                  />
                  {missingReleaseArt.data ? (
                    <CoverageRow
                      label="Release cover artwork"
                      covered={Math.max(
                        0,
                        catalogData.releases - missingReleaseArt.data.count,
                      )}
                      total={catalogData.releases}
                      missingLabel="missing covers"
                      to="/reports/releases/missing-artwork"
                    />
                  ) : null}
                  {missingArtistArt.data ? (
                    <CoverageRow
                      label="Artist portrait artwork"
                      covered={Math.max(
                        0,
                        catalogData.artists - missingArtistArt.data.count,
                      )}
                      total={catalogData.artists}
                      missingLabel="missing portraits"
                      to="/reports/artists/missing-artwork"
                    />
                  ) : null}
                </div>
                <div style={{ marginTop: 12 }}>
                  <KeyValueList
                    items={[
                      {
                        term: "Release memberships",
                        value: formatCount(catalogData.memberships),
                      },
                      {
                        term: "Tracks without preferred asset",
                        value: formatCount(catalogData.tracksWithoutPreferredAsset),
                      },
                      {
                        term: "Preferred asset · duration unknown",
                        value: formatCount(catalogData.unknownDurationTracks),
                      },
                      {
                        term: "Report snapshot time",
                        value: formatDateTime(parseTimestamp(catalogData.generatedAt)),
                      },
                    ]}
                  />
                </div>
              </Panel>

              <Panel
                title="Quality & review health"
                actions={
                  <div className="button-row">
                    <LinkButton to="/reviews">Open reviews</LinkButton>
                    <LinkButton to="/reports/quality">Quality report</LinkButton>
                  </div>
                }
              >
                {qualityData ? (
                  <div className="stack-sm">
                    <KeyValueList
                      items={[
                        {
                          term: "Assessment coverage",
                          value: (
                            <StatusPill
                              tone={
                                qualityData.assessmentCoverage === "complete"
                                  ? "success"
                                  : "warning"
                              }
                              label={humanizeToken(qualityData.assessmentCoverage)}
                            />
                          ),
                        },
                        {
                          term: "Open reviews",
                          value: (
                            <StatusPill
                              tone={
                                qualityData.openReviews === 0 ? "success" : "warning"
                              }
                              label={formatCount(qualityData.openReviews)}
                            />
                          ),
                        },
                        {
                          term: "Oldest open review age",
                          value:
                            qualityData.oldestOpenReviewAgeMs === null
                              ? "None open"
                              : formatInterval(qualityData.oldestOpenReviewAgeMs),
                        },
                        {
                          term: "Distinct review reasons",
                          value: formatCount(
                            Object.keys(qualityData.openReviewByReason).length,
                          ),
                        },
                      ]}
                    />
                    {Object.keys(qualityData.reviewByState).length > 0 ? (
                      <BarChart
                        data={mapToChartData(qualityData.reviewByState)}
                        unit="reviews"
                        ariaLabel="Review cases by state"
                        height={165}
                      />
                    ) : (
                      <p className="muted-block">
                        <IconSparkles
                          size={15}
                          style={{ verticalAlign: "text-bottom", marginRight: 6 }}
                        />
                        No review cases recorded.
                      </p>
                    )}
                  </div>
                ) : (
                  <p className="small subtle">Loading quality metrics…</p>
                )}
              </Panel>
            </div>

            <Panel
              title={`Ingestion activity (last ${windowDays} days)`}
              actions={
                <div className="button-row">
                  {WINDOW_OPTIONS.map((days) => (
                    <Button
                      key={days}
                      compact
                      variant={windowDays === days ? "primary" : "secondary"}
                      onClick={() => setWindowDays(days)}
                    >
                      {days}d
                    </Button>
                  ))}
                  <LinkButton to="/reports/ingestion">Full ingestion report</LinkButton>
                </div>
              }
            >
              {ingestion.data ? (
                <div className="stack-sm">
                  {ingestionMetrics.length > 0 ? (
                    <div className="button-row" style={{ flexWrap: "wrap" }}>
                      {ingestionMetrics.map(([metric, total]) => (
                        <Button
                          key={metric}
                          compact
                          variant={activeMetric === metric ? "primary" : "secondary"}
                          onClick={() => setSelectedMetric(metric)}
                        >
                          {humanizeToken(metric)} ({formatCount(total)})
                        </Button>
                      ))}
                    </div>
                  ) : null}
                  {ingestionSeries.length > 0 ? (
                    <LineChart
                      data={ingestionSeries}
                      unit={humanizeToken(activeMetric)}
                      ariaLabel={`${humanizeToken(activeMetric)} over the last ${windowDays} days`}
                      height={210}
                    />
                  ) : (
                    <p className="muted-block">
                      No ingestion activity recorded in this {windowDays}-day window.
                    </p>
                  )}
                  <div className="small subtle">
                    Range {ingestion.data.fromDay} to {ingestion.data.toDay} · timezone{" "}
                    {ingestion.data.timezone} · coverage{" "}
                    {humanizeToken(ingestion.data.coverage)}
                  </div>
                </div>
              ) : (
                <p className="small subtle">Loading ingestion trend…</p>
              )}
            </Panel>

            <div className="grid2">
              <Panel
                title="Storage & media lifecycle"
                actions={<LinkButton to="/reports/storage">Storage report</LinkButton>}
              >
                {storageData ? (
                  <div className="stack-sm">
                    <KeyValueList
                      items={[
                        {
                          term: "Available media bytes",
                          value: (
                            <strong>{formatBytes(storageData.availableBytes)}</strong>
                          ),
                        },
                        {
                          term: "Retired location bytes",
                          value: formatBytes(storageData.retiredLocationBytes),
                        },
                        {
                          term: "Active volumes",
                          value: `${formatCount(activeVolumes)} / ${formatCount(totalVolumes)}`,
                        },
                      ]}
                    />
                    {assetLifecycleChart.length > 0 ? (
                      <BarChart
                        data={assetLifecycleChart}
                        unit="assets"
                        ariaLabel="Media assets by lifecycle state"
                        height={170}
                      />
                    ) : null}
                    {locationStateChart.length > 0 ? (
                      <BarChart
                        data={locationStateChart}
                        unit="locations"
                        ariaLabel="Asset locations by state"
                        height={160}
                      />
                    ) : null}
                  </div>
                ) : (
                  <p className="small subtle">Loading storage metrics…</p>
                )}
              </Panel>

              <Panel
                title="Jobs & worker throughput"
                actions={
                  <div className="button-row">
                    <Button
                      compact
                      variant={jobsChartMode === "kind" ? "primary" : "secondary"}
                      onClick={() => setJobsChartMode("kind")}
                    >
                      By kind
                    </Button>
                    <Button
                      compact
                      variant={jobsChartMode === "state" ? "primary" : "secondary"}
                      onClick={() => setJobsChartMode("state")}
                    >
                      By state
                    </Button>
                    <LinkButton to="/reports/jobs">Jobs report</LinkButton>
                  </div>
                }
              >
                {jobsData ? (
                  <div className="stack-sm">
                    <KeyValueList
                      items={[
                        {
                          term: "Failed jobs",
                          value: (
                            <StatusPill
                              tone={jobsData.failed === 0 ? "success" : "danger"}
                              label={formatCount(jobsData.failed)}
                            />
                          ),
                        },
                        {
                          term: "Retrying",
                          value: formatCount(jobsData.retrying),
                        },
                        {
                          term: "Cancellation requested",
                          value: formatCount(jobsData.cancelRequested),
                        },
                        {
                          term: "Oldest queued age",
                          value:
                            jobsData.oldestQueuedAgeMs === null
                              ? "Queue empty"
                              : formatInterval(jobsData.oldestQueuedAgeMs),
                        },
                      ]}
                    />
                    {jobsChart.length > 0 ? (
                      <BarChart
                        data={jobsChart}
                        unit="jobs"
                        ariaLabel={`Jobs grouped by ${jobsChartMode}`}
                        height={190}
                      />
                    ) : (
                      <p className="muted-block">No job counts reported.</p>
                    )}
                  </div>
                ) : (
                  <p className="small subtle">Loading job metrics…</p>
                )}
              </Panel>
            </div>

            <div className="grid3">
              <Panel
                title="External providers"
                actions={
                  <LinkButton to="/reports/providers">Providers report</LinkButton>
                }
              >
                {providersData ? (
                  <div className="stack-sm">
                    <KeyValueList
                      items={[
                        {
                          term: "Circuits open",
                          value: (
                            <StatusPill
                              tone={
                                providersData.openCircuits === 0 ? "success" : "warning"
                              }
                              label={`${formatCount(providersData.openCircuits)} / ${formatCount(providersData.circuits)}`}
                            />
                          ),
                        },
                        {
                          term: "Cache entries",
                          value: formatCount(providersData.cacheEntries),
                        },
                        {
                          term: "Negative cache",
                          value: formatCount(providersData.negativeCacheEntries),
                        },
                        {
                          term: "Expired cache",
                          value: formatCount(providersData.expiredCacheEntries),
                        },
                      ]}
                    />
                    {providersChart.length > 0 ? (
                      <BarChart
                        data={providersChart}
                        unit="snapshots"
                        ariaLabel="Provider snapshots by provider"
                        height={155}
                      />
                    ) : (
                      <p className="small subtle">
                        <IconCloud
                          size={14}
                          style={{ verticalAlign: "text-bottom", marginRight: 5 }}
                        />
                        No provider snapshots recorded yet.
                      </p>
                    )}
                  </div>
                ) : (
                  <p className="small subtle">Loading provider metrics…</p>
                )}
              </Panel>

              <Panel
                title="MusicBrainz mirror"
                actions={
                  <LinkButton to="/integrations/musicbrainz">Manage mirror</LinkButton>
                }
              >
                {mbData ? (
                  <div className="stack-sm">
                    <KeyValueList
                      items={[
                        {
                          term: "Status",
                          value: (
                            <StatusPill
                              tone={
                                mbData.ready
                                  ? "success"
                                  : mbData.configured
                                    ? "warning"
                                    : "neutral"
                              }
                              label={
                                mbData.ready
                                  ? "Ready"
                                  : mbData.configured
                                    ? "Not synced"
                                    : "Not configured"
                              }
                            />
                          ),
                        },
                        ...(mbData.snapshotId
                          ? [{ term: "Snapshot", value: mbData.snapshotId }]
                          : []),
                        ...(mbData.importedAt
                          ? [
                              {
                                term: "Last import",
                                value: formatDateTime(
                                  parseTimestamp(mbData.importedAt),
                                ),
                              },
                            ]
                          : []),
                        ...(mbData.counts
                          ? [
                              {
                                term: "Artists",
                                value: formatCount(mbData.counts.artists),
                              },
                              {
                                term: "Release groups",
                                value: formatCount(mbData.counts.releaseGroups),
                              },
                              {
                                term: "Releases",
                                value: formatCount(mbData.counts.releases),
                              },
                              {
                                term: "Tracks",
                                value: formatCount(mbData.counts.tracks),
                              },
                              {
                                term: "Cover links",
                                value: formatCount(
                                  mbData.counts.releaseCovers +
                                    mbData.counts.releaseGroupCovers,
                                ),
                              },
                              {
                                term: "Wikidata links",
                                value: formatCount(mbData.counts.artistWikidata),
                              },
                            ]
                          : []),
                      ]}
                    />
                  </div>
                ) : (
                  <p className="small subtle">
                    <IconServer
                      size={14}
                      style={{ verticalAlign: "text-bottom", marginRight: 5 }}
                    />
                    MusicBrainz mirror status unavailable.
                  </p>
                )}
              </Panel>

              <Panel
                title="Live listening"
                actions={<LinkButton to="/reports/now-playing">Now Playing</LinkButton>}
              >
                {nowPlaying.data ? (
                  <div className="stack-sm">
                    <KeyValueList
                      items={[
                        {
                          term: "Active streams",
                          value: (
                            <StatusPill
                              tone={liveCount > 0 ? "success" : "neutral"}
                              label={formatCount(liveCount)}
                            />
                          ),
                        },
                        {
                          term: "Qualified plays (all time)",
                          value: catalogStats.data
                            ? formatCount(catalogStats.data.plays)
                            : "—",
                        },
                      ]}
                    />
                    {nowPlaying.data.items.length > 0 ? (
                      <ul
                        className="stack-sm"
                        style={{ listStyle: "none", padding: 0, margin: 0 }}
                      >
                        {nowPlaying.data.items.slice(0, 5).map((item) => (
                          <li
                            key={`${item.accountId}:${item.deviceId}:${item.trackId}`}
                            className="small"
                            style={{
                              padding: "6px 0",
                              borderTop: "1px solid var(--border)",
                            }}
                          >
                            <div className="row-strong">
                              <IconHeadphones
                                size={13}
                                style={{ verticalAlign: "text-bottom", marginRight: 5 }}
                              />
                              {item.trackTitle}
                            </div>
                            <div className="tiny subtle">
                              {item.artistName ?? "Unknown Artist"} ·{" "}
                              {item.accountDisplayName} ({humanizeToken(item.protocol)})
                            </div>
                          </li>
                        ))}
                      </ul>
                    ) : (
                      <p className="small subtle">
                        <IconActivity
                          size={14}
                          style={{ verticalAlign: "text-bottom", marginRight: 5 }}
                        />
                        No active listeners right now.
                      </p>
                    )}
                  </div>
                ) : (
                  <p className="small subtle">Loading live playback…</p>
                )}
              </Panel>
            </div>
          </div>
        ) : null}
      </AsyncBoundary>
    </>
  );
}
