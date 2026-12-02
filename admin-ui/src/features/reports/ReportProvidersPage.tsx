import { getReportProviders } from "../../api/endpoints";
import { useApiResource } from "../../shared/useApiResource";
import { usePageTitle } from "../../shared/usePageTitle";
import { formatCount } from "../../shared/format";
import {
  PageHeader,
  Panel,
  KeyValueList,
  StatusPill,
} from "../../design-system/layout";
import { AsyncBoundary } from "../../design-system/AsyncBoundary";
import { LinkButton } from "../../design-system/Button";
import {
  CountMapTable,
  ReportExportButtons,
  ReportMeta,
  ReportRefresh,
} from "./ReportShared";

export function ReportProvidersPage() {
  usePageTitle("Reports · Providers");
  const report = useApiResource(
    (signal) => getReportProviders(signal),
    "report-providers",
  );
  const data = report.data;

  return (
    <>
      <PageHeader
        title="Reports · Providers"
        description="Provider snapshot and cache health, budgets and circuit counts. No provider API key or arbitrary host is displayed."
        actions={
          <>
            <ReportRefresh onRefresh={report.reload} pending={report.refreshing} />
            <LinkButton to="/integrations/providers">Provider circuits</LinkButton>
            <ReportExportButtons kind="providers" json={data} disabled={!data} />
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
        loadingLabel="Loading provider report"
      >
        {data ? (
          <div className="stack">
            <div className="grid2">
              <Panel title="Cache and budget">
                <KeyValueList
                  items={[
                    { term: "Cache entries", value: formatCount(data.cacheEntries) },
                    {
                      term: "Negative cache entries",
                      value: formatCount(data.negativeCacheEntries),
                    },
                    {
                      term: "Expired cache entries",
                      value: formatCount(data.expiredCacheEntries),
                    },
                    { term: "Budget windows", value: formatCount(data.budgetWindows) },
                    { term: "Circuits", value: formatCount(data.circuits) },
                    {
                      term: "Open circuits",
                      value:
                        data.openCircuits > 0 ? (
                          <StatusPill
                            tone="danger"
                            label={formatCount(data.openCircuits)}
                          />
                        ) : (
                          <StatusPill tone="success" label="None open" />
                        ),
                    },
                  ]}
                />
              </Panel>
              <Panel title="Coverage and generation">
                <ReportMeta
                  generatedAt={data.generatedAt}
                  dictionaryVersion={data.dictionaryVersion}
                />
                <p className="muted-block">
                  Provider names are returned by the server. No example hostname or API
                  credential is invented or shown.
                </p>
              </Panel>
            </div>
            <div className="grid2">
              <Panel title="Snapshots by status" flush>
                <CountMapTable
                  title="Snapshots"
                  values={data.snapshotsByStatus}
                  caption="Provider snapshots grouped by status"
                  unit="snapshots"
                />
              </Panel>
              <Panel title="Snapshots by provider" flush>
                <CountMapTable
                  title="Snapshots"
                  values={data.snapshotsByProvider}
                  caption="Provider snapshots grouped by provider"
                  unit="snapshots"
                />
              </Panel>
            </div>
          </div>
        ) : null}
      </AsyncBoundary>
    </>
  );
}
