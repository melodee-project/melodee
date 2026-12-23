import { useEffect, useState } from "react";
import { Checkbox, Progress, TextInput } from "@mantine/core";
import { IconDatabase, IconRefresh, IconUpload } from "@tabler/icons-react";
import { getMusicbrainzStatus, triggerMusicbrainzSync } from "../../api/endpoints";
import type { MusicbrainzMirrorStatus } from "../../api/types";
import { useApiResource } from "../../shared/useApiResource";
import { useMutation } from "../../shared/useMutation";
import { usePageTitle } from "../../shared/usePageTitle";
import { useToast } from "../../design-system/Toast";
import {
  KeyValueList,
  Notice,
  PageHeader,
  Panel,
  StatusPill,
} from "../../design-system/layout";
import { AsyncBoundary, MutationError } from "../../design-system/AsyncBoundary";
import { Button, LinkButton } from "../../design-system/Button";
import {
  boundedPercent,
  formatCount,
  formatIsoDateTime,
  humanizeToken,
} from "../../shared/format";
import { jobStatus } from "../../shared/status";
import { useCapabilities } from "../capabilities/CapabilitiesProvider";

function mirrorStatusPill(status: MusicbrainzMirrorStatus) {
  if (!status.configured) {
    return <StatusPill tone="neutral" label="Not configured" />;
  }
  if (status.activeJob) {
    return (
      <StatusPill
        tone="info"
        label={status.activeJob.state === "running" ? "Importing" : "Queued"}
      />
    );
  }
  if (status.ready) {
    return <StatusPill tone="success" label="Ready" />;
  }
  return <StatusPill tone="warning" label="Not imported yet" />;
}

export function MusicbrainzDatabasePage() {
  usePageTitle("MusicBrainz Database");
  const capabilities = useCapabilities();
  const canTriggerSync = capabilities.check("admin_jobs") !== "denied";
  const status = useApiResource(getMusicbrainzStatus, "musicbrainz-status");
  const [force, setForce] = useState(false);
  const [snapshotOverride, setSnapshotOverride] = useState("");
  const { notify } = useToast();

  const syncMutation = useMutation(
    (input: { force: boolean; snapshot?: string | null }) =>
      triggerMusicbrainzSync({
        force: input.force,
        snapshot: input.snapshot || undefined,
      }),
  );

  // Auto-poll while a sync job is queued or running so operators can watch
  // progress live without manually refreshing.
  const activeJobId = status.data?.activeJob?.jobId ?? null;
  const reload = status.reload;
  useEffect(() => {
    if (!activeJobId) return undefined;
    const timer = window.setInterval(() => {
      reload();
    }, 5000);
    return () => window.clearInterval(timer);
  }, [activeJobId, reload]);

  const activePercent = boundedPercent(status.data?.activeJob?.percent ?? null);

  return (
    <>
      <PageHeader
        eyebrow="API & Integrations"
        title="MusicBrainz Database"
        description="Local PostgreSQL mirror of MetaBrainz full-export and Cover Art Archive dumps (separate database, excluded from Melodee catalog backups)."
        actions={
          <>
            <Button
              variant="secondary"
              icon={<IconRefresh size={15} />}
              onClick={status.reload}
            >
              Refresh
            </Button>
            <LinkButton to="/operations/jobs?kind=musicbrainz_sync">
              Sync jobs
            </LinkButton>
          </>
        }
      />

      <AsyncBoundary
        status={status.status}
        error={status.error}
        data={status.data}
        onRetry={status.reload}
        forbiddenCapability="admin_catalog"
        stale={status.stale}
        updatedAt={status.updatedAt}
      >
        {status.data ? (
          <div className="split">
            <div className="stack">
              <Panel
                title="Mirror status"
                icon={<IconDatabase size={17} />}
                actions={mirrorStatusPill(status.data)}
              >
                {!status.data.configured ? (
                  <Notice tone="info" title="Mirror database not configured">
                    Set <code className="mono">MELODEE_MUSICBRAINZ_DATABASE_URL</code>{" "}
                    in <code className="mono">config/api.env</code> pointing to a
                    separate PostgreSQL database (for example{" "}
                    <code className="mono">melodee_musicbrainz</code>) and restart the
                    API to enable local MusicBrainz lookups and ingestion enrichment.
                  </Notice>
                ) : null}

                {status.data.configured && !status.data.ready && status.data.message ? (
                  <Notice tone="warning" title="Mirror not yet ready">
                    {status.data.message}
                  </Notice>
                ) : null}

                <KeyValueList
                  items={[
                    {
                      term: "Configured",
                      value: status.data.configured ? "Yes" : "No",
                    },
                    {
                      term: "Active snapshot",
                      value: status.data.snapshotId ? (
                        <span className="mono">{status.data.snapshotId}</span>
                      ) : (
                        "None imported yet"
                      ),
                    },
                    {
                      term: "Last import",
                      value: status.data.importedAt
                        ? formatIsoDateTime(status.data.importedAt)
                        : "Never",
                    },
                    {
                      term: "Downloaded archives",
                      value: status.data.keepArchives
                        ? "Kept after import (MELODEE_MUSICBRAINZ_KEEP_ARCHIVES=true)"
                        : "Deleted automatically after successful import",
                    },
                  ]}
                />
              </Panel>

              {status.data.counts ? (
                <Panel
                  title="Imported table statistics"
                  icon={<IconDatabase size={17} />}
                >
                  <KeyValueList
                    items={[
                      {
                        term: "Artists",
                        value: formatCount(status.data.counts.artists),
                      },
                      {
                        term: "Releases",
                        value: formatCount(status.data.counts.releases),
                      },
                      {
                        term: "Release groups",
                        value: formatCount(status.data.counts.releaseGroups),
                      },
                      {
                        term: "Tracks",
                        value: formatCount(status.data.counts.tracks),
                      },
                      {
                        term: "Release covers (CAA)",
                        value: formatCount(status.data.counts.releaseCovers),
                      },
                      {
                        term: "Release-group covers (CAA)",
                        value: formatCount(status.data.counts.releaseGroupCovers),
                      },
                      {
                        term: "Artist Wikidata links",
                        value: formatCount(status.data.counts.artistWikidata),
                      },
                    ]}
                  />
                </Panel>
              ) : null}
            </div>

            <aside className="stack" aria-label="Import controls">
              {status.data.activeJob ? (
                <Panel
                  title="Active import job"
                  actions={
                    <StatusPill
                      tone={jobStatus(status.data.activeJob.state).tone}
                      label={jobStatus(status.data.activeJob.state).label}
                    />
                  }
                >
                  <div className="stack-sm">
                    <KeyValueList
                      items={[
                        {
                          term: "Job ID",
                          value: (
                            <span className="mono">{status.data.activeJob.jobId}</span>
                          ),
                        },
                        {
                          term: "Stage",
                          value: status.data.activeJob.phase
                            ? humanizeToken(status.data.activeJob.phase)
                            : "Waiting for worker",
                        },
                        {
                          term: "Started / queued",
                          value: formatIsoDateTime(status.data.activeJob.createdAt),
                        },
                      ]}
                    />
                    {activePercent !== null ? (
                      <Progress
                        value={activePercent}
                        aria-label="MusicBrainz sync progress"
                      />
                    ) : null}
                    <div className="button-row">
                      <LinkButton
                        to={`/operations/jobs/${status.data.activeJob.jobId}`}
                      >
                        Inspect job
                      </LinkButton>
                    </div>
                  </div>
                </Panel>
              ) : null}

              <Panel title="Trigger import" icon={<IconUpload size={17} />}>
                <div className="stack-sm">
                  <p className="muted small">
                    Downloads the latest MetaBrainz full-export and Cover Art Archive
                    dumps, imports them into a staging schema, atomically swaps{" "}
                    <code className="mono">mb_live</code>, and removes the downloaded
                    archives after success.
                  </p>
                  <div className="field">
                    <label htmlFor="mb-snapshot-override">Snapshot ID (optional)</label>
                    <TextInput
                      id="mb-snapshot-override"
                      value={snapshotOverride}
                      onChange={(event) =>
                        setSnapshotOverride(event.currentTarget.value)
                      }
                      placeholder="Leave blank for LATEST"
                      disabled={
                        !status.data.configured ||
                        !canTriggerSync ||
                        syncMutation.pending
                      }
                    />
                    <small>
                      Leave empty to resolve MetaBrainz&apos;s{" "}
                      <code className="mono">LATEST</code> snapshot automatically.
                    </small>
                  </div>
                  <Checkbox
                    label="Force re-import even if this snapshot is already loaded"
                    checked={force}
                    onChange={(event) => setForce(event.currentTarget.checked)}
                    disabled={
                      !status.data.configured || !canTriggerSync || syncMutation.pending
                    }
                  />
                  {syncMutation.error ? (
                    <MutationError error={syncMutation.error} />
                  ) : null}
                  {!canTriggerSync ? (
                    <Notice tone="info" title="Permission required">
                      Triggering a MusicBrainz import requires the{" "}
                      <code className="mono">admin_jobs</code> capability.
                    </Notice>
                  ) : null}
                  <div className="button-row">
                    <Button
                      variant="primary"
                      icon={<IconUpload size={15} />}
                      pending={syncMutation.pending}
                      disabled={
                        !status.data.configured ||
                        !canTriggerSync ||
                        Boolean(status.data.activeJob)
                      }
                      onClick={async () => {
                        const result = await syncMutation.run({
                          force,
                          snapshot: snapshotOverride.trim() || null,
                        });
                        if (result) {
                          notify({
                            tone: "success",
                            title: result.alreadyActive
                              ? "Sync already running"
                              : "MusicBrainz sync queued",
                            message: `Job ${result.jobId} (${result.state})`,
                          });
                          status.reload();
                        }
                      }}
                    >
                      {status.data.activeJob
                        ? "Import in progress"
                        : status.data.ready
                          ? "Trigger reimport"
                          : "Start initial import"}
                    </Button>
                  </div>
                </div>
              </Panel>
            </aside>
          </div>
        ) : null}
      </AsyncBoundary>
    </>
  );
}
