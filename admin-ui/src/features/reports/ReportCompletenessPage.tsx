import { fetchReportCsv, getReportCompleteness } from "../../api/endpoints";
import { useApiResource } from "../../shared/useApiResource";
import { usePageTitle } from "../../shared/usePageTitle";
import { formatCount } from "../../shared/format";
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

export function ReportCompletenessPage() {
  usePageTitle("Reports · Completeness");
  const report = useApiResource(
    (signal) => getReportCompleteness(signal),
    "report-completeness",
  );
  const data = report.data;
  const csv = useMutation(() => fetchReportCsv("completeness"));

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
            <Button
              pending={csv.pending}
              onClick={async () => {
                const result = await csv.run();
                if (result !== null) {
                  downloadCsv("release-completeness.csv", result);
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
        <Notice tone="info" title="Committed versus observed">
          Observed is the track count the ingestion run saw for the source directory
          (ADR-0053). Committed counts catalog memberships. A release listed here is
          short by the Missing column until a later drop or a resolved review case
          completes it.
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
