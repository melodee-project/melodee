import { IconDisc, IconMusic, IconUsers } from "@tabler/icons-react";
import { getReportCatalog } from "../../api/endpoints";
import { useApiResource } from "../../shared/useApiResource";
import { usePageTitle } from "../../shared/usePageTitle";
import {
  formatCount,
  formatDateTime,
  formatDuration,
  parseTimestamp,
} from "../../shared/format";
import { PageHeader, Panel } from "../../design-system/layout";
import { AsyncBoundary } from "../../design-system/AsyncBoundary";
import { MetricGrid } from "../../design-system/MetricGrid";
import { ReportExportButtons, ReportMeta, ReportRefresh } from "./ReportShared";

export function ReportCatalogPage() {
  usePageTitle("Reports · Catalog");
  const report = useApiResource((signal) => getReportCatalog(signal), "report-catalog");
  const data = report.data;

  return (
    <>
      <PageHeader
        title="Reports · Catalog"
        description="Canonical identity counts, memberships and playable Track coverage. These are current report values, not a historical trend."
        actions={
          <>
            <ReportRefresh onRefresh={report.reload} pending={report.refreshing} />
            <ReportExportButtons kind="catalog" json={data} disabled={!data} />
          </>
        }
      />
      <AsyncBoundary
        status={report.status}
        error={report.error}
        data={data}
        onRetry={report.reload}
        forbiddenCapability="admin_reports"
        stale={report.stale}
        updatedAt={report.updatedAt}
        loadingLabel="Loading catalog report"
      >
        {data ? (
          <div className="stack">
            <MetricGrid
              metrics={[
                {
                  label: "Tracks",
                  value: formatCount(data.tracks),
                  note: "Canonical Track identities",
                  icon: <IconMusic size={22} />,
                  tone: "success",
                },
                {
                  label: "Releases",
                  value: formatCount(data.releases),
                  note: "Active Releases",
                  icon: <IconDisc size={22} />,
                },
                {
                  label: "Artists",
                  value: formatCount(data.artists),
                  note: `${formatCount(data.systemArtists)} system Artists`,
                  icon: <IconUsers size={22} />,
                },
                {
                  label: "Memberships",
                  value: formatCount(data.memberships),
                  note: "Release membership occurrences",
                },
                {
                  label: "Playable Tracks",
                  value: formatCount(data.playableTracks),
                  note: "Available + verified preferred media",
                },
                {
                  label: "Known duration",
                  value: formatDuration(data.totalDurationMs),
                  note: "Sum of known preferred durations",
                },
              ]}
            />
            <div className="grid2">
              <Panel title="Coverage and generation">
                <ReportMeta
                  generatedAt={data.generatedAt}
                  dictionaryVersion={data.dictionaryVersion}
                  extra={[
                    {
                      term: "Preferred asset · duration unknown",
                      value: formatCount(data.unknownDurationTracks),
                    },
                    {
                      term: "No preferred asset",
                      value: formatCount(data.tracksWithoutPreferredAsset),
                    },
                    {
                      term: "Generated (local)",
                      value: formatDateTime(parseTimestamp(data.generatedAt)),
                    },
                  ]}
                />
                <p className="muted-block" style={{ marginTop: 10 }}>
                  Duration unknown counts only Tracks with a preferred asset; ingest
                  rejects zero-duration audio, so 0 is normal and does not mean every
                  Track is playable. Tracks with no preferred asset are counted
                  separately, and Playable Tracks still require an available preferred
                  asset with a verified location.
                </p>
              </Panel>
              <Panel title="No historical chart">
                <p className="muted-block">
                  A single report snapshot cannot establish historical growth. This page
                  does not synthesize a trend line or compare against an invented
                  previous period. Capture a snapshot to preserve this point-in-time
                  response.
                </p>
              </Panel>
            </div>
          </div>
        ) : null}
      </AsyncBoundary>
    </>
  );
}
