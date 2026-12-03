import { useState } from "react";
import { useLocation, useParams, useSearchParams } from "react-router";
import {
  IconActivity,
  IconRefresh,
  IconPlayerStop,
  IconPlayerPlay,
} from "@tabler/icons-react";
import { cancelJob, getJob, listJobs, retryJob } from "../../api/endpoints";
import type { JobInventoryItem, JobSnapshot } from "../../api/types";
import { useApiResource } from "../../shared/useApiResource";
import { useMutation } from "../../shared/useMutation";
import { useCapabilities } from "../capabilities/CapabilitiesProvider";
import { usePageTitle } from "../../shared/usePageTitle";
import { useToast } from "../../design-system/Toast";
import {
  PageHeader,
  Panel,
  StatusPill,
  ProgressBar,
  KeyValueList,
  Notice,
} from "../../design-system/layout";
import { AsyncBoundary } from "../../design-system/AsyncBoundary";
import { Button, LinkButton } from "../../design-system/Button";
import { ConfirmDialog } from "../../design-system/ConfirmDialog";
import { formatDateTime, formatTime, humanizeToken } from "../../shared/format";
import { jobStatus } from "../../shared/status";
import { useLiveJob } from "./useLiveJob";

function connectionLabel(connection: string): string {
  switch (connection) {
    case "live":
      return "Live progress connected";
    case "connecting":
      return "Connecting to progress stream";
    case "disconnected":
      return "Progress stream disconnected — bounded polling fallback active";
    default:
      return "Progress stream inactive";
  }
}

export function JobDetailPage() {
  const { jobId = "" } = useParams();
  const location = useLocation();
  const [params, setParams] = useSearchParams();
  const action = params.get("action");
  usePageTitle("Job detail");
  const capabilities = useCapabilities();
  const jobsDenied = capabilities.check("admin_jobs") === "denied";
  const { notify } = useToast();

  const initialJob = (location.state as { job?: JobInventoryItem } | null)?.job;
  const [inventorySeed] = useState<JobInventoryItem | null>(
    initialJob && initialJob.id === jobId ? initialJob : null,
  );
  const job = useApiResource((signal) => getJob(jobId, signal), `job-detail:${jobId}`);
  const inventory = useApiResource(
    (signal) => listJobs(100, null, {}, signal),
    "job-detail-inventory",
    { enabled: inventorySeed === null && !jobsDenied },
  );
  const jobRow =
    inventorySeed ?? inventory.data?.items.find((item) => item.id === jobId) ?? null;
  const live = useLiveJob(jobId);
  const effective: JobSnapshot | null = live.snapshot ?? job.data;

  const cancelMutation = useMutation((reason: string) => cancelJob(jobId, reason));
  const retryMutation = useMutation((reason: string) => retryJob(jobId, reason));

  const closeAction = () => {
    const next = new URLSearchParams(params);
    next.delete("action");
    setParams(next, { replace: true });
    // The action dialog is URL-driven; return keyboard focus to the control
    // that opened it instead of dropping it on the document body.
    window.setTimeout(() => {
      // Mantine restores focus to the trigger when it can; only take over when
      // focus would otherwise be lost to the document body.
      const trigger = document.getElementById("job-cancel-action");
      if (trigger && document.activeElement === document.body) {
        trigger.focus();
      }
    }, 500);
  };

  const state = effective?.state ?? jobRow?.state ?? "";
  const status = jobStatus(state, effective?.cancelRequested ?? false);
  const canCancel = jobRow?.cancelEligible ?? false;
  const canRetry = jobRow?.retryEligible ?? false;

  return (
    <>
      <PageHeader
        title={jobRow ? `${humanizeToken(jobRow.kind)} job` : "Job detail"}
        eyebrow="Durable job"
        description={<span className="mono">{jobId}</span>}
        actions={
          <>
            <Button
              icon={<IconRefresh size={15} />}
              onClick={() => {
                job.reload();
                inventory.reload();
              }}
            >
              Refresh
            </Button>
            <LinkButton to="/operations/jobs">Back to Jobs</LinkButton>
            <LinkButton to={`/operations/jobs/${jobId}?action=cancel`}>
              Cancel
            </LinkButton>
            <LinkButton to={`/operations/jobs/${jobId}?action=retry`}>Retry</LinkButton>
          </>
        }
      />
      {jobsDenied ? (
        <Notice tone="warning" title="Job controls are restricted">
          The server reports that this account lacks{" "}
          <span className="mono">admin_jobs</span>. Snapshot reads may still be
          permitted by the server; mutation controls are disabled.
        </Notice>
      ) : null}
      {!jobRow ? (
        <Notice tone="info" title="Eligibility is not part of the job snapshot">
          The pinned <span className="mono">adminGetJob</span> response has no
          <span className="mono"> cancelEligible</span> or{" "}
          <span className="mono">retryEligible</span> field. This page looks for the job
          in the first bounded inventory page; if it is not present, controls are
          disabled rather than inferred from state.
        </Notice>
      ) : null}

      <div className="split">
        <div className="stack">
          <Panel title="Job snapshot" icon={<IconActivity size={17} />}>
            <AsyncBoundary
              status={job.status}
              error={job.error}
              data={job.data}
              onRetry={job.reload}
              forbiddenCapability="admin_jobs"
            >
              {effective ? (
                <>
                  <KeyValueList
                    items={[
                      {
                        term: "State",
                        value: (
                          <StatusPill
                            tone={status.tone}
                            label={status.label}
                            tooltip={status.tooltip}
                          />
                        ),
                      },
                      { term: "Kind", value: humanizeToken(effective.kind) },
                      { term: "Stage", value: effective.stage ?? "—" },
                      {
                        term: "Progress",
                        value: (
                          <ProgressBar
                            percent={effective.percent}
                            label={`${effective.kind} progress`}
                          />
                        ),
                      },
                      {
                        term: "Bytes processed",
                        value: effective.bytesProcessed ?? "—",
                      },
                      {
                        term: "Cancellation requested",
                        value: effective.cancelRequested ? (
                          <StatusPill tone="warning" label="Requested — not terminal" />
                        ) : (
                          "No"
                        ),
                      },
                      {
                        term: "Snapshot id",
                        value: <span className="mono-block">{effective.id}</span>,
                      },
                    ]}
                  />
                  <p className="muted-block" style={{ marginTop: 10 }}>
                    {connectionLabel(live.connection)}.
                    {live.lastEventAt
                      ? ` Last event ${formatTime(live.lastEventAt)}.`
                      : " No progress event has been received."}
                  </p>
                </>
              ) : null}
            </AsyncBoundary>
          </Panel>

          <Panel title="Eligible controls" icon={<IconActivity size={17} />}>
            <div className="stack-sm">
              <div className="row-between">
                <span>Cancel</span>
                <span>
                  {canCancel ? (
                    <LinkButton
                      to={`/operations/jobs/${jobId}?action=cancel`}
                      icon={<IconPlayerStop size={14} />}
                    >
                      Request cancellation
                    </LinkButton>
                  ) : (
                    <Button
                      disabled
                      title={
                        jobRow
                          ? "The server reports cancelEligible=false"
                          : "Eligibility is unavailable for this job"
                      }
                    >
                      Not eligible
                    </Button>
                  )}
                </span>
              </div>
              <div className="row-between">
                <span>Retry</span>
                <span>
                  {canRetry ? (
                    <LinkButton
                      to={`/operations/jobs/${jobId}?action=retry`}
                      icon={<IconPlayerPlay size={14} />}
                    >
                      Request retry
                    </LinkButton>
                  ) : (
                    <Button
                      disabled
                      title={
                        jobRow
                          ? "The server reports retryEligible=false"
                          : "Eligibility is unavailable for this job"
                      }
                    >
                      Not eligible
                    </Button>
                  )}
                </span>
              </div>
              {jobRow ? (
                <KeyValueList
                  items={[
                    {
                      term: "Attempts",
                      value: `${jobRow.attempts} / ${jobRow.maxAttempts}`,
                    },
                    { term: "Created", value: formatDateTime(jobRow.createdAtMs) },
                    { term: "Started", value: formatDateTime(jobRow.startedAtMs) },
                    { term: "Completed", value: formatDateTime(jobRow.completedAtMs) },
                    { term: "Failure class", value: jobRow.failureClass ?? "—" },
                    { term: "Failure summary", value: jobRow.failureSummary ?? "—" },
                    { term: "Correlation id", value: jobRow.correlationId ?? "—" },
                    { term: "Schedule", value: jobRow.scheduleId ?? "—" },
                    { term: "Volume", value: jobRow.storageVolumeId ?? "—" },
                  ]}
                />
              ) : null}
            </div>
          </Panel>

          <Panel title="Event history">
            <p className="muted-block">
              The contract exposes the current progress snapshot as an SSE stream, not
              an unbounded event history. No event progression is invented while
              disconnected.
            </p>
          </Panel>
        </div>

        <div className="stack">
          <Panel title="Operational notes">
            <p className="muted-block">
              A cancellation request is not a terminal cancellation until the server
              reports a terminal state. Retry creates a new attempt only when the server
              reports eligibility. The browser never updates worker progress directly.
            </p>
            <p className="muted-block">
              Failure details are shown only from server fields. Private paths and raw
              worker diagnostics are not displayed.
            </p>
          </Panel>
          <Panel title="Related">
            <div className="stack-sm">
              <LinkButton to="/operations/job-controls">Job controls</LinkButton>
              <LinkButton to="/operations/schedules">Schedules</LinkButton>
              <LinkButton to="/reports/jobs">Jobs report</LinkButton>
            </div>
          </Panel>
        </div>
      </div>

      <ConfirmDialog
        opened={action === "cancel" || action === "retry"}
        title={action === "cancel" ? "Request job cancellation" : "Request job retry"}
        intro={
          action === "cancel"
            ? "Ask the server to cancel this job. The job is not terminal until the server reports a terminal state."
            : "Ask the server to retry this job. The server decides whether another attempt is allowed."
        }
        entity={{
          label: "Job",
          value: jobId,
          detail: `${humanizeToken(state)} · ${humanizeToken(jobRow?.kind ?? "")}`,
        }}
        requireReason
        confirmLabel={action === "cancel" ? "Request cancellation" : "Request retry"}
        destructive={action === "cancel"}
        pending={action === "retry" ? retryMutation.pending : cancelMutation.pending}
        error={action === "retry" ? retryMutation.error : cancelMutation.error}
        onCancel={closeAction}
        onConfirm={async ({ reason }) => {
          if (!jobRow) return;
          const result =
            action === "retry"
              ? await retryMutation.run(reason)
              : await cancelMutation.run(reason);
          if (result) {
            notify({
              tone: "success",
              title: action === "retry" ? "Retry requested" : "Cancellation requested",
              message: `Server state: ${result.state}.`,
            });
            closeAction();
            job.reload();
            inventory.reload();
          }
        }}
        onResolveConflict={() => {
          job.reload();
          inventory.reload();
        }}
      />
      {action && !jobRow ? (
        <Notice tone="warning" title="Action disabled">
          The job was not present in the first bounded inventory page, so cancel/retry
          eligibility is unavailable and no action is submitted from the UI.
        </Notice>
      ) : null}
    </>
  );
}
