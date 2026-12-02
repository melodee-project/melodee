import { useState } from "react";
import { Link, useNavigate } from "react-router";
import {
  IconCalendar,
  IconPlayerPlay,
  IconPlus,
  IconRefresh,
} from "@tabler/icons-react";
import {
  listJobSchedules,
  runDueJobSchedules,
  updateJobSchedule,
} from "../../api/endpoints";
import type { JobSchedule } from "../../api/types";
import { useApiResource } from "../../shared/useApiResource";
import { useMutation } from "../../shared/useMutation";
import { useCapabilities } from "../capabilities/CapabilitiesProvider";
import { usePageTitle } from "../../shared/usePageTitle";
import { useToast } from "../../design-system/Toast";
import { PageHeader, Panel, StatusPill, Notice } from "../../design-system/layout";
import {
  AsyncBoundary,
  ForbiddenState,
  EmptyState,
} from "../../design-system/AsyncBoundary";
import { DataTable, type Column } from "../../design-system/DataTable";
import { Button, LinkButton } from "../../design-system/Button";
import { ConfirmDialog } from "../../design-system/ConfirmDialog";
import {
  formatDateTime,
  formatInterval,
  humanizeToken,
  utcTitle,
} from "../../shared/format";

const COLUMNS = (
  onToggle: (schedule: JobSchedule) => void,
): ReadonlyArray<Column<JobSchedule>> => [
  {
    key: "kind",
    header: "Job kind",
    render: (schedule) => (
      <Link to={`/operations/schedules/${schedule.id}`} className="row-strong">
        {humanizeToken(schedule.kind)}
      </Link>
    ),
  },
  {
    key: "interval",
    header: "Interval",
    render: (schedule) => formatInterval(schedule.intervalMs),
  },
  {
    key: "next",
    header: "Next due",
    render: (schedule) => (
      <span title={utcTitle(schedule.nextRunAtMs)}>
        {formatDateTime(schedule.nextRunAtMs)}
      </span>
    ),
  },
  {
    key: "enabled",
    header: "Enabled",
    render: (schedule) => (
      <StatusPill
        tone={schedule.enabled ? "success" : "neutral"}
        label={schedule.enabled ? "Enabled" : "Disabled"}
      />
    ),
  },
  {
    key: "overlap",
    header: "Overlap policy",
    render: (schedule) => humanizeToken(schedule.overlapPolicy),
  },
  {
    key: "payload",
    header: "Payload",
    render: (schedule) => (schedule.hasPayload ? "Attached" : "None"),
  },
  {
    key: "revision",
    header: "Revision",
    numeric: true,
    render: (schedule) => schedule.revision,
  },
  {
    key: "actions",
    header: <span className="visually-hidden">Actions</span>,
    render: (schedule) => (
      <span className="row-actions">
        <Button
          compact
          onClick={() => onToggle(schedule)}
          aria-label={`${schedule.enabled ? "Disable" : "Enable"} ${schedule.kind} schedule`}
        >
          {schedule.enabled ? "Disable" : "Enable"}
        </Button>
        <LinkButton
          to={`/operations/schedules/${schedule.id}?action=retire`}
          variant="danger"
        >
          Retire
        </LinkButton>
      </span>
    ),
  },
];

export function SchedulesPage() {
  usePageTitle("Job Schedules");
  const navigate = useNavigate();
  const capabilities = useCapabilities();
  const jobsDenied = capabilities.check("admin_jobs") === "denied";
  const schedules = useApiResource(
    (signal) => listJobSchedules(signal),
    "job-schedules",
  );
  const [toggleTarget, setToggleTarget] = useState<JobSchedule | null>(null);
  const [runDueOpen, setRunDueOpen] = useState(false);
  const toggleMutation = useMutation((schedule: JobSchedule) =>
    updateJobSchedule(schedule.id, !schedule.enabled, schedule.revision),
  );
  const runDueMutation = useMutation(() => runDueJobSchedules());
  const { notify } = useToast();

  return (
    <>
      <PageHeader
        title="Job Schedules"
        description="Inspect interval schedules, overlap policy and durable job creation. Retirement preserves occurrence and audit history."
        actions={
          <>
            <Button
              icon={<IconRefresh size={15} />}
              onClick={schedules.reload}
              pending={schedules.refreshing}
            >
              Refresh
            </Button>
            <Button
              icon={<IconPlayerPlay size={15} />}
              onClick={() => setRunDueOpen(true)}
              disabled={jobsDenied}
            >
              Run due
            </Button>
            <LinkButton
              to="/operations/schedules/new"
              variant="primary"
              icon={<IconPlus size={15} />}
            >
              New schedule
            </LinkButton>
          </>
        }
      />
      <Notice tone="info" icon={<IconCalendar size={16} />} title="Run-due scope">
        Running due schedules enqueues every eligible schedule (at most 100) whose next
        run has passed. It is not a per-schedule “run now” control. Overlap policy and
        occurrence identity are enforced by the server.
      </Notice>
      <Panel title="Schedules" icon={<IconCalendar size={17} />} flush>
        {jobsDenied ? (
          <div className="panel-body">
            <ForbiddenState capability="admin_jobs" retry={schedules.reload} />
          </div>
        ) : (
          <AsyncBoundary
            status={schedules.status}
            error={schedules.error}
            data={schedules.data}
            onRetry={schedules.reload}
            isEmpty={
              (schedules.data?.length ?? 0) === 0 && schedules.status === "ready"
            }
            emptyTitle="No schedules"
            emptyBody="The API returned no interval schedules."
            forbiddenCapability="admin_jobs"
            stale={schedules.stale}
            updatedAt={schedules.updatedAt}
          >
            <DataTable
              rows={schedules.data ?? []}
              columns={COLUMNS(setToggleTarget)}
              rowKey={(schedule) => schedule.id}
              caption="Interval job schedules"
              minWidth={980}
              empty={
                <EmptyState
                  title="No schedules"
                  actions={
                    <Button onClick={() => navigate("/operations/schedules/new")}>
                      Create schedule
                    </Button>
                  }
                />
              }
            />
          </AsyncBoundary>
        )}
      </Panel>

      <ConfirmDialog
        opened={toggleTarget !== null}
        title={
          toggleTarget?.enabled ? "Disable this schedule?" : "Enable this schedule?"
        }
        intro={
          toggleTarget?.enabled
            ? "A disabled schedule will not create new occurrences until it is enabled again."
            : "The server will consider this schedule for future due occurrences according to its interval and overlap policy."
        }
        entity={{
          label: "Schedule",
          value: toggleTarget?.id ?? "",
          detail: toggleTarget ? humanizeToken(toggleTarget.kind) : undefined,
        }}
        confirmLabel={toggleTarget?.enabled ? "Disable schedule" : "Enable schedule"}
        pending={toggleMutation.pending}
        error={toggleMutation.error}
        onCancel={() => {
          setToggleTarget(null);
          toggleMutation.reset();
        }}
        onConfirm={async () => {
          if (!toggleTarget) return;
          const result = await toggleMutation.run(toggleTarget);
          if (result) {
            notify({
              tone: "success",
              title: toggleTarget.enabled ? "Schedule disabled" : "Schedule enabled",
              message: `Revision ${result.revision}.`,
            });
            setToggleTarget(null);
            schedules.reload();
          }
        }}
        onResolveConflict={() => {
          schedules.reload();
          setToggleTarget(null);
        }}
      />

      <ConfirmDialog
        opened={runDueOpen}
        title="Run all due schedules"
        intro="This asks the server to enqueue one occurrence for every eligible due schedule, up to its bounded limit. It can create multiple jobs."
        consequence="Occurrence identity prevents duplicate enqueueing for the same instant. The response reports only the number newly enqueued."
        confirmLabel="Run due schedules"
        pending={runDueMutation.pending}
        error={runDueMutation.error}
        onCancel={() => {
          setRunDueOpen(false);
          runDueMutation.reset();
        }}
        onConfirm={async () => {
          const result = await runDueMutation.run();
          if (result) {
            notify({
              tone: "success",
              title: "Run-due request accepted",
              message: `${result.enqueued} job(s) newly enqueued.`,
            });
            setRunDueOpen(false);
            schedules.reload();
          }
        }}
      />
    </>
  );
}
