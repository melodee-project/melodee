import { useParams } from "react-router";
import { IconCamera, IconRefresh } from "@tabler/icons-react";
import { getReportSnapshot, listReportSnapshots } from "../../api/endpoints";
import { useApiResource } from "../../shared/useApiResource";
import { usePageTitle } from "../../shared/usePageTitle";
import { PageHeader, Panel, KeyValueList } from "../../design-system/layout";
import { AsyncBoundary } from "../../design-system/AsyncBoundary";
import { Button, LinkButton } from "../../design-system/Button";
import { JsonPreview } from "../../design-system/Disclosure";
import { formatDateTime, humanizeToken, parseTimestamp } from "../../shared/format";

export function ReportSnapshotDetailPage() {
  const { snapshotId = "" } = useParams();
  usePageTitle("Report snapshot");
  const snapshot = useApiResource(
    (signal) => getReportSnapshot(snapshotId, signal),
    `report-snapshot:${snapshotId}`,
  );
  const list = useApiResource(
    (signal) => listReportSnapshots(signal),
    "snapshot-detail-list",
  );
  const meta = list.data?.find((item) => item.id === snapshotId) ?? null;

  return (
    <>
      <PageHeader
        title="Report snapshot"
        eyebrow="Immutable report"
        description={<span className="mono">{snapshotId}</span>}
        actions={
          <>
            <Button
              icon={<IconRefresh size={15} />}
              onClick={snapshot.reload}
              pending={snapshot.refreshing}
            >
              Refresh
            </Button>
            <LinkButton to="/reports/snapshots">Back to Snapshots</LinkButton>
          </>
        }
      />
      <div className="split">
        <Panel title="Snapshot payload" icon={<IconCamera size={17} />}>
          <AsyncBoundary
            status={snapshot.status}
            error={snapshot.error}
            data={snapshot.data}
            onRetry={snapshot.reload}
            forbiddenCapability="admin_reports"
            loadingLabel="Loading snapshot"
          >
            {snapshot.data ? (
              <JsonPreview
                value={snapshot.data}
                title="Snapshot payload (bounded)"
                maxChars={40_000}
              />
            ) : null}
          </AsyncBoundary>
          <p className="muted-block">
            The payload is a generic object in the pinned contract. The UI displays a
            bounded JSON fallback rather than interpreting an unversioned dictionary as
            a known report shape.
          </p>
        </Panel>
        <div className="stack">
          <Panel title="Snapshot metadata" icon={<IconCamera size={17} />}>
            {meta ? (
              <KeyValueList
                items={[
                  { term: "Kind", value: humanizeToken(meta.kind) },
                  {
                    term: "Generated",
                    value: formatDateTime(parseTimestamp(meta.generatedAt)),
                  },
                  { term: "Dictionary version", value: meta.dictionaryVersion },
                  {
                    term: "Snapshot id",
                    value: <span className="mono-block">{meta.id}</span>,
                  },
                ]}
              />
            ) : (
              <p className="muted-block">
                Snapshot metadata was not returned by the list operation.
              </p>
            )}
          </Panel>
          <Panel title="Immutability">
            <p className="muted-block">
              A captured snapshot is point-in-time data. It is not refreshed when the
              live report changes, and no delete or edit control is offered.
            </p>
          </Panel>
        </div>
      </div>
    </>
  );
}
