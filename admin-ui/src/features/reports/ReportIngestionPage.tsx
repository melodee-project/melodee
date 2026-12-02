import { useMemo, useState } from "react";
import { Select, TextInput } from "@mantine/core";
import { IconCalendar, IconChartBar } from "@tabler/icons-react";
import { getReportIngestion } from "../../api/endpoints";
import type { ReportIngestion } from "../../api/types";
import { useApiResource } from "../../shared/useApiResource";
import { usePageTitle } from "../../shared/usePageTitle";
import {
  formatCount,
  formatDateTime,
  humanizeToken,
  parseTimestamp,
} from "../../shared/format";
import { PageHeader, Panel, Notice, StatusPill } from "../../design-system/layout";
import { AsyncBoundary } from "../../design-system/AsyncBoundary";
import { BarChart } from "../../design-system/Charts";
import { Button } from "../../design-system/Button";
import { ReportExportButtons, ReportMeta } from "./ReportShared";

function isoDay(offsetDays: number): string {
  const date = new Date();
  date.setUTCDate(date.getUTCDate() + offsetDays);
  return date.toISOString().slice(0, 10);
}

function dayMillis(day: string): number {
  return Date.parse(`${day}T00:00:00Z`);
}

function IngestionBody({ data, metric }: { data: ReportIngestion; metric: string }) {
  const series = data.days.map((day) => ({
    label: day.day.slice(5),
    value: day.metrics[metric] ?? 0,
  }));
  return (
    <>
      <BarChart
        data={series}
        unit={metric}
        ariaLabel={`${humanizeToken(metric)} per reporting day`}
      />
      <div className="chart-axis-note">
        Range {data.fromDay} to {data.toDay} · timezone {data.timezone} · coverage{" "}
        {data.coverage}. Days are server buckets; gaps are not converted to zero.
      </div>
      <div className="table-scroll" style={{ marginTop: 12 }}>
        <table>
          <caption>Daily ingestion values as returned</caption>
          <thead>
            <tr>
              <th scope="col">Day</th>
              <th scope="col">Coverage</th>
              <th scope="col" className="numeric">
                {humanizeToken(metric)}
              </th>
            </tr>
          </thead>
          <tbody>
            {data.days.map((day) => (
              <tr key={day.day}>
                <th scope="row">{day.day}</th>
                <td>
                  <StatusPill
                    tone={day.coverage === "complete" ? "success" : "warning"}
                    label={day.coverage}
                  />
                </td>
                <td className="numeric">{formatCount(day.metrics[metric] ?? 0)}</td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
      <div className="section-title">Range totals</div>
      <div className="table-scroll">
        <table>
          <caption>Ingestion metric totals across the returned range</caption>
          <thead>
            <tr>
              <th scope="col">Metric</th>
              <th scope="col" className="numeric">
                Total
              </th>
            </tr>
          </thead>
          <tbody>
            {Object.entries(data.totals)
              .sort(([a], [b]) => a.localeCompare(b))
              .map(([key, value]) => (
                <tr key={key}>
                  <th scope="row">{humanizeToken(key)}</th>
                  <td className="numeric">{formatCount(value)}</td>
                </tr>
              ))}
          </tbody>
        </table>
      </div>
    </>
  );
}

export function ReportIngestionPage() {
  usePageTitle("Reports · Ingestion");
  const [fromDay, setFromDay] = useState(() => isoDay(-6));
  const [toDay, setToDay] = useState(() => isoDay(0));
  const [timezone, setTimezone] = useState("UTC");
  const [applied, setApplied] = useState({
    fromDay: isoDay(-6),
    toDay: isoDay(0),
    timezone: "UTC",
  });
  const [rangeError, setRangeError] = useState<string | null>(null);
  const [metric, setMetric] = useState("ingestion.attempts");
  const zoneList = useMemo(() => {
    try {
      return Intl.supportedValuesOf("timeZone");
    } catch {
      return ["UTC", "America/Chicago", "Europe/London"];
    }
  }, []);

  const range = {
    fromMillis: dayMillis(applied.fromDay),
    toMillis: dayMillis(applied.toDay) + 24 * 60 * 60 * 1000 - 1,
    timezone: applied.timezone,
  };
  const report = useApiResource(
    (signal) => getReportIngestion(range, signal),
    `report-ingestion:${applied.fromDay}:${applied.toDay}:${applied.timezone}`,
  );
  const data = report.data;
  const metrics = data ? Object.keys(data.totals).sort() : [];

  return (
    <>
      <PageHeader
        title="Reports · Ingestion"
        description="Measure replay-safe ingestion outcomes by reporting day and coverage. The range and timezone are explicit and the returned day range is displayed."
        actions={
          <>
            <Button
              icon={<IconCalendar size={15} />}
              onClick={report.reload}
              pending={report.refreshing}
            >
              Refresh
            </Button>
            <ReportExportButtons
              kind="ingestion"
              range={range}
              json={data}
              disabled={!data}
            />
          </>
        }
      />
      <div className="toolbar">
        <div className="field" style={{ marginBottom: 0 }}>
          <label htmlFor="ingestion-from">From date</label>
          <input
            id="ingestion-from"
            type="date"
            value={fromDay}
            onChange={(event) => setFromDay(event.target.value)}
            style={{
              minHeight: 36,
              border: "1px solid var(--border-control)",
              borderRadius: 6,
              padding: "6px 8px",
              background: "var(--surface)",
              color: "var(--text)",
            }}
          />
        </div>
        <div className="field" style={{ marginBottom: 0 }}>
          <label htmlFor="ingestion-to">To date</label>
          <input
            id="ingestion-to"
            type="date"
            value={toDay}
            onChange={(event) => setToDay(event.target.value)}
            style={{
              minHeight: 36,
              border: "1px solid var(--border-control)",
              borderRadius: 6,
              padding: "6px 8px",
              background: "var(--surface)",
              color: "var(--text)",
            }}
          />
        </div>
        <div className="field" style={{ marginBottom: 0, minWidth: 220 }}>
          <label htmlFor="ingestion-timezone">IANA timezone</label>
          <TextInput
            id="ingestion-timezone"
            value={timezone}
            onChange={(event) => setTimezone(event.currentTarget.value)}
            list="iana-timezones"
          />
          <datalist id="iana-timezones">
            {zoneList.slice(0, 400).map((zone) => (
              <option key={zone} value={zone} />
            ))}
          </datalist>
        </div>
        <Button
          onClick={() => {
            try {
              new Intl.DateTimeFormat("en", { timeZone: timezone });
            } catch {
              setRangeError("Enter a valid IANA timezone name.");
              return;
            }
            if (!fromDay || !toDay || dayMillis(fromDay) > dayMillis(toDay)) {
              setRangeError("Choose a from date that is not after the to date.");
              return;
            }
            setRangeError(null);
            setApplied({ fromDay, toDay, timezone });
          }}
        >
          Apply range
        </Button>
        <span className="filter-count">
          Sent instants: {new Date(range.fromMillis).toISOString()} →{" "}
          {new Date(range.toMillis).toISOString()}
        </span>
      </div>
      {rangeError ? (
        <Notice tone="danger" title="Range rejected">
          {rangeError}
        </Notice>
      ) : null}
      <AsyncBoundary
        status={report.status}
        error={report.error}
        data={data}
        onRetry={report.reload}
        forbiddenCapability="admin_reports"
        stale={report.stale}
        updatedAt={report.updatedAt}
        isEmpty={(data?.days.length ?? 0) === 0 && report.status === "ready"}
        emptyTitle="No ingestion days"
        emptyBody="The report returned no day buckets. Coverage is reported as missing; a gap is not zero."
        loadingLabel="Loading ingestion report"
      >
        {data ? (
          <div className="stack">
            <div className="grid2">
              <Panel title="Coverage and watermark">
                <ReportMeta
                  coverage={data.coverage}
                  generatedAt={data.generatedAt}
                  dictionaryVersion={data.dictionaryVersion}
                  extra={[
                    {
                      term: "Returned range",
                      value: `${data.fromDay} → ${data.toDay}`,
                    },
                    { term: "Timezone", value: data.timezone },
                    {
                      term: "Source watermark",
                      value: data.sourceWatermark
                        ? formatDateTime(parseTimestamp(data.sourceWatermark))
                        : "Not returned",
                    },
                  ]}
                />
              </Panel>
              <Panel title="Chart metric" icon={<IconChartBar size={17} />}>
                <Select
                  label="Metric to chart"
                  data={metrics.map((key) => ({
                    value: key,
                    label: humanizeToken(key),
                  }))}
                  value={metric}
                  onChange={(value) => setMetric(value ?? "ingestion.attempts")}
                  allowDeselect={false}
                />
                <p className="muted-block">
                  The chart uses direct returned values. Zero values are scanned zeros;
                  missing days are absent, not interpolated.
                </p>
              </Panel>
            </div>
            <Panel title="Daily activity" icon={<IconChartBar size={17} />}>
              <IngestionBody data={data} metric={metric} />
            </Panel>
            <Notice tone="warning" title="Snapshot capture is disabled for this report">
              The pinned observable snapshot kinds are catalog, storage, quality, jobs
              and providers. Ingestion snapshot capture is not offered here rather than
              inventing a kind.
            </Notice>
          </div>
        ) : null}
      </AsyncBoundary>
    </>
  );
}
