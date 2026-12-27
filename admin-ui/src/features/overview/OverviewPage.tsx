import { useCallback, useState, type ReactNode } from "react";
import { NavLink } from "react-router";
import {
  IconActivity,
  IconAlertTriangle,
  IconChartBar,
  IconDatabase,
  IconDisc,
  IconFileText,
  IconMusic,
  IconRefresh,
  IconServer,
  IconUpload,
} from "@tabler/icons-react";
import {
  getHealth,
  getReportCatalog,
  getReportIngestion,
  getReportJobs,
  getReportQuality,
  getReportStorage,
  listJobs,
  listNotificationDeliveries,
  listProviderCircuits,
} from "../../api/endpoints";
import { useSession } from "../session/SessionProvider";
import { useCapabilities } from "../capabilities/CapabilitiesProvider";
import { useApiResource, type ResourceStatus } from "../../shared/useApiResource";
import { Button, LinkButton } from "../../design-system/Button";
import {
  PageHeader,
  Panel,
  KeyValueList,
  StatusPill,
  Notice,
  ProgressBar,
} from "../../design-system/layout";
import {
  AsyncBoundary,
  ForbiddenState,
  EmptyState,
} from "../../design-system/AsyncBoundary";
import { MetricGrid, type Metric } from "../../design-system/MetricGrid";
import { DataTable, type Column } from "../../design-system/DataTable";
import { LineChart } from "../../design-system/Charts";
import {
  formatBytes,
  formatCount,
  formatDateTime,
  formatTime,
  formatUptime,
  humanizeToken,
  parseTimestamp,
  utcTitle,
} from "../../shared/format";
import { jobStatus, deliveryStatus, circuitStatus } from "../../shared/status";
import type {
  JobInventoryItem,
  NotificationDelivery,
  ProviderCircuit,
} from "../../api/types";
import { usePageTitle } from "../../shared/usePageTitle";
import { useAutoRefresh } from "../../shared/useAutoRefresh";
import { DASHBOARD_REFRESH_SECONDS } from "../../shared/runtime-config";

const JOB_COLUMNS: ReadonlyArray<Column<JobInventoryItem>> = [
  {
    key: "id",
    header: "Job",
    render: (job) => (
      <NavLink to={`/operations/jobs/${job.id}`} className="id-cell">
        {job.id.slice(0, 8)}
      </NavLink>
    ),
    width: "110px",
  },
  {
    key: "kind",
    header: "Kind",
    render: (job) => <span className="row-strong">{humanizeToken(job.kind)}</span>,
  },
  { key: "stage", header: "Stage", render: (job) => job.stage ?? "—" },
  {
    key: "progress",
    header: "Progress",
    render: (job) => (
      <ProgressBar
        percent={job.percent}
        label={`${humanizeToken(job.kind)} progress`}
      />
    ),
  },
  {
    key: "state",
    header: "State",
    render: (job) => {
      const status = jobStatus(job.state);
      return (
        <StatusPill tone={status.tone} label={status.label} tooltip={status.tooltip} />
      );
    },
  },
  {
    key: "started",
    header: "Started",
    render: (job) => (
      <span title={utcTitle(job.startedAtMs ?? job.createdAtMs)}>
        {formatTime(job.startedAtMs ?? job.createdAtMs)}
      </span>
    ),
  },
];

function PanelState({
  status,
  error,
  data,
  onRetry,
  children,
  isEmpty,
  emptyTitle,
  emptyBody,
  forbidden,
}: {
  status: ResourceStatus;
  error: ReturnType<typeof useApiResource>["error"];
  data: unknown;
  onRetry: () => void;
  children: ReactNode;
  isEmpty?: boolean;
  emptyTitle?: string;
  emptyBody?: ReactNode;
  forbidden?: string;
}) {
  if (status === "forbidden") {
    return (
      <div className="panel-body">
        <ForbiddenState capability={forbidden} retry={onRetry}>
          The server denied this widget. Other permitted widgets remain available.
        </ForbiddenState>
      </div>
    );
  }
  return (
    <AsyncBoundary
      status={status}
      error={error}
      data={data}
      onRetry={onRetry}
      isEmpty={isEmpty}
      emptyTitle={emptyTitle}
      emptyBody={emptyBody}
      forbiddenCapability={forbidden}
    >
      {children}
    </AsyncBoundary>
  );
}

export function OverviewPage() {
  usePageTitle("Dashboard Overview");
  const session = useSession();
  const capabilities = useCapabilities();
  const [now, setNow] = useState(() => Date.now());
  const [refreshedAt, setRefreshedAt] = useState<number | null>(null);

  const health = useApiResource((signal) => getHealth(signal), "overview-health");
  const catalog = useApiResource(
    (signal) => getReportCatalog(signal),
    "overview-catalog",
  );
  const jobsReport = useApiResource(
    (signal) => getReportJobs(signal),
    "overview-jobs-report",
  );
  const storage = useApiResource(
    (signal) => getReportStorage(signal),
    "overview-storage",
  );
  const quality = useApiResource(
    (signal) => getReportQuality(signal),
    "overview-quality",
  );
  const ingestion = useApiResource(
    (signal) =>
      getReportIngestion(
        {
          fromMillis: now - 7 * 24 * 60 * 60 * 1000,
          toMillis: now,
          timezone: Intl.DateTimeFormat().resolvedOptions().timeZone || "UTC",
        },
        signal,
      ),
    "overview-ingestion",
  );
  const jobs = useApiResource(
    (signal) => listJobs(6, null, { active: true }, signal),
    "overview-active-jobs",
  );
  const failedJobs = useApiResource(
    (signal) => listJobs(6, null, { state: "failed" }, signal),
    "overview-failed-jobs",
  );
  const deliveries = useApiResource(
    (signal) => listNotificationDeliveries(6, signal),
    "overview-deliveries",
  );
  const circuits = useApiResource(
    (signal) => listProviderCircuits(signal),
    "overview-circuits",
  );

  const latestUpdated =
    Math.max(
      0,
      ...[
        health,
        catalog,
        jobsReport,
        storage,
        quality,
        ingestion,
        jobs,
        failedJobs,
        deliveries,
        circuits,
      ].map((resource) => resource.updatedAt ?? 0),
    ) || null;

  const reloadAll = useCallback(() => {
    setNow(Date.now());
    health.reload();
    catalog.reload();
    jobsReport.reload();
    storage.reload();
    quality.reload();
    ingestion.reload();
    jobs.reload();
    failedJobs.reload();
    deliveries.reload();
    circuits.reload();
    setRefreshedAt(Date.now());
  }, [
    health,
    catalog,
    jobsReport,
    storage,
    quality,
    ingestion,
    jobs,
    failedJobs,
    deliveries,
    circuits,
  ]);

  const anyRefreshing = [
    health,
    catalog,
    jobsReport,
    storage,
    quality,
    ingestion,
    jobs,
    failedJobs,
    deliveries,
    circuits,
  ].some((resource) => resource.refreshing);

  useAutoRefresh({
    intervalSeconds: DASHBOARD_REFRESH_SECONDS,
    onRefresh: reloadAll,
    paused: anyRefreshing,
  });

  const autoRefreshLabel =
    DASHBOARD_REFRESH_SECONDS > 0
      ? `Auto-refresh ${DASHBOARD_REFRESH_SECONDS}s`
      : "Auto-refresh off";

  const reportsDenied =
    catalog.status === "forbidden" &&
    jobsReport.status === "forbidden" &&
    storage.status === "forbidden" &&
    quality.status === "forbidden";

  const activeJobs = jobsReport.data
    ? (jobsReport.data.byState["running"] ?? 0) +
      (jobsReport.data.byState["queued"] ?? 0)
    : null;

  const metrics: Metric[] = [
    {
      label: "Tracks",
      value: catalog.data ? formatCount(catalog.data.tracks) : "—",
      note: "Canonical Track identities",
      unknown: !catalog.data,
      icon: <IconMusic size={22} />,
      to: "/library/tracks",
      tone: "success",
    },
    {
      label: "Releases",
      value: catalog.data ? formatCount(catalog.data.releases) : "—",
      note: "Physical + virtual",
      unknown: !catalog.data,
      icon: <IconDisc size={22} />,
      to: "/library/releases",
    },
    {
      label: "Open reviews",
      value: quality.data ? formatCount(quality.data.openReviews) : "—",
      note: quality.data ? "Reported open review cases" : "Not available",
      unknown: !quality.data,
      tone: "danger",
      icon: <IconAlertTriangle size={22} />,
      to: "/corrections/reviews",
    },
    {
      label: "Active jobs",
      value: activeJobs !== null ? formatCount(activeJobs) : "—",
      note: jobsReport.data
        ? `${formatCount(jobsReport.data.byState["running"] ?? 0)} running · ${formatCount(jobsReport.data.byState["queued"] ?? 0)} queued`
        : "Not available",
      unknown: activeJobs === null,
      tone: "info",
      icon: <IconUpload size={22} />,
      to: "/operations/jobs?active=true",
    },
    {
      label: "Available bytes",
      value: storage.data ? formatBytes(storage.data.availableBytes) : "—",
      note: "Asset availability; not free disk capacity",
      unknown: !storage.data,
      icon: <IconDatabase size={22} />,
      to: "/reports/storage",
    },
    {
      label: "API health",
      value: health.data
        ? health.data.status === "ok"
          ? "Healthy"
          : health.data.status
        : "—",
      note: health.data ? "Liveness only" : "Not checked",
      unknown: !health.data,
      tone: health.data ? "success" : "neutral",
      icon: <IconActivity size={22} />,
      to: "/system/status",
    },
  ];

  const ingestionSeries =
    ingestion.data?.days.map((day) => ({
      label: day.day.slice(5),
      value: day.metrics["ingestion.attempts"] ?? 0,
    })) ?? [];

  const alertItems: Array<{
    key: string;
    title: string;
    detail: string;
    tone: string;
    to: string;
    at: number | null;
  }> = [
    ...(failedJobs.data?.items ?? [])
      .filter((job) => job.state === "failed")
      .map((job) => ({
        key: `job-${job.id}`,
        title: `${humanizeToken(job.kind)} job failed`,
        detail: job.failureSummary ?? "Inspect the job failure summary",
        tone: "text-danger",
        to: `/operations/jobs/${job.id}`,
        at: job.completedAtMs ?? job.updatedAtMs ?? null,
      })),
    ...(deliveries.data ?? [])
      .filter((delivery) => delivery.state === "failed")
      .map((delivery) => ({
        key: `delivery-${delivery.id}`,
        title: "Notification delivery failed",
        detail: `${delivery.eventKind} · ${delivery.lastErrorClass ?? "failure class not reported"}`,
        tone: "text-warning",
        to: "/system/notifications",
        at: delivery.createdAtMs,
      })),
    ...(circuits.data ?? [])
      .filter(
        (circuit) =>
          (circuit.openedUntilMs ?? null) !== null &&
          (circuit.openedUntilMs ?? 0) > now,
      )
      .map((circuit) => ({
        key: `circuit-${circuit.host}`,
        title: "Provider circuit open",
        detail: `${circuit.host} · ${circuit.consecutiveFailures} consecutive failures`,
        tone: "text-warning",
        to: "/integrations/providers",
        at: circuit.openedUntilMs ?? null,
      })),
  ];

  return (
    <>
      <PageHeader
        title="Dashboard Overview"
        description="System health, ingest activity, and catalog status at a glance. Every value below is returned by the API; unavailable metrics are shown as unavailable."
        actions={
          <>
            <span className="stamp muted" title="Dashboard autorefresh interval">
              {autoRefreshLabel}
            </span>
            <span className="stamp muted">
              {refreshedAt
                ? `Updated ${formatTime(refreshedAt)}`
                : latestUpdated
                  ? `Loaded ${formatTime(latestUpdated)}`
                  : "Not yet loaded"}
            </span>
            <Button icon={<IconRefresh size={15} />} onClick={reloadAll}>
              Refresh
            </Button>
          </>
        }
      />

      {reportsDenied ? (
        <Notice
          tone="warning"
          icon={<IconAlertTriangle size={16} />}
          title="Reporting capability is not granted"
        >
          Catalog, jobs, storage and quality summaries require the{" "}
          <code>admin_reports</code> capability. Health and permitted widgets remain
          available.
        </Notice>
      ) : null}

      <MetricGrid metrics={metrics} />

      <div className="split">
        <div className="stack">
          <Panel
            title="Current jobs / ingest operations"
            icon={<IconUpload size={17} />}
            actions={
              <>
                <LinkButton to="/operations/jobs">View all jobs</LinkButton>
                <LinkButton to="/ingest/new" variant="primary">
                  New ingest
                </LinkButton>
              </>
            }
            flush
          >
            <PanelState
              status={jobs.status}
              error={jobs.error}
              data={jobs.data}
              onRetry={jobs.reload}
              forbidden="admin_jobs"
              isEmpty={jobs.data?.items.length === 0}
              emptyTitle="No active jobs"
              emptyBody="No queued or running job was returned. Completed history remains available in Jobs."
            >
              <DataTable
                rows={jobs.data?.items ?? []}
                columns={JOB_COLUMNS}
                rowKey={(job) => job.id}
                caption="Active durable jobs returned by the API"
                minWidth={760}
                empty={<EmptyState title="No active jobs" />}
              />
            </PanelState>
          </Panel>

          <div className="grid2">
            <Panel
              title="Ingestion activity"
              icon={<IconChartBar size={17} />}
              actions={<LinkButton to="/reports/ingestion">Report</LinkButton>}
            >
              <PanelState
                status={ingestion.status}
                error={ingestion.error}
                data={ingestion.data}
                onRetry={ingestion.reload}
                forbidden="admin_reports"
                isEmpty={ingestion.data?.days.length === 0}
                emptyTitle="No ingestion days returned"
                emptyBody="The report returned no day buckets for the requested range."
              >
                <LineChart
                  data={ingestionSeries}
                  unit="attempts"
                  ariaLabel="Ingestion attempts per reporting day"
                />
                <div className="chart-axis-note">
                  Range {ingestion.data?.fromDay ?? "—"} to{" "}
                  {ingestion.data?.toDay ?? "—"} · timezone{" "}
                  {ingestion.data?.timezone ?? "—"} · coverage{" "}
                  {ingestion.data?.coverage ?? "—"}.
                  {ingestion.data?.sourceWatermark
                    ? ` Source watermark ${formatDateTime(parseTimestamp(ingestion.data.sourceWatermark))}.`
                    : " No source watermark was returned."}
                </div>
              </PanelState>
            </Panel>

            <Panel
              title="Storage overview"
              icon={<IconDatabase size={17} />}
              actions={<LinkButton to="/storage/volumes">Storage</LinkButton>}
            >
              <PanelState
                status={storage.status}
                error={storage.error}
                data={storage.data}
                onRetry={storage.reload}
                forbidden="admin_reports"
              >
                {storage.data ? (
                  <div className="stack-sm">
                    <KeyValueList
                      items={[
                        {
                          term: "Available bytes",
                          value: (
                            <strong>{formatBytes(storage.data.availableBytes)}</strong>
                          ),
                        },
                        {
                          term: "Retired location bytes",
                          value: formatBytes(storage.data.retiredLocationBytes),
                        },
                        {
                          term: "Asset lifecycles",
                          value: Object.keys(storage.data.assetsByLifecycle).length,
                        },
                      ]}
                    />
                    <div className="section-title">Assets by lifecycle</div>
                    {Object.keys(storage.data.assetsByLifecycle).length === 0 ? (
                      <p className="muted-block">No lifecycle groups were returned.</p>
                    ) : (
                      <div className="stack-sm">
                        {Object.entries(storage.data.assetsByLifecycle)
                          .sort(([a], [b]) => a.localeCompare(b))
                          .map(([state, count]) => (
                            <div key={state} className="row-between">
                              <span>{humanizeToken(state)}</span>
                              <strong className="num">{formatCount(count)}</strong>
                            </div>
                          ))}
                      </div>
                    )}
                    <p className="muted-block">
                      Available bytes describe verified asset availability, not free
                      disk capacity.
                    </p>
                  </div>
                ) : null}
              </PanelState>
            </Panel>
          </div>
        </div>

        <div className="stack">
          <Panel
            title="Current alerts"
            icon={<IconAlertTriangle size={17} />}
            actions={<LinkButton to="/system/notifications">Notifications</LinkButton>}
            flush
          >
            <PanelState
              status={
                failedJobs.status === "forbidden" &&
                deliveries.status === "forbidden" &&
                circuits.status === "forbidden"
                  ? "forbidden"
                  : "ready"
              }
              error={failedJobs.error ?? deliveries.error ?? circuits.error}
              data={true}
              onRetry={() => {
                failedJobs.reload();
                deliveries.reload();
                circuits.reload();
              }}
              forbidden="admin_jobs"
            >
              {alertItems.length === 0 ? (
                <div className="empty" style={{ padding: "28px 16px" }}>
                  <IconAlertTriangle size={22} aria-hidden="true" />
                  <p style={{ marginTop: 8 }}>
                    No current alert records were returned.
                  </p>
                </div>
              ) : (
                alertItems.map((item) => (
                  <div className="listrow" key={item.key}>
                    <span className={item.tone}>
                      <IconAlertTriangle size={17} />
                    </span>
                    <div className="grow">
                      <strong>{item.title}</strong>
                      <p>{item.detail}</p>
                    </div>
                    <div className="tail">
                      <NavLink to={item.to}>Inspect</NavLink>
                      <div>{formatTime(item.at)}</div>
                    </div>
                  </div>
                ))
              )}
            </PanelState>
          </Panel>

          <Panel title="Quick actions" icon={<IconFileText size={17} />} flush>
            <NavLink className="listrow quick-row" to="/corrections/reviews">
              <span className="muted" aria-hidden="true">
                <IconFileText size={17} />
              </span>
              <div className="grow">
                <strong>Review open corrections</strong>
                <p>Resolve catalog decisions and quality issues</p>
              </div>
            </NavLink>
            <NavLink className="listrow quick-row" to="/ingest/inbound">
              <span className="muted" aria-hidden="true">
                <IconDatabase size={17} />
              </span>
              <div className="grow">
                <strong>Browse inbound</strong>
                <p>Choose a configured inbound volume</p>
              </div>
            </NavLink>
            <NavLink className="listrow quick-row" to="/system/status">
              <span className="muted" aria-hidden="true">
                <IconActivity size={17} />
              </span>
              <div className="grow">
                <strong>Check API capabilities</strong>
                <p>Read API and auth availability</p>
              </div>
            </NavLink>
          </Panel>

          <Panel
            title="Server status"
            icon={<IconServer size={17} />}
            actions={<LinkButton to="/system/status">System</LinkButton>}
          >
            <KeyValueList
              items={[
                {
                  term: "Liveness",
                  value: health.data ? (
                    <StatusPill
                      tone={health.data.status === "ok" ? "success" : "neutral"}
                      label={
                        health.data.status === "ok" ? "Healthy" : health.data.status
                      }
                      tooltip="Liveness only; this is not a readiness or audit signal"
                    />
                  ) : health.status === "forbidden" ? (
                    "Restricted"
                  ) : (
                    "Unavailable"
                  ),
                },
                {
                  term: "API contract",
                  value: session.capabilities?.apiVersion ?? "Unavailable",
                },
                {
                  term: "Server version",
                  value:
                    session.capabilities?.serverVersion ??
                    health.data?.version ??
                    "Unavailable",
                },
                {
                  term: "Last checked",
                  value: health.updatedAt
                    ? formatDateTime(health.updatedAt)
                    : "Not checked",
                },
                {
                  term: "Uptime",
                  value: health.data?.startedAtMillis
                    ? (formatUptime(health.data.startedAtMillis) ?? "Unavailable")
                    : "Unavailable",
                },
              ]}
            />
          </Panel>

          {deliveries.data && deliveries.data.length > 0 ? (
            <Panel
              title="Recent notification deliveries"
              icon={<IconAlertTriangle size={17} />}
              flush
            >
              <div className="stack-sm">
                {deliveries.data.slice(0, 4).map((delivery: NotificationDelivery) => {
                  const status = deliveryStatus(delivery.state);
                  return (
                    <div className="listrow" key={delivery.id}>
                      <div className="grow">
                        <strong>{humanizeToken(delivery.eventKind)}</strong>
                        <p>
                          {delivery.channel} · {delivery.occurrences} occurrence(s)
                        </p>
                      </div>
                      <StatusPill
                        tone={status.tone}
                        label={status.label}
                        tooltip={status.tooltip}
                      />
                    </div>
                  );
                })}
              </div>
            </Panel>
          ) : null}

          {circuits.data && circuits.data.length > 0 ? (
            <Panel title="Provider circuits" icon={<IconActivity size={17} />} flush>
              {circuits.data.map((circuit: ProviderCircuit) => {
                const status = circuitStatus(circuit.openedUntilMs ?? null, now);
                return (
                  <div className="listrow" key={circuit.host}>
                    <div className="grow">
                      <strong className="mono-block">{circuit.host}</strong>
                      <p>{circuit.consecutiveFailures} consecutive failure(s)</p>
                    </div>
                    <StatusPill
                      tone={status.tone}
                      label={status.label}
                      tooltip={status.tooltip}
                    />
                  </div>
                );
              })}
            </Panel>
          ) : null}

          <p className="subtle tiny">
            Session capabilities checked{" "}
            {capabilities.checkedAt
              ? formatDateTime(capabilities.checkedAt)
              : "not yet"}
            . Uptime is derived from the server-reported process start time; latency,
            storage utilization and activity are not inferred.
          </p>
        </div>
      </div>
    </>
  );
}
