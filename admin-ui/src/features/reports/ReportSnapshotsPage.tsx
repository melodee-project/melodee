import { useState } from "react";
import { NavLink, useNavigate } from "react-router";
import { Select } from "@mantine/core";
import { IconCamera, IconRefresh } from "@tabler/icons-react";
import { captureReportSnapshot, listReportSnapshots } from "../../api/endpoints";
import type { ReportSnapshotMeta, SnapshotKind } from "../../api/types";
import { useApiResource } from "../../shared/useApiResource";
import { useMutation } from "../../shared/useMutation";
import { useCapabilities } from "../capabilities/CapabilitiesProvider";
import { usePageTitle } from "../../shared/usePageTitle";
import { useToast } from "../../design-system/Toast";
import { PageHeader, Panel, Notice, StatusPill } from "../../design-system/layout";
import {
  AsyncBoundary,
  ForbiddenState,
  MutationError,
  EmptyState,
} from "../../design-system/AsyncBoundary";
import { DataTable, type Column } from "../../design-system/DataTable";
import { Button } from "../../design-system/Button";
import { formatDateTime, humanizeToken, parseTimestamp } from "../../shared/format";

const KINDS: SnapshotKind[] = ["catalog", "storage", "quality", "jobs", "providers"];

const COLUMNS: ReadonlyArray<Column<ReportSnapshotMeta>> = [
  {
    key: "id",
    header: "Snapshot",
    render: (snapshot) => (
      <NavLink to={`/reports/snapshots/${snapshot.id}`} className="id-cell">
        {snapshot.id.slice(0, 8)}
      </NavLink>
    ),
  },
  {
    key: "kind",
    header: "Kind",
    render: (snapshot) => (
      <span className="row-strong">{humanizeToken(snapshot.kind)}</span>
    ),
  },
  {
    key: "generated",
    header: "Generated",
    render: (snapshot) => formatDateTime(parseTimestamp(snapshot.generatedAt)),
  },
  {
    key: "dictionary",
    header: "Dictionary",
    numeric: true,
    render: (snapshot) => snapshot.dictionaryVersion,
  },
  {
    key: "idfull",
    header: "Snapshot id",
    render: (snapshot) => <span className="id-cell">{snapshot.id}</span>,
  },
];

export function ReportSnapshotsPage() {
  usePageTitle("Reports · Snapshots");
  const navigate = useNavigate();
  const capabilities = useCapabilities();
  const reportsDenied = capabilities.check("admin_reports") === "denied";
  const snapshots = useApiResource(
    (signal) => listReportSnapshots(signal),
    "report-snapshots",
  );
  const [kind, setKind] = useState<SnapshotKind>("catalog");
  const capture = useMutation(() => captureReportSnapshot(kind));
  const { notify } = useToast();

  return (
    <>
      <PageHeader
        title="Reports · Snapshots"
        description="Capture and inspect immutable server-generated report snapshots. Only the supported kinds are offered; snapshots cannot be deleted or edited."
        actions={
          <Button
            icon={<IconRefresh size={15} />}
            onClick={snapshots.reload}
            pending={snapshots.refreshing}
          >
            Refresh
          </Button>
        }
      />
      <div className="toolbar">
        <div className="field" style={{ marginBottom: 0, minWidth: 220 }}>
          <label htmlFor="snapshot-kind">Snapshot kind</label>
          <Select
            id="snapshot-kind"
            data={KINDS.map((value) => ({ value, label: humanizeToken(value) }))}
            value={kind}
            onChange={(value) => setKind((value as SnapshotKind) ?? "catalog")}
            allowDeselect={false}
            disabled={reportsDenied}
          />
        </div>
        <Button
          variant="primary"
          icon={<IconCamera size={15} />}
          pending={capture.pending}
          disabled={reportsDenied}
          onClick={async () => {
            const result = await capture.run();
            if (result) {
              notify({
                tone: "success",
                title: "Snapshot captured",
                message: `Snapshot ${result.id}.`,
              });
              snapshots.reload();
              navigate(`/reports/snapshots/${result.id}`);
            }
          }}
        >
          Capture snapshot
        </Button>
        <span className="filter-count">
          Supported kinds: {KINDS.map(humanizeToken).join(" · ")}
        </span>
      </div>
      {capture.error ? (
        <MutationError error={capture.error} onReRead={snapshots.reload} />
      ) : null}
      <Notice tone="info" title="Immutable point-in-time data">
        A snapshot captures the server report at its generation instant. It is not a
        live report and cannot be used to invent historical trends between captures.
      </Notice>
      <Panel title="Snapshots" icon={<IconCamera size={17} />} flush>
        {reportsDenied ? (
          <div className="panel-body">
            <ForbiddenState capability="admin_reports" retry={snapshots.reload} />
          </div>
        ) : (
          <AsyncBoundary
            status={snapshots.status}
            error={snapshots.error}
            data={snapshots.data}
            onRetry={snapshots.reload}
            isEmpty={
              (snapshots.data?.length ?? 0) === 0 && snapshots.status === "ready"
            }
            emptyTitle="No snapshots"
            emptyBody="No report snapshot has been captured. Capture is available for the supported kinds."
            forbiddenCapability="admin_reports"
            stale={snapshots.stale}
            updatedAt={snapshots.updatedAt}
          >
            <DataTable
              rows={snapshots.data ?? []}
              columns={COLUMNS}
              rowKey={(snapshot) => snapshot.id}
              caption="Immutable report snapshots"
              minWidth={760}
              empty={<EmptyState title="No snapshots" />}
            />
          </AsyncBoundary>
        )}
      </Panel>
      <p className="subtle tiny">
        There is no delete, retention editor or storage cleanup operation for snapshots
        in the pinned contract. Snapshot payloads are generic objects and are rendered
        as returned.
      </p>
      <StatusPill tone="neutral" label="Point-in-time capture" />
    </>
  );
}
