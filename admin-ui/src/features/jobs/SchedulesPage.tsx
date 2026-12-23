import { useState } from "react";
import { Link, useNavigate } from "react-router";
import {
  IconCalendar,
  IconPlayerPlay,
  IconPlus,
  IconRefresh,
  IconSearch,
} from "@tabler/icons-react";
import {
  cancelArtworkSearch,
  getArtworkProviders,
  listArtworkSearches,
  listJobSchedules,
  previewNightlyArtwork,
  runDueJobSchedules,
  runNightlyArtwork,
  updateJobSchedule,
} from "../../api/endpoints";
import type { ArtworkProviders, JobSchedule } from "../../api/types";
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
  MutationError,
} from "../../design-system/AsyncBoundary";
import { DataTable, type Column } from "../../design-system/DataTable";
import { Button, LinkButton } from "../../design-system/Button";
import { ConfirmDialog } from "../../design-system/ConfirmDialog";
import {
  formatDateTime,
  formatInterval,
  humanizeToken,
  jobKindLabel,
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
        {jobKindLabel(schedule.kind)}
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

type ArtworkProvider = ArtworkProviders["providers"][number];

const PROVIDER_COLUMNS: ReadonlyArray<Column<ArtworkProvider>> = [
  {
    key: "provider",
    header: "Provider",
    render: (provider) => (
      <span className="row-strong">{humanizeToken(provider.id)}</span>
    ),
  },
  {
    key: "mode",
    header: "Mode",
    render: (provider) => (
      <StatusPill
        tone={
          provider.mode === "automatic"
            ? "success"
            : provider.mode === "disabled"
              ? "neutral"
              : "info"
        }
        label={humanizeToken(provider.mode)}
      />
    ),
  },
  {
    key: "credential",
    header: "Credential",
    render: (provider) =>
      provider.credentialConfigured ? "Configured" : "Not configured",
  },
  {
    key: "ready",
    header: "Ready",
    render: (provider) => (
      <StatusPill
        tone={provider.ready ? "success" : "warning"}
        label={
          provider.ready
            ? provider.mode === "review_required"
              ? "Review ready"
              : "Ready"
            : "Not ready"
        }
      />
    ),
  },
  {
    key: "purposes",
    header: "Purposes",
    render: (provider) =>
      provider.purposes.length > 0
        ? provider.purposes.map(humanizeToken).join(", ")
        : "—",
  },
  {
    key: "requiredIdentifiers",
    header: "Requires",
    render: (provider) =>
      provider.requiredIdentifiers.length > 0
        ? provider.requiredIdentifiers.map(humanizeToken).join(", ")
        : "—",
  },
  {
    key: "reason",
    header: "Reason",
    render: (provider) => provider.reason,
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
  const catalogDenied = capabilities.check("admin_catalog") === "denied";
  const nightlyPreview = useApiResource(
    (signal) => previewNightlyArtwork(signal),
    "artwork-nightly-preview",
    { enabled: !jobsDenied && !catalogDenied },
  );
  const artworkSearches = useApiResource(
    (signal) => listArtworkSearches(signal),
    "artwork-searches",
    { enabled: !jobsDenied && !catalogDenied },
  );
  const artworkProviders = useApiResource(
    (signal) => getArtworkProviders(signal),
    "artwork-providers",
    { enabled: !jobsDenied && !catalogDenied },
  );
  const [toggleTarget, setToggleTarget] = useState<JobSchedule | null>(null);
  const [runDueOpen, setRunDueOpen] = useState(false);
  const [runNightlyOpen, setRunNightlyOpen] = useState(false);
  const nightlyMutation = useMutation(() => runNightlyArtwork());
  const cancelNightlyMutation = useMutation((batchId: string) =>
    cancelArtworkSearch(batchId),
  );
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
      <Panel
        title="Find missing artwork"
        icon={<IconSearch size={17} />}
        sub="Bounded local-time nightly sweep; preview never contacts a provider"
        actions={
          <div className="button-row">
            <Button
              compact
              icon={<IconRefresh size={14} aria-hidden />}
              pending={nightlyPreview.refreshing}
              disabled={catalogDenied}
              onClick={nightlyPreview.reload}
            >
              Preview
            </Button>
            <Button
              compact
              variant="primary"
              icon={<IconPlayerPlay size={14} aria-hidden />}
              disabled={catalogDenied || nightlyMutation.pending}
              onClick={() => setRunNightlyOpen(true)}
            >
              Run now
            </Button>
            <LinkButton to="/operations/jobs?kind=artwork_search">
              Filtered jobs
            </LinkButton>
          </div>
        }
      >
        {catalogDenied ? (
          <ForbiddenState capability="admin_catalog" retry={nightlyPreview.reload} />
        ) : (
          <div className="stack-sm">
            {nightlyPreview.status === "error" ? (
              <MutationError
                error={nightlyPreview.error}
                onReRead={nightlyPreview.reload}
              />
            ) : nightlyPreview.data ? (
              <>
                <p className="small">
                  Backlog: {nightlyPreview.data.artists} Artists and{" "}
                  {nightlyPreview.data.releases} Releases are missing a required
                  primary. Eligible for admission (including deferred retries){" "}
                  {nightlyPreview.data.eligible} · locked {nightlyPreview.data.locked} ·
                  already pending {nightlyPreview.data.alreadyPending} · deferred{" "}
                  {nightlyPreview.data.deferred} · cached {nightlyPreview.data.cached}.
                  The next admitted sweep is capped at {nightlyPreview.data.limit}{" "}
                  owners at local minute{" "}
                  {Math.floor(nightlyPreview.data.minute / 60)
                    .toString()
                    .padStart(2, "0")}
                  :{(nightlyPreview.data.minute % 60).toString().padStart(2, "0")}; the
                  worker run is capped at {nightlyPreview.data.maxMinutes} minutes.
                  Preview made no provider calls and changed no artwork.
                </p>
                <p className="tiny subtle">
                  {nightlyPreview.data.owners
                    .map(
                      (owner) =>
                        `${owner.ownerKind}: missing ${owner.missing} · eligible ${owner.eligible} · locked ${owner.locked} · pending ${owner.alreadyPending} · deferred ${owner.deferred} · cached ${owner.cached}`,
                    )
                    .join(" | ")}
                </p>
              </>
            ) : (
              <div className="skeleton" style={{ height: 26 }} />
            )}
            {artworkSearches.data?.items.find(
              (batch) =>
                batch.trigger === "nightly" || batch.scopeKind === "nightly_missing",
            )
              ? (() => {
                  const last = artworkSearches.data.items.find(
                    (batch) =>
                      batch.trigger === "nightly" ||
                      batch.scopeKind === "nightly_missing",
                  );
                  if (!last) return null;
                  const active = artworkSearches.data.items.find(
                    (batch) =>
                      (batch.trigger === "nightly" ||
                        batch.scopeKind === "nightly_missing") &&
                      (batch.status === "pending" || batch.status === "running"),
                  );
                  return (
                    <>
                      <p className="small">
                        Last sweep: {last.status} · {last.filled + last.replaced} filled
                        or replaced · {last.unchanged} unchanged · {last.skipped}{" "}
                        skipped · {last.failed} failed · {last.needsReview} needs review
                        · {formatDateTime(last.createdAtMillis)}
                      </p>
                      {active ? (
                        <div className="button-row">
                          <Button
                            compact
                            variant="ghost"
                            pending={cancelNightlyMutation.pending}
                            onClick={() => {
                              void cancelNightlyMutation
                                .run(active.id)
                                .then((result) => {
                                  if (result) artworkSearches.reload();
                                });
                            }}
                          >
                            Cancel active sweep
                          </Button>
                        </div>
                      ) : null}
                      {cancelNightlyMutation.error ? (
                        <MutationError error={cancelNightlyMutation.error} />
                      ) : null}
                    </>
                  );
                })()
              : null}
            <p className="form-note">
              The installed schedule is named “Find missing artwork”. Pause or resume it
              with the schedule row below. Run now creates a bounded manual sweep even
              when the schedule is paused; cancel an active sweep from the last-sweep
              summary. Existing primaries are never replaced by this operation.
            </p>
          </div>
        )}
      </Panel>
      <Panel
        title="Artwork providers"
        icon={<IconSearch size={17} />}
        sub="Effective configuration and sanitized readiness"
        actions={
          <Button
            compact
            icon={<IconRefresh size={14} aria-hidden />}
            pending={artworkProviders.refreshing}
            disabled={catalogDenied}
            onClick={artworkProviders.reload}
          >
            Refresh
          </Button>
        }
      >
        {catalogDenied ? (
          <ForbiddenState capability="admin_catalog" retry={artworkProviders.reload} />
        ) : artworkProviders.status === "error" ? (
          <MutationError
            error={artworkProviders.error}
            onReRead={artworkProviders.reload}
          />
        ) : artworkProviders.data ? (
          <div className="stack-sm">
            <p className="small">
              Daily requests{" "}
              {artworkProviders.data.dailyRequests === 0
                ? "unlimited"
                : artworkProviders.data.dailyRequests}{" "}
              · Brave requests {artworkProviders.data.braveDailyRequests} · nightly cap{" "}
              {artworkProviders.data.nightlyOwners} owners at{" "}
              {Math.floor(artworkProviders.data.nightlyMinute / 60)
                .toString()
                .padStart(2, "0")}
              :{(artworkProviders.data.nightlyMinute % 60).toString().padStart(2, "0")}{" "}
              local · max candidates {artworkProviders.data.maxCandidates}
            </p>
            <DataTable
              rows={artworkProviders.data.providers}
              columns={PROVIDER_COLUMNS}
              rowKey={(provider) => provider.id}
              caption="Artwork provider readiness"
              minWidth={760}
              empty={<EmptyState title="No artwork providers" />}
            />
            {artworkProviders.data.purposeOrders.length > 0 ? (
              <div className="stack-sm">
                <p className="small">Effective provider order</p>
                <ul className="small">
                  {artworkProviders.data.purposeOrders.map((order) => (
                    <li key={order.purpose}>
                      {humanizeToken(order.purpose)}:{" "}
                      {order.providers.length > 0
                        ? order.providers
                            .map((provider) => humanizeToken(provider.id))
                            .join(" > ")
                        : "none"}
                    </li>
                  ))}
                </ul>
              </div>
            ) : null}
          </div>
        ) : (
          <div className="skeleton" style={{ height: 26 }} />
        )}
      </Panel>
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
            emptyBody="No schedules found."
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
          detail: toggleTarget ? jobKindLabel(toggleTarget.kind) : undefined,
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
        opened={runNightlyOpen}
        title="Run a missing-artwork sweep now?"
        intro="This resolves up to the configured owner limit from the whole catalog and enqueues one durable batch. The provider worker fills only missing primaries and keeps every current image."
        consequence="Preview is separate and makes no provider calls. If the configured providers are disabled, resolved targets stop for review instead of making external requests."
        confirmLabel="Run sweep now"
        pending={nightlyMutation.pending}
        error={nightlyMutation.error}
        onCancel={() => {
          setRunNightlyOpen(false);
          nightlyMutation.reset();
        }}
        onConfirm={async () => {
          const result = await nightlyMutation.run();
          if (result) {
            notify({
              tone: "success",
              title: "Artwork sweep queued",
              message: `${result.admitted} target(s) admitted.`,
            });
            setRunNightlyOpen(false);
            artworkSearches.reload();
            nightlyPreview.reload();
          }
        }}
        onResolveConflict={() => {
          artworkSearches.reload();
          setRunNightlyOpen(false);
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
