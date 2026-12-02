import { IconAlertTriangle } from "@tabler/icons-react";
import { getQualityCalibration, getReportQuality } from "../../api/endpoints";
import { useApiResource } from "../../shared/useApiResource";
import { usePageTitle } from "../../shared/usePageTitle";
import { formatCount, formatInterval } from "../../shared/format";
import {
  PageHeader,
  Panel,
  KeyValueList,
  Notice,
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

export function ReportQualityPage() {
  usePageTitle("Reports · Quality");
  const report = useApiResource((signal) => getReportQuality(signal), "report-quality");
  const calibration = useApiResource(
    (signal) => getQualityCalibration(signal),
    "report-quality-calibration",
  );
  const data = report.data;

  return (
    <>
      <PageHeader
        title="Reports · Quality / MQS"
        description="Review queue age, assessment coverage and reported outcomes. The server dictionary and coverage are shown exactly; no quality index is recalculated."
        actions={
          <>
            <ReportRefresh
              onRefresh={() => {
                report.reload();
                calibration.reload();
              }}
              pending={report.refreshing}
            />
            <ReportExportButtons kind="quality" json={data} disabled={!data} />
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
        loadingLabel="Loading quality report"
      >
        {data ? (
          <div className="stack">
            <div className="grid2">
              <Panel title="Review queue">
                <KeyValueList
                  items={[
                    { term: "Open reviews", value: formatCount(data.openReviews) },
                    {
                      term: "Oldest open age",
                      value:
                        data.oldestOpenReviewAgeMs === null
                          ? "Not available"
                          : formatInterval(data.oldestOpenReviewAgeMs),
                    },
                    {
                      term: "Assessment coverage",
                      value: (
                        <StatusPill
                          tone={
                            data.assessmentCoverage === "complete"
                              ? "success"
                              : "warning"
                          }
                          label={data.assessmentCoverage}
                        />
                      ),
                    },
                    {
                      term: "Reasons reported",
                      value: Object.keys(data.openReviewByReason).length,
                    },
                  ]}
                />
                <p className="muted-block">
                  Assessment coverage is the server-reported value. Missing or partial
                  coverage is not converted to zero outcomes.
                </p>
              </Panel>
              <Panel title="Coverage and generation">
                <ReportMeta
                  generatedAt={data.generatedAt}
                  dictionaryVersion={data.dictionaryVersion}
                />
              </Panel>
            </div>
            <div className="grid3">
              <Panel title="Reviews by state" flush>
                <CountMapTable
                  title="Reviews"
                  values={data.reviewByState}
                  caption="Review cases by state"
                  unit="reviews"
                />
              </Panel>
              <Panel title="Open reviews by reason" flush>
                <CountMapTable
                  title="Reviews"
                  values={data.openReviewByReason}
                  caption="Open review cases by reason"
                  unit="reviews"
                />
              </Panel>
              <Panel title="Attempt outcomes (24h)" flush>
                <CountMapTable
                  title="Attempts"
                  values={data.attemptOutcomes24h}
                  caption="Attempt outcomes in the last 24 hours"
                  unit="attempts"
                />
              </Panel>
              <Panel title="Effect outcomes" flush>
                <CountMapTable
                  title="Effects"
                  values={data.effectOutcomes}
                  caption="Committed effect outcomes"
                  unit="effects"
                />
              </Panel>
            </div>
            <Panel title="Reference calibration" icon={<IconAlertTriangle size={17} />}>
              <AsyncBoundary
                status={calibration.status}
                error={calibration.error}
                data={calibration.data}
                onRetry={calibration.reload}
                forbiddenCapability="admin_catalog"
              >
                {calibration.data ? (
                  <>
                    <KeyValueList
                      items={[
                        {
                          term: "Evidence scope",
                          value: calibration.data.evidenceScope,
                        },
                        {
                          term: "Policy revision",
                          value: calibration.data.policyRevision,
                        },
                        { term: "Cases", value: calibration.data.cases },
                        { term: "Passed", value: calibration.data.passed },
                        { term: "Failures", value: calibration.data.failures.length },
                        {
                          term: "Automatic upgrades",
                          value: calibration.data.automaticUpgrades,
                        },
                        {
                          term: "Automatic upgrade enabled",
                          value: calibration.data.automaticUpgradeEnabled
                            ? "Yes"
                            : "No",
                        },
                      ]}
                    />
                    {calibration.data.failures.length > 0 ? (
                      <Notice tone="danger" title="Calibration failures">
                        <ul style={{ margin: 0, paddingLeft: 18 }}>
                          {calibration.data.failures.map((failure) => (
                            <li key={failure}>{failure}</li>
                          ))}
                        </ul>
                      </Notice>
                    ) : null}
                    <p className="muted-block">
                      These are deterministic synthetic reference cases, not production
                      media calibration. Evidence scope is quoted exactly.
                    </p>
                  </>
                ) : null}
              </AsyncBoundary>
            </Panel>
            <LinkButton to="/library/tracks">Inspect a Track’s quality</LinkButton>
          </div>
        ) : null}
      </AsyncBoundary>
    </>
  );
}
