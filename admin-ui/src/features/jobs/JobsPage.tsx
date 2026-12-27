import { useState } from "react";
import { NavLink, useNavigate } from "react-router";
import { Select, TextInput } from "@mantine/core";
import { IconActivity, IconRefresh, IconUpload } from "@tabler/icons-react";
import { getJob, getReportJobs, listJobs, type JobFilters } from "../../api/endpoints";
import type { JobInventoryItem, JobSnapshot } from "../../api/types";
import { useApiResource } from "../../shared/useApiResource";
import { useListNavigation } from "../../shared/useListNavigation";
import { usePageTitle } from "../../shared/usePageTitle";
import {
  formatDateTime,
  formatTime,
  humanizeToken,
  utcTitle,
  jobKindLabel,
} from "../../shared/format";
import {
  PageHeader,
  Panel,
  StatusPill,
  ProgressBar,
  KeyValueList,
  Notice,
} from "../../design-system/layout";
import { AsyncBoundary, EmptyState } from "../../design-system/AsyncBoundary";
import { DataTable, type Column } from "../../design-system/DataTable";
import { CursorFooter } from "../../design-system/Pagination";
import { Button, LinkButton } from "../../design-system/Button";
import { MetricGrid, type Metric } from "../../design-system/MetricGrid";
import { JOB_KINDS, jobStatus } from "../../shared/status";
import { useLiveJob } from "./useLiveJob";

const UUID = /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i;

function connectionLabel(connection: string): string {
  switch (connection) {
    case "live":
      return "Live progress";
    case "connecting":
      return "Connecting to progress stream";
    case "disconnected":
      return "Progress stream disconnected";
    default:
      return "Live progress inactive";
  }
}

function JobInspector({
  job,
  snapshot,
  connection,
  reload,
}: {
  job: JobInventoryItem | null;
  snapshot: JobSnapshot | null;
  connection: string;
  reload: () => void;
}) {
  const live = useLiveJob(job?.id ?? null);
  const effective = live.snapshot ?? snapshot;
  if (!job) {
    return (
      <Panel title="Job inspector" className="inspector">
        <div className="inspector-empty">
          Select a job to inspect its server-reported progress and eligible controls.
          Live progress opens only for the selected job.
        </div>
      </Panel>
    );
  }
  const status = jobStatus(job.state, effective?.cancelRequested ?? false);
  return (
    <Panel
      title="Job inspector"
      className="inspector"
      actions={
        <LinkButton to={`/operations/jobs/${job.id}`} variant="ghost">
          Open
        </LinkButton>
      }
    >
      <div className="detail-hero">
        <div>
          <h2>{humanizeToken(job.kind)} job</h2>
          <div className="hero-meta">
            <span className="mono">{job.id}</span>
            <StatusPill
              tone={status.tone}
              label={status.label}
              tooltip={status.tooltip}
            />
          </div>
        </div>
      </div>
      <KeyValueList
        items={[
          { term: "State", value: effective?.state ?? job.state },
          { term: "Stage", value: effective?.stage ?? "—" },
          {
            term: "Progress",
            value: (
              <ProgressBar
                percent={effective?.percent ?? job.percent}
                label={`${job.kind} progress`}
              />
            ),
          },
          { term: "Attempts", value: `${job.attempts} / ${job.maxAttempts}` },
          { term: "Cancel eligible", value: job.cancelEligible ? "Yes" : "No" },
          { term: "Retry eligible", value: job.retryEligible ? "Yes" : "No" },
          { term: "Created", value: formatDateTime(job.createdAtMs) },
          { term: "Started", value: formatDateTime(job.startedAtMs) },
          { term: "Failure class", value: job.failureClass ?? "—" },
          { term: "Failure summary", value: job.failureSummary ?? "—" },
          {
            term: "Correlation id",
            value: job.correlationId ? (
              <span className="mono-block">{job.correlationId}</span>
            ) : (
              "—"
            ),
          },
        ]}
      />
      <div className="inspector-actions">
        <LinkButton to={`/operations/jobs/${job.id}?action=cancel`}>Cancel</LinkButton>
        <LinkButton to={`/operations/jobs/${job.id}?action=retry`}>Retry</LinkButton>
        <Button onClick={reload} icon={<IconRefresh size={14} />}>
          Re-read
        </Button>
      </div>
      <p className="muted-block">
        {connectionLabel(live.connection === "idle" ? connection : live.connection)}. A
        cancellation request is not a terminal cancellation until the server reports it.
      </p>
    </Panel>
  );
}

const COLUMNS: ReadonlyArray<Column<JobInventoryItem>> = [
  {
    key: "id",
    header: "Job",
    render: (job) => (
      <NavLink to={`/operations/jobs/${job.id}`} className="id-cell">
        {job.id.slice(0, 8)}
      </NavLink>
    ),
  },
  {
    key: "kind",
    header: "Kind",
    render: (job) => <span className="row-strong">{humanizeToken(job.kind)}</span>,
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
  { key: "stage", header: "Stage", render: (job) => job.stage ?? "—" },
  {
    key: "progress",
    header: "Progress",
    render: (job) => (
      <ProgressBar percent={job.percent} label={`${job.kind} progress`} />
    ),
  },
  {
    key: "attempts",
    header: "Attempts",
    numeric: true,
    render: (job) => `${job.attempts}/${job.maxAttempts}`,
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
  {
    key: "flags",
    header: "Controls",
    render: (job) => (
      <span className="button-row" style={{ gap: 4 }}>
        {job.cancelEligible ? <span className="status info">Cancel</span> : null}
        {job.retryEligible ? <span className="status warning">Retry</span> : null}
      </span>
    ),
  },
];

export function JobsPage() {
  usePageTitle("Ingest Operations · Jobs");
  const navigate = useNavigate();
  const navigation = useListNavigation();
  const report = useApiResource(
    (signal) => getReportJobs(signal),
    "jobs-report-summary",
  );
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [scheduleInput, setScheduleInput] = useState(
    navigation.params.get("schedule") ?? "",
  );
  const [volumeInput, setVolumeInput] = useState(navigation.params.get("volume") ?? "");

  const state = navigation.params.get("state") ?? "";
  const kind = navigation.params.get("kind") ?? "";
  const active = navigation.params.get("active") === "true";
  const schedule = navigation.params.get("schedule") ?? undefined;
  const volume = navigation.params.get("volume") ?? undefined;

  const filters: JobFilters = {
    ...(state ? { state } : {}),
    ...(kind ? { kind } : {}),
    ...(active ? { active: true } : {}),
    ...(schedule ? { schedule } : {}),
    ...(volume ? { volume } : {}),
  };
  const jobs = useApiResource(
    (signal) => listJobs(navigation.limit, navigation.cursor, filters, signal),
    `jobs:${navigation.limit}:${navigation.cursor ?? ""}:${state}:${kind}:${active}:${schedule ?? ""}:${volume ?? ""}`,
    { keepPreviousData: true },
  );
  const selected =
    (jobs.data?.items ?? []).find((job) => job.id === selectedId) ?? null;
  const snapshot = useApiResource(
    (signal) => getJob(selectedId ?? "", signal),
    `job-snapshot:${selectedId ?? "none"}`,
    { enabled: Boolean(selectedId) },
  );

  const metrics: Metric[] = [
    {
      label: "Queued",
      value: report.data ? `${report.data.byState["queued"] ?? 0}` : "—",
      note: "Server count",
      unknown: !report.data,
      tone: "info",
      icon: <IconUpload size={22} />,
    },
    {
      label: "Running",
      value: report.data ? `${report.data.byState["running"] ?? 0}` : "—",
      note: "Server count",
      unknown: !report.data,
      tone: "info",
      icon: <IconActivity size={22} />,
    },
    {
      label: "Failed",
      value: report.data ? `${report.data.failed}` : "—",
      note: "Server count",
      unknown: !report.data,
      tone: "danger",
      icon: <IconActivity size={22} />,
    },
    {
      label: "Retrying",
      value: report.data ? `${report.data.retrying}` : "—",
      note: "Server count",
      unknown: !report.data,
      tone: "warning",
      icon: <IconRefresh size={22} />,
    },
    {
      label: "Cancel requested",
      value: report.data ? `${report.data.cancelRequested}` : "—",
      note: "Server count",
      unknown: !report.data,
      icon: <IconActivity size={22} />,
    },
  ];

  return (
    <>
      <PageHeader
        title="Ingest Operations"
        description="Monitor the durable job queue, ingest activity and operational history. Filters are server parameters; text search covers only the loaded page."
        actions={
          <>
            <Button
              icon={<IconRefresh size={15} />}
              onClick={jobs.reload}
              pending={jobs.refreshing}
            >
              Refresh
            </Button>
            <LinkButton
              to="/ingest/new"
              variant="primary"
              icon={<IconUpload size={15} />}
            >
              Queue ingest
            </LinkButton>
            <LinkButton to="/operations/schedules">Schedules</LinkButton>
          </>
        }
      />
      <MetricGrid metrics={metrics} />
      <div className="toolbar">
        <div className="field" style={{ marginBottom: 0, minWidth: 150 }}>
          <label htmlFor="job-state">State</label>
          <Select
            id="job-state"
            value={state || null}
            placeholder="All states"
            clearable
            data={["queued", "running", "succeeded", "failed", "cancelled"].map(
              (value) => ({ value, label: humanizeToken(value) }),
            )}
            onChange={(value) => navigation.setFilter("state", value)}
          />
        </div>
        <div className="field" style={{ marginBottom: 0, minWidth: 150 }}>
          <label htmlFor="job-kind">Kind</label>
          <Select
            id="job-kind"
            value={kind || null}
            placeholder="All kinds"
            clearable
            data={JOB_KINDS.map((value) => ({ value, label: jobKindLabel(value) }))}
            onChange={(value) => navigation.setFilter("kind", value)}
          />
        </div>
        <label className="checkline" style={{ marginBottom: 6 }}>
          <input
            type="checkbox"
            checked={active}
            onChange={(event) =>
              navigation.setFilter("active", event.target.checked ? "true" : null)
            }
          />
          Active only
        </label>
        <div className="inline-fields" style={{ flex: 1 }}>
          <div className="field" style={{ marginBottom: 0 }}>
            <label htmlFor="job-schedule">Schedule id</label>
            <TextInput
              id="job-schedule"
              value={scheduleInput}
              onChange={(event) => setScheduleInput(event.currentTarget.value)}
              placeholder="UUID filter"
            />
          </div>
          <div className="field" style={{ marginBottom: 0 }}>
            <label htmlFor="job-volume">Volume id</label>
            <TextInput
              id="job-volume"
              value={volumeInput}
              onChange={(event) => setVolumeInput(event.currentTarget.value)}
              placeholder="UUID filter"
            />
          </div>
          <Button
            onClick={() => {
              navigation.setFilter(
                "schedule",
                UUID.test(scheduleInput) ? scheduleInput : null,
              );
              navigation.setFilter(
                "volume",
                UUID.test(volumeInput) ? volumeInput : null,
              );
            }}
          >
            Apply id filters
          </Button>
          <Button
            variant="ghost"
            onClick={() => {
              setScheduleInput("");
              setVolumeInput("");
              navigation.setFilter("state", null);
              navigation.setFilter("kind", null);
              navigation.setFilter("active", null);
              navigation.setFilter("schedule", null);
              navigation.setFilter("volume", null);
            }}
          >
            Reset filters
          </Button>
        </div>
      </div>

      <div className="split">
        <Panel title="Durable jobs" icon={<IconActivity size={17} />} flush>
          <AsyncBoundary
            status={jobs.status}
            error={jobs.error}
            data={jobs.data}
            onRetry={jobs.reload}
            isEmpty={(jobs.data?.items.length ?? 0) === 0 && jobs.status === "ready"}
            emptyTitle="No matching jobs"
            emptyBody="No jobs match the active filters."
            loadingLabel="Loading jobs"
            forbiddenCapability="admin_jobs"
            stale={jobs.stale}
            updatedAt={jobs.updatedAt}
          >
            <DataTable
              rows={jobs.data?.items ?? []}
              columns={COLUMNS}
              rowKey={(job) => job.id}
              caption="Jobs on this page"
              selectedKey={selectedId}
              onSelect={(job) => setSelectedId(job.id)}
              onOpen={(job) =>
                navigate(`/operations/jobs/${job.id}`, { state: { job } })
              }
              minWidth={940}
              empty={<EmptyState title="No matching jobs" />}
              footer={
                <CursorFooter
                  pageSize={navigation.limit}
                  onPageSize={navigation.setLimit}
                  hasPrevious={navigation.hasPrevious}
                  hasNext={Boolean(jobs.data?.nextCursor)}
                  onPrevious={navigation.previous}
                  onNext={() => {
                    const next = jobs.data?.nextCursor;
                    if (next) navigation.next(next);
                  }}
                  busy={jobs.refreshing}
                  shown={jobs.data?.items.length ?? 0}
                  coverage="Cursor page; no total is returned"
                />
              }
            />
          </AsyncBoundary>
        </Panel>
        <JobInspector
          job={selected}
          snapshot={snapshot.data}
          connection={
            snapshot.status === "ready" ? "snapshot loaded" : "snapshot unavailable"
          }
          reload={() => {
            jobs.reload();
            snapshot.reload();
          }}
        />
      </div>
      <Notice tone="info" title="SSE scope">
        Live progress is read only for the selected job. The UI closes the stream on
        selection change or unmount and falls back to a bounded GET poll when
        disconnected. The worker progress-update endpoint is not exposed as a human
        control.
      </Notice>
    </>
  );
}
