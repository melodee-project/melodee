import { useState } from "react";
import { Modal, NumberInput, Switch } from "@mantine/core";
import { IconAdjustments, IconEdit, IconRefresh } from "@tabler/icons-react";
import { listJobControls, updateJobControl } from "../../api/endpoints";
import type { JobControl } from "../../api/types";
import { useApiResource } from "../../shared/useApiResource";
import { useMutation } from "../../shared/useMutation";
import { useCapabilities } from "../capabilities/CapabilitiesProvider";
import { usePageTitle } from "../../shared/usePageTitle";
import { useToast } from "../../design-system/Toast";
import { PageHeader, Panel, StatusPill, Notice } from "../../design-system/layout";
import {
  AsyncBoundary,
  ForbiddenState,
  MutationError,
  EmptyState,
} from "../../design-system/AsyncBoundary";
import { DataTable, type Column } from "../../design-system/DataTable";
import { Button } from "../../design-system/Button";
import { formatInterval, humanizeToken } from "../../shared/format";

type Draft = {
  enabled: boolean;
  paused: boolean;
  maxRunning: number;
  priorityDelta: number;
  timeoutMs: number;
  maxAttempts: number;
  retryDelayMs: number;
  batchSize: number;
  expectedRevision: number;
};

function draftOf(control: JobControl): Draft {
  return {
    enabled: control.enabled,
    paused: control.paused,
    maxRunning: control.maxRunning,
    priorityDelta: control.priorityDelta,
    timeoutMs: control.timeoutMs,
    maxAttempts: control.maxAttempts,
    retryDelayMs: control.retryDelayMs,
    batchSize: control.batchSize,
    expectedRevision: control.revision,
  };
}

const COLUMNS = (
  onEdit: (control: JobControl) => void,
): ReadonlyArray<Column<JobControl>> => [
  {
    key: "kind",
    header: "Job kind",
    render: (control) => (
      <span className="row-strong">{humanizeToken(control.kind)}</span>
    ),
  },
  {
    key: "enabled",
    header: "Claims",
    render: (control) => (
      <StatusPill
        tone={control.enabled ? "success" : "neutral"}
        label={control.enabled ? "Enabled" : "Disabled"}
      />
    ),
  },
  {
    key: "paused",
    header: "Pause",
    render: (control) => (
      <StatusPill
        tone={control.paused ? "warning" : "neutral"}
        label={control.paused ? "Paused" : "Running"}
      />
    ),
  },
  {
    key: "max",
    header: "Max running",
    numeric: true,
    render: (control) => control.maxRunning,
  },
  {
    key: "priority",
    header: "Priority Δ",
    numeric: true,
    render: (control) => control.priorityDelta,
  },
  {
    key: "timeout",
    header: "Timeout",
    render: (control) => formatInterval(control.timeoutMs),
  },
  {
    key: "attempts",
    header: "Max attempts",
    numeric: true,
    render: (control) => control.maxAttempts,
  },
  {
    key: "delay",
    header: "Retry delay",
    render: (control) => formatInterval(control.retryDelayMs),
  },
  {
    key: "batch",
    header: "Batch",
    numeric: true,
    render: (control) => control.batchSize,
  },
  {
    key: "revision",
    header: "Revision",
    numeric: true,
    render: (control) => control.revision,
  },
  {
    key: "edit",
    header: <span className="visually-hidden">Edit</span>,
    render: (control) => (
      <Button
        iconOnly
        icon={<IconEdit size={14} />}
        aria-label={`Edit ${control.kind} control`}
        onClick={() => onEdit(control)}
      />
    ),
  },
];

export function JobControlsPage() {
  usePageTitle("Job Controls");
  const capabilities = useCapabilities();
  const jobsDenied = capabilities.check("admin_jobs") === "denied";
  const controls = useApiResource((signal) => listJobControls(signal), "job-controls");
  const [editing, setEditing] = useState<JobControl | null>(null);
  const [draft, setDraft] = useState<Draft | null>(null);
  const mutation = useMutation((input: { kind: string; draft: Draft }) =>
    updateJobControl(input.kind, input.draft),
  );
  const { notify } = useToast();

  const open = (control: JobControl) => {
    setEditing(control);
    setDraft(draftOf(control));
    mutation.reset();
  };
  const close = () => {
    setEditing(null);
    setDraft(null);
    mutation.reset();
  };

  return (
    <>
      <PageHeader
        title="Job Controls"
        description="Configure bounded concurrency, retry policy and pause state per job kind. Updates use the revision the caller read."
        actions={
          <Button
            icon={<IconRefresh size={15} />}
            onClick={controls.reload}
            pending={controls.refreshing}
          >
            Refresh
          </Button>
        }
      />
      <Notice
        tone="info"
        icon={<IconAdjustments size={16} />}
        title="Optimistic concurrency"
      >
        Each update sends <span className="mono">expectedRevision</span>. A 409 means
        the control changed; re-read the values rather than overwriting them. The worker
        progress-update endpoint is not exposed here.
      </Notice>
      <Panel title="Job-type controls" icon={<IconAdjustments size={17} />} flush>
        {jobsDenied ? (
          <div className="panel-body">
            <ForbiddenState capability="admin_jobs" retry={controls.reload} />
          </div>
        ) : (
          <AsyncBoundary
            status={controls.status}
            error={controls.error}
            data={controls.data}
            onRetry={controls.reload}
            isEmpty={(controls.data?.length ?? 0) === 0 && controls.status === "ready"}
            emptyTitle="No job controls"
            emptyBody="The API returned no job-type control rows."
            forbiddenCapability="admin_jobs"
            stale={controls.stale}
            updatedAt={controls.updatedAt}
          >
            <DataTable
              rows={controls.data ?? []}
              columns={COLUMNS(open)}
              rowKey={(control) => control.kind}
              caption="Durable per-job-kind controls"
              minWidth={1100}
              empty={<EmptyState title="No job controls" />}
            />
          </AsyncBoundary>
        )}
      </Panel>

      <Modal
        opened={editing !== null}
        onClose={close}
        title={
          <span className="dialog-title">
            Edit {editing ? humanizeToken(editing.kind) : ""} control
          </span>
        }
        size="lg"
        closeButtonProps={{ "aria-label": "Close job control editor" }}
      >
        {draft ? (
          <>
            <p className="dialog-intro">
              These bounds apply to new work of this kind. The update is
              revision-checked and audited by the server.
            </p>
            <div className="form-grid">
              <div className="field">
                <label>New claims allowed</label>
                <Switch
                  checked={draft.enabled}
                  onChange={(event) =>
                    setDraft({ ...draft, enabled: event.currentTarget.checked })
                  }
                  label={draft.enabled ? "Enabled" : "Disabled"}
                />
              </div>
              <div className="field">
                <label>Administrative pause</label>
                <Switch
                  checked={draft.paused}
                  onChange={(event) =>
                    setDraft({ ...draft, paused: event.currentTarget.checked })
                  }
                  label={draft.paused ? "Paused" : "Not paused"}
                />
              </div>
              <div className="field">
                <label htmlFor="control-max-running">Max running</label>
                <NumberInput
                  id="control-max-running"
                  min={0}
                  max={1000}
                  value={draft.maxRunning}
                  onChange={(value) =>
                    setDraft({ ...draft, maxRunning: Number(value) || 0 })
                  }
                />
              </div>
              <div className="field">
                <label htmlFor="control-priority">Priority delta</label>
                <NumberInput
                  id="control-priority"
                  min={-100}
                  max={100}
                  value={draft.priorityDelta}
                  onChange={(value) =>
                    setDraft({ ...draft, priorityDelta: Number(value) || 0 })
                  }
                />
              </div>
              <div className="field">
                <label htmlFor="control-timeout">Attempt timeout (ms)</label>
                <NumberInput
                  id="control-timeout"
                  min={1000}
                  max={86_400_000}
                  value={draft.timeoutMs}
                  onChange={(value) =>
                    setDraft({ ...draft, timeoutMs: Number(value) || 1000 })
                  }
                />
              </div>
              <div className="field">
                <label htmlFor="control-attempts">Max attempts</label>
                <NumberInput
                  id="control-attempts"
                  min={1}
                  max={100}
                  value={draft.maxAttempts}
                  onChange={(value) =>
                    setDraft({ ...draft, maxAttempts: Number(value) || 1 })
                  }
                />
              </div>
              <div className="field">
                <label htmlFor="control-delay">Retry delay (ms)</label>
                <NumberInput
                  id="control-delay"
                  min={0}
                  max={86_400_000}
                  value={draft.retryDelayMs}
                  onChange={(value) =>
                    setDraft({ ...draft, retryDelayMs: Number(value) || 0 })
                  }
                />
              </div>
              <div className="field">
                <label htmlFor="control-batch">Batch bound</label>
                <NumberInput
                  id="control-batch"
                  min={1}
                  max={10_000}
                  value={draft.batchSize}
                  onChange={(value) =>
                    setDraft({ ...draft, batchSize: Number(value) || 1 })
                  }
                />
              </div>
            </div>
            <p className="form-note">Expected revision: {draft.expectedRevision}</p>
            {mutation.error ? (
              <MutationError
                error={mutation.error}
                onReRead={() => {
                  controls.reload();
                  close();
                }}
              />
            ) : null}
            <div className="dialog-actions">
              <Button onClick={close} data-autofocus>
                Cancel
              </Button>
              <Button
                variant="primary"
                pending={mutation.pending}
                onClick={async () => {
                  if (!editing || !draft) return;
                  const result = await mutation.run({ kind: editing.kind, draft });
                  if (result) {
                    notify({
                      tone: "success",
                      title: "Job control updated",
                      message: `Revision ${result.revision}.`,
                    });
                    close();
                    controls.reload();
                  }
                }}
              >
                Save control
              </Button>
            </div>
          </>
        ) : null}
      </Modal>
    </>
  );
}
