import { getReportStorage } from "../../api/endpoints";
import { useApiResource } from "../../shared/useApiResource";
import { usePageTitle } from "../../shared/usePageTitle";
import { formatBytes } from "../../shared/format";
import { PageHeader, Panel, KeyValueList } from "../../design-system/layout";
import { AsyncBoundary } from "../../design-system/AsyncBoundary";
import {
  CountMapTable,
  ReportExportButtons,
  ReportMeta,
  ReportRefresh,
} from "./ReportShared";

export function ReportStoragePage() {
  usePageTitle("Reports · Storage");
  const report = useApiResource((signal) => getReportStorage(signal), "report-storage");
  const data = report.data;

  return (
    <>
      <PageHeader
        title="Reports · Storage"
        description="Lifecycle counts and physical byte accounting. Available bytes describe asset availability, not free disk capacity."
        actions={
          <>
            <ReportRefresh onRefresh={report.reload} pending={report.refreshing} />
            <ReportExportButtons kind="storage" json={data} disabled={!data} />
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
        loadingLabel="Loading storage report"
      >
        {data ? (
          <div className="stack">
            <div className="grid2">
              <Panel title="Byte accounting">
                <KeyValueList
                  items={[
                    {
                      term: "Available bytes",
                      value: <strong>{formatBytes(data.availableBytes)}</strong>,
                    },
                    {
                      term: "Retired location bytes",
                      value: formatBytes(data.retiredLocationBytes),
                    },
                    { term: "Volume groups", value: Object.keys(data.volumes).length },
                    {
                      term: "Lifecycle groups",
                      value: Object.keys(data.assetsByLifecycle).length,
                    },
                    {
                      term: "Location state groups",
                      value: Object.keys(data.locationsByState).length,
                    },
                  ]}
                />
                <p className="muted-block">
                  “Available bytes” is not the filesystem's free space and is not a
                  capacity utilization percentage. Group keys are dynamic and shown
                  exactly as returned.
                </p>
              </Panel>
              <Panel title="Coverage and generation">
                <ReportMeta
                  generatedAt={data.generatedAt}
                  dictionaryVersion={data.dictionaryVersion}
                />
                <p className="muted-block" style={{ marginTop: 10 }}>
                  The storage report reports lifecycle and location facts. It is not a
                  live mount probe.
                </p>
              </Panel>
            </div>
            <div className="grid3">
              <Panel title="Volumes by status" flush>
                <CountMapTable
                  title="Volumes"
                  values={data.volumes}
                  caption="Storage volumes grouped by returned status"
                  unit="volumes"
                />
              </Panel>
              <Panel title="Assets by lifecycle" flush>
                <CountMapTable
                  title="Assets"
                  values={data.assetsByLifecycle}
                  caption="Media assets grouped by lifecycle"
                  unit="assets"
                />
              </Panel>
              <Panel title="Locations by state" flush>
                <CountMapTable
                  title="Locations"
                  values={data.locationsByState}
                  caption="Asset locations grouped by state"
                  unit="locations"
                />
              </Panel>
            </div>
          </div>
        ) : null}
      </AsyncBoundary>
    </>
  );
}
