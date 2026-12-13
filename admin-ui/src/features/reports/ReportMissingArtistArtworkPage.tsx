import { NavLink } from "react-router";
import { fetchReportCsv, getReportMissingArtistArtwork } from "../../api/endpoints";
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

type Page = Awaited<ReturnType<typeof getReportMissingArtistArtwork>>;
type Item = Page["items"][number];

const COLUMNS: ReadonlyArray<Column<Item>> = [
  {
    key: "displayName",
    header: "Artist",
    render: (row) => (
      <NavLink to={`/library/artwork/artist/${row.publicId}`} className="row-strong">
        {row.displayName}
      </NavLink>
    ),
  },
  {
    key: "kind",
    header: "Kind",
    render: (row) => humanizeToken(row.kind),
  },
  {
    key: "releaseCount",
    header: "Releases",
    numeric: true,
    render: (row) => formatCount(row.releaseCount),
  },
  {
    key: "additional",
    header: "Additional artwork",
    render: (row) => (row.hasAdditionalArtwork ? "Present" : "None"),
  },
];

export function ReportMissingArtistArtworkPage() {
  usePageTitle("Reports · Artists without artwork");
  const report = useApiResource(
    (signal) => getReportMissingArtistArtwork(signal),
    "report-missing-artist-artwork",
  );
  const data = report.data;
  const csv = useMutation(() => fetchReportCsv("artists/missing-artwork"));

  return (
    <>
      <PageHeader
        title="Reports · Artists without artwork"
        description="Active Artists whose current primary artwork is missing. Reserved system Artists are excluded. A retired or additional-only image does not satisfy the requirement."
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
                  downloadCsv("artists-missing-artwork.csv", result);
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
          artwork. Follow an Artist link to review and add the missing image.
        </Notice>
        <AsyncBoundary
          status={report.status}
          error={report.error}
          data={data}
          onRetry={report.reload}
          forbiddenCapability="admin_reports"
          stale={report.stale}
          updatedAt={report.updatedAt}
          loadingLabel="Loading Artists without artwork"
        >
          {data ? (
            <DataTable
              rows={data.items}
              columns={COLUMNS}
              rowKey={(row) => row.publicId}
              caption="Artists without current primary artwork"
              minWidth={620}
              empty={
                <EmptyState title="Every Artist has primary artwork">
                  No active Artist is missing current primary artwork.
                </EmptyState>
              }
            />
          ) : null}
        </AsyncBoundary>
      </Panel>
    </>
  );
}
