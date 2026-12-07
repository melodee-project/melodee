import { getReportCompleteness } from "../../api/endpoints";
import { useApiResource } from "../../shared/useApiResource";
import { usePageTitle } from "../../shared/usePageTitle";
import { formatCount } from "../../shared/format";
import { PageHeader, Panel, Notice } from "../../design-system/layout";
import { AsyncBoundary, EmptyState } from "../../design-system/AsyncBoundary";
import { DataTable, type Column } from "../../design-system/DataTable";
import { Button } from "../../design-system/Button";
import { ReportRefresh } from "./ReportShared";

type Page = Awaited<ReturnType<typeof getReportCompleteness>>;
type Item = Page["items"][number];

const COLUMNS: ReadonlyArray<Column<Item>> = [
  {
    key: "title",
    header: "Release",
    render: (row) => row.title,
  },
  {
    key: "artist",
    header: "Artist",
    render: (row) => row.artist,
  },
  {
    key: "year",
    header: "Year",
    numeric: true,
    render: (row) => row.year,
  },
  {
    key: "committed",
    header: "Committed",
    numeric: true,
    render: (row) => formatCount(row.committed),
  },
  {
    key: "observed",
    header: "Observed",
    numeric: true,
    render: (row) => (row.observed === null ? "unknown" : formatCount(row.observed)),
  },
  {
    key: "missing",
    header: "Missing",
    numeric: true,
    render: (row) => formatCount(row.missing),
  },
  {
    key: "openReviews",
    header: "Open reviews",
    numeric: true,
    render: (row) => formatCount(row.openReviews),
  },
];

async function downloadCompletenessCsv() {
  const response = await fetch("/api/v1/admin/reports/completeness?format=csv", {
    credentials: "include",
  });
  if (!response.ok) return;
  const blob = await response.blob();
  const url = URL.createObjectURL(blob);
  const anchor = document.createElement("a");
  anchor.href = url;
  anchor.download = "release-completeness.csv";
  anchor.click();
  URL.revokeObjectURL(url);
}

export function ReportCompletenessPage() {
  usePageTitle("Reports · Completeness");
  const report = useApiResource((signal) => getReportCompleteness(signal), "report-completeness");
  const data = report.data;

  return (
    <>
      <PageHeader
        title="Reports · Release completeness"
        description="Releases whose committed memberships fall short of the latest observed track count for their source, or that still carry open review cases. A later drop of the same release merges in place and clears the gap."
        actions={
          <>
            <ReportRefresh
              onRefresh={() => report.reload()}
              pending={report.refreshing}
            />
            <Button onClick={() => void downloadCompletenessCsv()}>
              Export CSV
            </Button>
          </>
        }
      />
      <Panel>
        <Notice
          tone="info"
          title="Committed versus observed"
        >
          Observed is the track count the ingestion run saw for the source
          directory (ADR-0053). Committed counts catalog memberships. A release
          listed here is short by the Missing column until a later drop or a
          resolved review case completes it.
        </Notice>
        <AsyncBoundary
          status={report.status}
          error={report.error}
          data={data}
          onRetry={report.reload}
          forbiddenCapability="admin_reports"
          stale={report.stale}
          updatedAt={report.updatedAt}
          loadingLabel="Loading completeness report"
        >
          {data ? (
            <DataTable
              rows={data.items}
              columns={COLUMNS}
              rowKey={(row) => row.publicId}
              caption="Incomplete releases"
              minWidth={860}
              empty={<EmptyState title="No incomplete releases" />}
            />
          ) : null}
        </AsyncBoundary>
      </Panel>
    </>
  );
}