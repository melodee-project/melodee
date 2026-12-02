import { getReportJobs } from "../../api/endpoints";
import { useApiResource } from "../../shared/useApiResource";
import { usePageTitle } from "../../shared/usePageTitle";
import { formatCount, formatInterval } from "../../shared/format";
import { PageHeader, Panel, KeyValueList } from "../../design-system/layout";
import { AsyncBoundary } from "../../design-system/AsyncBoundary";
import {
  CountMapTable,
  ReportExportButtons,
  ReportMeta,
  ReportRefresh,
} from "./ReportShared";

export function ReportJobsPage() {
  usePageTitle("Reports · Jobs");
  const report = useApiResource((signal) => getReportJobs(signal), "report-jobs");
  const data = report.data;

  return (
    <>
      <PageHeader
        title="Reports · Jobs"
        description="Durable job states, retrying work and recent attempt outcomes. Counts are exactly as returned; no latency percentile or success rate is inferred."
        actions={
          <>
            <ReportRefresh onRefresh={report.reload} pending={report.refreshing} />
            <ReportExportButtons kind="jobs" json={data} disabled={!data} />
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
        loadingLabel="Loading jobs report"
      >
        {data ? (
          <div className="stack">
            <div className="grid2">
              <Panel title="Job counters">
                <KeyValueList
                  items={[
                    { term: "Retrying", value: formatCount(data.retrying) },
                    { term: "Failed", value: formatCount(data.failed) },
                    {
                      term: "Cancellation requested",
                      value: formatCount(data.cancelRequested),
                    },
                    {
                      term: "Oldest queued age",
                      value:
                        data.oldestQueuedAgeMs === null
                          ? "Not available"
                          : formatInterval(data.oldestQueuedAgeMs),
                    },
                    {
                      term: "States reported",
                      value: Object.keys(data.byState).length,
                    },
                    { term: "Kinds reported", value: Object.keys(data.byKind).length },
                  ]}
                />
              </Panel>
              <Panel title="Coverage and generation">
                <ReportMeta
                  generatedAt={data.generatedAt}
                  dictionaryVersion={data.dictionaryVersion}
                />
                <p className="muted-block">
                  “Oldest queued age” is null when no queued job exists; it is not
                  displayed as zero. No success rate is computed without an exact
                  denominator in the response.
                </p>
              </Panel>
            </div>
            <div className="grid3">
              <Panel title="By state" flush>
                <CountMapTable
                  title="Jobs"
                  values={data.byState}
                  caption="Jobs by state"
                  unit="jobs"
                />
              </Panel>
              <Panel title="By kind" flush>
                <CountMapTable
                  title="Jobs"
                  values={data.byKind}
                  caption="Jobs by kind"
                  unit="jobs"
                />
              </Panel>
              <Panel title="Recent attempt outcomes" flush>
                <CountMapTable
                  title="Attempts"
                  values={data.recentAttemptOutcomes}
                  caption="Recent attempt outcomes"
                  unit="attempts"
                />
              </Panel>
            </div>
          </div>
        ) : null}
      </AsyncBoundary>
    </>
  );
}
