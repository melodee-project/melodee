import { useState } from "react";
import { Link } from "react-router";
import { IconArrowsExchange, IconRefresh } from "@tabler/icons-react";
import { getArtistMerge, listArtistMerges } from "../../api/endpoints";
import type { ArtistMergeReport, ArtistMergeReportMeta } from "../../api/types";
import { useApiResource } from "../../shared/useApiResource";
import { usePageTitle } from "../../shared/usePageTitle";
import { formatCount, formatDateTime, humanizeToken } from "../../shared/format";
import { PageHeader, Panel, StatusPill } from "../../design-system/layout";
import { AsyncBoundary, EmptyState } from "../../design-system/AsyncBoundary";
import { DataTable, type Column } from "../../design-system/DataTable";
import { Button } from "../../design-system/Button";

const COLUMNS: ReadonlyArray<Column<ArtistMergeReportMeta>> = [
  {
    key: "merge",
    header: "Merge",
    render: (report) => (
      <span className="id-cell">
        <span className="row-strong">
          {report.sourceArtistName} → {report.targetArtistName}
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
    key: "releases",
    header: "Releases",
    numeric: true,
    render: (report) =>
      `${formatCount(report.counts.releasesMerged)} merged · ${formatCount(
        report.counts.releasesMoved,
      )} moved`,
  },
  {
    key: "tracks",
    header: "Tracks",
    numeric: true,
    render: (report) =>
      `${formatCount(report.counts.tracksMerged)} merged · ${formatCount(
        report.counts.tracksAppended,
      )} added`,
  },
  {
    key: "actor",
    header: "Actor",
    render: (report) => report.actor,
  },
];

function ReportDetail({ report }: { report: ArtistMergeReport }) {
  return (
    <div className="stack-sm">
      <dl className="kv">
        <dt>Source</dt>
        <dd>
          {report.sourceArtistName}{" "}
          <span className="mono">{report.sourceArtistId}</span>
        </dd>
        <dt>Target</dt>
        <dd>
          <Link to={`/library/artists/${report.targetArtistId}`}>
            {report.targetArtistName}
          </Link>{" "}
          <span className="mono">{report.targetArtistId}</span>
        </dd>
        <dt>Reason</dt>
        <dd>{report.reason}</dd>
        <dt>Merged</dt>
        <dd>{formatDateTime(report.mergedAtMillis)}</dd>
        <dt>Releases merged / moved</dt>
        <dd>
          {formatCount(report.counts.releasesMerged)} /{" "}
          {formatCount(report.counts.releasesMoved)}
        </dd>
        <dt>Tracks merged / added / moved</dt>
        <dd>
          {formatCount(report.counts.tracksMerged)} /{" "}
          {formatCount(report.counts.tracksAppended)} /{" "}
          {formatCount(report.counts.tracksMoved)}
        </dd>
        <dt>Credits rewritten</dt>
        <dd>
          {formatCount(report.counts.trackCreditsRewritten)} Track ·{" "}
          {formatCount(report.counts.releaseCreditsMoved)} Release
        </dd>
        <dt>Aliases / external IDs</dt>
        <dd>
          {formatCount(report.counts.aliasesMoved)} /{" "}
          {formatCount(report.counts.externalIdsMoved)}
        </dd>
        <dt>Listener state</dt>
        <dd>
          {formatCount(report.counts.favoritesMoved)} favorites ·{" "}
          {formatCount(report.counts.ratingsMoved)} ratings ·{" "}
          {formatCount(report.counts.dislikesMoved)} dislikes ·{" "}
          {formatCount(report.counts.pinsMoved)} pins
        </dd>
        <dt>Relationships moved / deduplicated</dt>
        <dd>
          {formatCount(report.counts.relationshipsMoved)} /{" "}
          {formatCount(report.counts.relationshipsDeduplicated)}
        </dd>
        <dt>Artwork moved</dt>
        <dd>{formatCount(report.counts.artworkMoved)}</dd>
      </dl>
      <div className="table-scroll">
        <table>
          <caption>Saved Release mapping</caption>
          <thead>
            <tr>
              <th scope="col">Source Release</th>
              <th scope="col">Mode</th>
              <th scope="col">Target Release</th>
              <th scope="col" className="numeric">
                Tracks moved
              </th>
              <th scope="col" className="numeric">
                Merged
              </th>
              <th scope="col" className="numeric">
                Added
              </th>
            </tr>
          </thead>
          <tbody>
            {report.releaseMappings.map((mapping) => (
              <tr key={mapping.sourceReleaseId}>
                <th scope="row">{mapping.sourceTitle}</th>
                <td>
                  <StatusPill
                    tone={mapping.mode === "merge" ? "info" : "neutral"}
                    label={humanizeToken(mapping.mode)}
                  />
                </td>
                <td>{mapping.targetTitle ?? "Moved under target Artist"}</td>
                <td className="numeric">{mapping.tracksMoved}</td>
                <td className="numeric">{mapping.tracksMerged}</td>
                <td className="numeric">{mapping.tracksAppended}</td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
    </div>
  );
}

export function ArtistMergeHistoryPage() {
  usePageTitle("Artist merges");
  const [selected, setSelected] = useState<string | null>(null);
  const history = useApiResource(
    (signal) => listArtistMerges(50, null, signal),
    "artist-merge-history",
  );
  const detail = useApiResource(
    (signal) => getArtistMerge(selected ?? "", signal),
    `artist-merge:${selected ?? "none"}`,
    { enabled: Boolean(selected) },
  );
  return (
    <>
      <PageHeader
        title="Artist merges"
        description="One-way audited Artist merges. The source Artist and absorbed source Releases are deleted; each report preserves the Release mapping and counts."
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
            emptyTitle="No Artist merges"
            emptyBody="No one-way Artist merge has been recorded."
            loadingLabel="Loading Artist merges"
            forbiddenCapability="admin_catalog"
            stale={history.stale}
            updatedAt={history.updatedAt}
          >
            <DataTable
              rows={history.data?.items ?? []}
              columns={COLUMNS}
              rowKey={(report) => report.id}
              caption="Saved Artist merge reports"
              selectedKey={selected}
              onSelect={(report) => setSelected(report.id)}
              minWidth={900}
            />
          </AsyncBoundary>
        </Panel>
        <Panel title="Saved mapping" className="inspector">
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
              Select a saved merge to inspect the Release mapping, Track consolidation
              and transferred state.
            </EmptyState>
          )}
        </Panel>
      </div>
    </>
  );
}
