import { useState } from "react";
import { useNavigate, useParams, useSearchParams } from "react-router";
import { Select, TextInput } from "@mantine/core";
import { IconCalendar, IconCheck, IconTrash } from "@tabler/icons-react";
import {
  createJobSchedule,
  deleteJobSchedule,
  listJobSchedules,
  updateJobSchedule,
} from "../../api/endpoints";
import type { JobSchedule } from "../../api/types";
import { useApiResource } from "../../shared/useApiResource";
import { useMutation } from "../../shared/useMutation";
import { useCapabilities } from "../capabilities/CapabilitiesProvider";
import { usePageTitle } from "../../shared/usePageTitle";
import { useToast } from "../../design-system/Toast";
import {
  PageHeader,
  Panel,
  Notice,
  KeyValueList,
  StatusPill,
} from "../../design-system/layout";
import {
  AsyncBoundary,
  ForbiddenState,
  MutationError,
} from "../../design-system/AsyncBoundary";
import { Button, LinkButton } from "../../design-system/Button";
import { ConfirmDialog } from "../../design-system/ConfirmDialog";
import {
  formatDateTime,
  formatInterval,
  humanizeToken,
  jobKindLabel,
} from "../../shared/format";
import { JOB_KINDS, OVERLAP_POLICIES } from "../../shared/status";

const UNITS = [
  { value: "60000", label: "Minutes" },
  { value: "3600000", label: "Hours" },
  { value: "86400000", label: "Days" },
] as const;

function toLocalInput(ms: number): string {
  const date = new Date(ms);
  const pad = (value: number) => String(value).padStart(2, "0");
  return `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())}T${pad(date.getHours())}:${pad(date.getMinutes())}`;
}

function createMode() {
  return <CreateScheduleForm />;
}

function CreateScheduleForm() {
  const navigate = useNavigate();
  const capabilities = useCapabilities();
  const jobsDenied = capabilities.check("admin_jobs") === "denied";
  const [kind, setKind] = useState<string>("report");
  const [amount, setAmount] = useState(24);
  const [unit, setUnit] = useState<string>("3600000");
  const [nextRun, setNextRun] = useState(() => {
    const date = new Date(Date.now() + 3_600_000);
    date.setSeconds(0, 0);
    return toLocalInput(date.getTime());
  });
  const [overlap, setOverlap] = useState<string>("coalesce");
  const [payload, setPayload] = useState("");
  const [attempted, setAttempted] = useState(false);
  const mutation = useMutation(createJobSchedule);
  const { notify } = useToast();
  const nextRunMs = nextRun ? new Date(nextRun).getTime() : Number.NaN;
  const intervalMs = amount * Number(unit);
  const invalid =
    !kind ||
    !Number.isFinite(intervalMs) ||
    intervalMs <= 0 ||
    !Number.isFinite(nextRunMs);

  return (
    <>
      <PageHeader
        title="New schedule"
        description="Create an interval schedule. The server creates durable occurrences according to the overlap policy; running the schedule is not the same as a manual run-now."
        actions={<LinkButton to="/operations/schedules">Back to Schedules</LinkButton>}
      />
      {jobsDenied ? (
        <Notice tone="warning" title="Scheduling is restricted">
          The server reports that this account lacks admin_jobs.
        </Notice>
      ) : null}
      <div className="split">
        <Panel title="Schedule definition" icon={<IconCalendar size={17} />}>
          <div className="form-grid">
            <div className="field">
              <label htmlFor="schedule-kind">
                Job kind <span className="field-required">*</span>
              </label>
              <Select
                id="schedule-kind"
                data={JOB_KINDS.map((value) => ({
                  value,
                  label: humanizeToken(value),
                }))}
                value={kind}
                onChange={(value) => setKind(value ?? kind)}
                allowDeselect={false}
                disabled={jobsDenied}
              />
            </div>
            <div className="field">
              <label htmlFor="schedule-overlap">
                Overlap policy <span className="field-required">*</span>
              </label>
              <Select
                id="schedule-overlap"
                data={OVERLAP_POLICIES.map((value) => ({
                  value,
                  label: humanizeToken(value),
                }))}
                value={overlap}
                onChange={(value) => setOverlap(value ?? overlap)}
                allowDeselect={false}
                disabled={jobsDenied}
              />
              <small>coalesce, skip or queue, as published by the server.</small>
            </div>
            <div className="field">
              <label htmlFor="schedule-amount">
                Interval <span className="field-required">*</span>
              </label>
              <div className="inline-fields">
                <input
                  id="schedule-amount"
                  type="number"
                  min={1}
                  step={1}
                  value={amount}
                  onChange={(event) => setAmount(Number(event.target.value))}
                  style={{
                    minHeight: 36,
                    border: "1px solid var(--border-control)",
                    borderRadius: 6,
                    padding: "6px 8px",
                    background: "var(--surface)",
                    color: "var(--text)",
                  }}
                  disabled={jobsDenied}
                />
                <select
                  aria-label="Interval unit"
                  value={unit}
                  onChange={(event) => setUnit(event.target.value)}
                  style={{
                    minHeight: 36,
                    border: "1px solid var(--border-control)",
                    borderRadius: 6,
                    padding: "6px 8px",
                    background: "var(--surface)",
                    color: "var(--text)",
                  }}
                  disabled={jobsDenied}
                >
                  {UNITS.map((option) => (
                    <option key={option.value} value={option.value}>
                      {option.label}
                    </option>
                  ))}
                </select>
              </div>
              <small>Interval sent as {formatInterval(intervalMs)}.</small>
            </div>
            <div className="field">
              <label htmlFor="schedule-next">
                Next run (local time) <span className="field-required">*</span>
              </label>
              <input
                id="schedule-next"
                type="datetime-local"
                value={nextRun}
                onChange={(event) => setNextRun(event.target.value)}
                style={{
                  minHeight: 36,
                  border: "1px solid var(--border-control)",
                  borderRadius: 6,
                  padding: "6px 8px",
                  background: "var(--surface)",
                  color: "var(--text)",
                }}
                disabled={jobsDenied}
              />
              <small>
                Browser timezone:{" "}
                {Intl.DateTimeFormat().resolvedOptions().timeZone || "unknown"}. UTC
                value sent:{" "}
                {Number.isFinite(nextRunMs)
                  ? new Date(nextRunMs).toISOString()
                  : "invalid"}
                .
              </small>
            </div>
            <div className="field" style={{ gridColumn: "1 / -1" }}>
              <label htmlFor="schedule-payload">Payload (optional)</label>
              <TextInput
                id="schedule-payload"
                value={payload}
                onChange={(event) => setPayload(event.currentTarget.value)}
                placeholder="Optional scalar payload attached to the schedule"
                disabled={jobsDenied}
              />
              <small>
                The contract exposes an optional payload string; no job-specific payload
                schema is invented here.
              </small>
            </div>
          </div>
          {mutation.error ? <MutationError error={mutation.error} /> : null}
          <div className="button-row" style={{ marginTop: 8 }}>
            <Button
              variant="primary"
              icon={<IconCheck size={15} />}
              pending={mutation.pending}
              disabled={jobsDenied}
              onClick={async () => {
                setAttempted(true);
                if (invalid) return;
                const result = await mutation.run({
                  kind,
                  intervalMs,
                  nextRunAtMillis: nextRunMs,
                  overlapPolicy: overlap,
                  ...(payload.trim() ? { payload: payload.trim() } : {}),
                });
                if (result) {
                  notify({
                    tone: "success",
                    title: "Schedule created",
                    message: `Schedule ${result.id}.`,
                  });
                  navigate("/operations/schedules");
                }
              }}
            >
              Create schedule
            </Button>
          </div>
          {attempted && invalid ? (
            <Notice tone="warning" title="Schedule is incomplete">
              Choose a job kind, a positive interval and a valid next-run time. The
              next-run local value is converted to epoch milliseconds using the browser
              timezone shown above.
            </Notice>
          ) : null}
        </Panel>
        <Panel title="Semantics">
          <p className="muted-block">
            Create and edit are distinct modes. The create contract accepts kind,
            interval, first run, overlap policy and an optional payload. It does not
            accept arbitrary encoding, provider or filesystem settings.
          </p>
          <p className="muted-block">
            DST ambiguity is resolved by the browser when converting the local input.
            The computed UTC instant is displayed before submission; verify it before
            saving.
          </p>
        </Panel>
      </div>
    </>
  );
}

function EditSchedule({
  schedule,
  retireAction,
  onReload,
}: {
  schedule: JobSchedule;
  retireAction: boolean;
  onReload: () => void;
}) {
  const navigate = useNavigate();
  const capabilities = useCapabilities();
  const jobsDenied = capabilities.check("admin_jobs") === "denied";
  const [enabled, setEnabled] = useState(schedule.enabled);
  const [retireOpen, setRetireOpen] = useState(retireAction);
  const toggle = useMutation(() =>
    updateJobSchedule(schedule.id, enabled, schedule.revision),
  );
  const retire = useMutation(() => deleteJobSchedule(schedule.id));
  const { notify } = useToast();

  return (
    <>
      <PageHeader
        title={`Schedule · ${humanizeToken(schedule.kind)}`}
        eyebrow="Edit schedule"
        description={<span className="mono">{schedule.id}</span>}
        actions={<LinkButton to="/operations/schedules">Back to Schedules</LinkButton>}
      />
      <Notice tone="info" title="Editable fields are contract-bound">
        The pinned update operation accepts only <span className="mono">enabled</span>{" "}
        and <span className="mono">expectedRevision</span>. Kind, interval, next run and
        overlap policy are displayed read-only; changing them requires a new schedule.
      </Notice>
      <div className="split">
        <Panel title="Schedule" icon={<IconCalendar size={17} />}>
          <KeyValueList
            items={[
              { term: "Job kind", value: jobKindLabel(schedule.kind) },
              { term: "Interval", value: formatInterval(schedule.intervalMs) },
              { term: "Next due", value: formatDateTime(schedule.nextRunAtMs) },
              { term: "Overlap policy", value: humanizeToken(schedule.overlapPolicy) },
              { term: "Revision", value: schedule.revision },
              { term: "Payload", value: schedule.hasPayload ? "Attached" : "None" },
              {
                term: "Current state",
                value: (
                  <StatusPill
                    tone={schedule.enabled ? "success" : "neutral"}
                    label={schedule.enabled ? "Enabled" : "Disabled"}
                  />
                ),
              },
            ]}
          />
          <div className="checkline" style={{ marginTop: 16 }}>
            <input
              id="schedule-enabled"
              type="checkbox"
              checked={enabled}
              onChange={(event) => setEnabled(event.target.checked)}
              disabled={jobsDenied}
            />
            <label htmlFor="schedule-enabled">Enabled for future occurrences</label>
          </div>
          {toggle.error ? (
            <MutationError error={toggle.error} onReRead={onReload} />
          ) : null}
          <div className="button-row" style={{ marginTop: 8 }}>
            <Button
              variant="primary"
              pending={toggle.pending}
              disabled={jobsDenied || enabled === schedule.enabled}
              onClick={async () => {
                const result = await toggle.run();
                if (result) {
                  notify({
                    tone: "success",
                    title: "Schedule updated",
                    message: `Revision ${result.revision}.`,
                  });
                  navigate("/operations/schedules");
                }
              }}
            >
              Save enabled state
            </Button>
            <Button
              variant="danger"
              icon={<IconTrash size={15} />}
              onClick={() => setRetireOpen(true)}
              disabled={jobsDenied}
            >
              Retire schedule
            </Button>
          </div>
        </Panel>
        <Panel title="Retirement semantics">
          <p className="muted-block">
            Retirement is a soft retire in the committed implementation: the schedule is
            disabled and marked retired, while occurrence, job and audit history are
            retained. It is not a row deletion.
          </p>
          <p className="muted-block">
            A second retirement is idempotent. There is no documented restore operation;
            create a new schedule if future execution is required.
          </p>
        </Panel>
      </div>

      <ConfirmDialog
        opened={retireOpen}
        title="Retire this schedule"
        intro="The schedule will stop producing future occurrences. Existing occurrences, jobs and audit history are retained."
        entity={{
          label: "Schedule",
          value: schedule.id,
          detail: `${humanizeToken(schedule.kind)} · ${formatInterval(schedule.intervalMs)}`,
        }}
        consequence="Future execution stops. This does not delete historical jobs."
        confirmLabel="Retire schedule"
        destructive
        pending={retire.pending}
        error={retire.error}
        onCancel={() => {
          setRetireOpen(false);
          if (retireAction) navigate(`/operations/schedules/${schedule.id}`);
        }}
        onConfirm={async () => {
          const result = await retire.run();
          if (result !== null) {
            notify({
              tone: "success",
              title: "Schedule retired",
              message: "Occurrence and audit history were retained.",
            });
            navigate("/operations/schedules");
          }
        }}
        onResolveConflict={() => navigate(`/operations/schedules/${schedule.id}`)}
      />
    </>
  );
}

export function ScheduleEditorPage() {
  const { scheduleId } = useParams();
  const [params] = useSearchParams();
  usePageTitle(scheduleId ? "Edit schedule" : "New schedule");
  const capabilities = useCapabilities();
  const jobsDenied = capabilities.check("admin_jobs") === "denied";
  const schedules = useApiResource(
    (signal) => listJobSchedules(signal),
    "schedule-editor-list",
    { enabled: Boolean(scheduleId) && !jobsDenied },
  );

  if (!scheduleId) return createMode();

  const schedule = schedules.data?.find((item) => item.id === scheduleId) ?? null;
  if (jobsDenied) {
    return (
      <>
        <PageHeader title="Edit schedule" />
        <ForbiddenState capability="admin_jobs" retry={schedules.reload} />
      </>
    );
  }
  return (
    <AsyncBoundary
      status={schedules.status}
      error={schedules.error}
      data={schedules.data}
      onRetry={schedules.reload}
      forbiddenCapability="admin_jobs"
    >
      {schedule ? (
        <EditSchedule
          schedule={schedule}
          retireAction={params.get("action") === "retire"}
          onReload={schedules.reload}
        />
      ) : (
        <Notice tone="danger" title="Schedule not found">
          No schedule with this identifier was returned. It may have been retired.
        </Notice>
      )}
    </AsyncBoundary>
  );
}
