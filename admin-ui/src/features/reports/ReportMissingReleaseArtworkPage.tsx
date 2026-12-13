import { NavLink } from "react-router";
import { fetchReportCsv, getReportMissingReleaseArtwork } from "../../api/endpoints";
import { useApiResource } from "../../shared/useApiResource";
import { usePageTitle } from "../../shared/usePageTitle";
import { formatCount, humanizeToken } from "../../shared/format";
import { useMutation } from "../../shared/useMutation";
import { downloadCsv } from "../../shared/download";
import { PageHeader, Panel, Notice } from "../../design-system/layout";
import {
  AsyncBoundary,
  EmptyState,
  MutationError,
} from "../../design-system/AsyncBoundary";
import { DataTable, type Column } from "../../design-system/DataTable";
import { Button } from "../../design-system/Button";
import { ReportRefresh } from "./ReportShared";

type Page = Awaited<ReturnType<typeof getReportMissingReleaseArtwork>>;
type Item = Page["items"][number];

const COLUMNS: ReadonlyArray<Column<Item>> = [
  {
    key: "title",
    header: "Release",
    render: (row) => (
      <NavLink to={`/library/artwork/release/${row.publicId}`} className="row-strong">
        {row.title}
      </NavLink>
    ),
  },
  {
    key: "artist",
    header: "Artist",
    render: (row) => (
      <NavLink to={`/library/artwork/artist/${row.artistId}`}>{row.artist}</NavLink>
    ),
  },
  {
    key: "year",
    header: "Year",
    numeric: true,
    render: (row) => row.year,
  },
  {
    key: "releaseKind",
    header: "Kind",
    render: (row) => humanizeToken(row.releaseKind),
  },
  {
    key: "trackCount",
    header: "Tracks",
    numeric: true,
    render: (row) => formatCount(row.trackCount),
  },
  {
    key: "additional",
    header: "Additional artwork",
    render: (row) => (row.hasAdditionalArtwork ? "Present" : "None"),
  },
];

export function ReportMissingReleaseArtworkPage() {
  usePageTitle("Reports · Releases without artwork");
  const report = useApiResource(
    (signal) => getReportMissingReleaseArtwork(signal),
    "report-missing-release-artwork",
  );
  const data = report.data;
  const csv = useMutation(() => fetchReportCsv("releases/missing-artwork"));

  return (
    <>
      <PageHeader
        title="Reports · Releases without artwork"
        description="Active Releases whose current primary artwork is missing. A Release is listed until an operator adds primary artwork; retired and additional-only rows do not satisfy the requirement."
        actions={
          <>
            <ReportRefresh
              onRefresh={() => report.reload()}
              pending={report.refreshing}
            />
            <Button
              pending={csv.pending}
              onClick={async () => {
                const result = await csv.run();
                if (result !== null) {
                  downloadCsv("releases-missing-artwork.csv", result);
                }
              }}
            >
              Export CSV
            </Button>
            {csv.error ? <MutationError error={csv.error} /> : null}
          </>
        }
      />
      <Panel>
        <Notice tone="info" title="Missing means no current primary artwork">
          The artwork model keeps one current primary image per owner (ADR-0054).
          Retired revisions and additional gallery imagery do not count as primary
          artwork. Follow a Release or Artist link to review and add the missing image.
        </Notice>
        <AsyncBoundary
          status={report.status}
          error={report.error}
          data={data}
          onRetry={report.reload}
          forbiddenCapability="admin_reports"
          stale={report.stale}
          updatedAt={report.updatedAt}
          loadingLabel="Loading Releases without artwork"
        >
          {data ? (
            <DataTable
              rows={data.items}
              columns={COLUMNS}
              rowKey={(row) => row.publicId}
              caption="Releases without current primary artwork"
              minWidth={860}
              empty={
                <EmptyState title="Every Release has primary artwork">
                  No active Release is missing current primary artwork.
                </EmptyState>
              }
            />
          ) : null}
        </AsyncBoundary>
      </Panel>
    </>
  );
}
