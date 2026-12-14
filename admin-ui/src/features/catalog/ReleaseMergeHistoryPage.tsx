import { useState } from "react";
import { Link } from "react-router";
import { IconArrowsExchange, IconRefresh } from "@tabler/icons-react";
import { getReleaseMerge, listReleaseMerges } from "../../api/endpoints";
import type {
  ReleaseMergeReportMeta,
  StandaloneReleaseMergeReport,
} from "../../api/types";
import { useApiResource } from "../../shared/useApiResource";
import { usePageTitle } from "../../shared/usePageTitle";
import { formatCount, formatDateTime } from "../../shared/format";
import { PageHeader, Panel } from "../../design-system/layout";
import { AsyncBoundary, EmptyState } from "../../design-system/AsyncBoundary";
import { DataTable, type Column } from "../../design-system/DataTable";
import { Button } from "../../design-system/Button";

const COLUMNS: ReadonlyArray<Column<ReleaseMergeReportMeta>> = [
  {
    key: "merge",
    header: "Merge",
    render: (report) => (
      <span className="id-cell">
        <span className="row-strong">
          {report.sourceTitle} → {report.targetTitle}
        </span>
        <span className="row-sub mono">{report.id}</span>
      </span>
    ),
  },
  {
    key: "date",
    header: "Merged",
    render: (report) => formatDateTime(report.mergedAtMillis),
  },
  {
    key: "tracks",
    header: "Tracks",
    numeric: true,
    render: (report) =>
      `${formatCount(report.counts.tracksMoved)} moved · ${formatCount(
        report.counts.tracksMerged,
      )} consolidated · ${formatCount(report.counts.tracksAppended)} added`,
  },
  { key: "actor", header: "Actor", render: (report) => report.actor },
];

function ReportDetail({ report }: { report: StandaloneReleaseMergeReport }) {
  return (
    <div className="stack-sm">
      <dl className="kv">
        <dt>Source</dt>
        <dd>
          {report.sourceTitle} <span className="mono">{report.sourceReleaseId}</span>
        </dd>
        <dt>Target</dt>
        <dd>
          <Link to={`/library/releases/${report.targetReleaseId}`}>
            {report.targetTitle}
          </Link>{" "}
          <span className="mono">{report.targetReleaseId}</span>
        </dd>
        <dt>Reason</dt>
        <dd>{report.reason}</dd>
        <dt>Merged</dt>
        <dd>{formatDateTime(report.mergedAtMillis)}</dd>
        <dt>Tracks moved / consolidated / added / deduplicated</dt>
        <dd>
          {formatCount(report.counts.tracksMoved)} /{" "}
          {formatCount(report.counts.tracksMerged)} /{" "}
          {formatCount(report.counts.tracksAppended)} /{" "}
          {formatCount(report.counts.tracksDeduplicated)}
        </dd>
      </dl>
      <div className="table-scroll">
        <table>
          <caption>Source Track memberships at confirmation</caption>
          <thead>
            <tr>
              <th scope="col">Disc</th>
              <th scope="col">Position</th>
              <th scope="col">Track</th>
            </tr>
          </thead>
          <tbody>
            {report.sourceTracks.map((track) => (
              <tr key={track.membershipId}>
                <td>{track.discNumber}</td>
                <td>{track.position}</td>
                <th scope="row">{track.displayTitle ?? track.trackTitle}</th>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
    </div>
  );
}

export function ReleaseMergeHistoryPage() {
  usePageTitle("Release merges");
  const [selected, setSelected] = useState<string | null>(null);
  const history = useApiResource(
    (signal) => listReleaseMerges(50, null, signal),
    "release-merge-history",
  );
  const detail = useApiResource(
    (signal) => getReleaseMerge(selected ?? "", signal),
    `release-merge:${selected ?? "none"}`,
    { enabled: Boolean(selected) },
  );
  return (
    <>
      <PageHeader
        title="Release merges"
        description="One-way audited Release merges. The source Release and its memberships are removed; each report preserves the source snapshot and Track decisions."
        actions={
          <Button
            icon={<IconRefresh size={15} />}
            onClick={history.reload}
            pending={history.refreshing}
          >
            Refresh
          </Button>
        }
      />
      <div className="split">
        <Panel title="Merge history" icon={<IconArrowsExchange size={17} />} flush>
          <AsyncBoundary
            status={history.status}
            error={history.error}
            data={history.data}
            onRetry={history.reload}
            isEmpty={
              (history.data?.items.length ?? 0) === 0 && history.status === "ready"
            }
            emptyTitle="No Release merges"
            emptyBody="No standalone Release merge has been recorded."
            loadingLabel="Loading Release merges"
            forbiddenCapability="admin_catalog"
            stale={history.stale}
            updatedAt={history.updatedAt}
          >
            <DataTable
              rows={history.data?.items ?? []}
              columns={COLUMNS}
              rowKey={(report) => report.id}
              caption="Saved Release merge reports"
              selectedKey={selected}
              onSelect={(report) => setSelected(report.id)}
              minWidth={900}
            />
          </AsyncBoundary>
        </Panel>
        <Panel title="Saved report" className="inspector">
          {selected ? (
            <AsyncBoundary
              status={detail.status}
              error={detail.error}
              data={detail.data}
              onRetry={detail.reload}
            >
              {detail.data ? <ReportDetail report={detail.data} /> : null}
            </AsyncBoundary>
          ) : (
            <EmptyState title="Select a merge">
              Select a saved merge to inspect the source Release snapshot and Track
              decisions.
            </EmptyState>
          )}
        </Panel>
      </div>
    </>
  );
}
