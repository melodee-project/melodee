import { useState } from "react";
import { useParams } from "react-router";
import { NumberInput, Select } from "@mantine/core";
import { IconCheck, IconDatabase, IconRefresh } from "@tabler/icons-react";
import { getStorageVolume, updateStorageVolume } from "../../api/endpoints";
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
import { formatBytes, formatCount } from "../../shared/format";
import { volumeStatus } from "../../shared/status";

const STATUSES = ["active", "locked", "missing"] as const;

export function VolumeEditorPage() {
  const { volumeId = "" } = useParams();
  usePageTitle("Volume editor");
  const capabilities = useCapabilities();
  const storageDenied = capabilities.check("admin_storage") === "denied";
  const detail = useApiResource(
    (signal) => getStorageVolume(volumeId, signal),
    `volume-editor:${volumeId}`,
  );
  const volume = detail.data ?? null;
  const [status, setStatus] = useState<string | null>(null);
  const [priority, setPriority] = useState<number | null>(null);
  const [minFreeBytes, setMinFreeBytes] = useState<number | null>(null);
  const mutation = useMutation(updateStorageVolume);
  const { notify } = useToast();

  const effectiveStatus = status ?? volume?.status ?? "active";
  const effectivePriority = priority ?? volume?.priority ?? 0;
  const effectiveMinFree = minFreeBytes ?? volume?.minFreeBytes ?? 0;
  const changed =
    volume !== null &&
    (effectiveStatus !== volume.status ||
      effectivePriority !== volume.priority ||
      effectiveMinFree !== volume.minFreeBytes);

  return (
    <>
      <PageHeader
        title={volume ? `Volume · ${volume.name}` : "Volume editor"}
        eyebrow="Storage"
        description={<span className="mono">{volumeId}</span>}
        actions={
          <>
            <Button
              icon={<IconRefresh size={15} />}
              onClick={detail.reload}
              pending={detail.refreshing}
            >
              Refresh
            </Button>
            <LinkButton to="/storage/volumes">Back to Volumes</LinkButton>
          </>
        }
      />
      {storageDenied ? (
        <ForbiddenState capability="admin_storage" retry={detail.reload} />
      ) : (
        <AsyncBoundary
          status={detail.status}
          error={detail.error}
          data={detail.data}
          onRetry={detail.reload}
          forbiddenCapability="admin_storage"
        >
          {volume ? (
            <div className="split">
              <Panel title="Placement controls" icon={<IconDatabase size={17} />}>
                <KeyValueList
                  items={[
                    {
                      term: "Volume id",
                      value: <span className="mono-block">{volume.id}</span>,
                    },
                    { term: "Volume", value: volume.name },
                    { term: "Kind", value: volume.kind },
                    {
                      term: "Current status",
                      value: <StatusPill {...volumeStatus(volume.status)} />,
                    },
                    { term: "Owner epoch", value: volume.ownerEpoch },
                    { term: "Priority", value: volume.priority },
                    {
                      term: "Minimum free bytes",
                      value: `${formatCount(volume.minFreeBytes)} (${formatBytes(volume.minFreeBytes)})`,
                    },
                    {
                      term: "Mount path",
                      value: <span className="mono-block">{volume.mountPath}</span>,
                    },
                    {
                      term: "Stored locations",
                      value: formatCount(volume.inventory.locations),
                    },
                    {
                      term: "Location bytes",
                      value: `${formatCount(volume.inventory.bytes)} (${formatBytes(volume.inventory.bytes)})`,
                    },
                    {
                      term: "Location states",
                      value: `${formatCount(volume.inventory.verified)} verified · ${formatCount(volume.inventory.published)} published · ${formatCount(volume.inventory.staged)} staged · ${formatCount(volume.inventory.failed)} failed`,
                    },
                  ]}
                />
                <div className="form-grid" style={{ marginTop: 16 }}>
                  <div className="field">
                    <label htmlFor="volume-status">
                      Status <span className="field-required">*</span>
                    </label>
                    <Select
                      id="volume-status"
                      data={STATUSES.map((value) => ({ value, label: value }))}
                      value={effectiveStatus}
                      onChange={(value) => setStatus(value ?? effectiveStatus)}
                      allowDeselect={false}
                    />
                    <small>
                      Exact server status values. “locked” refuses new writes; “missing”
                      means the volume is absent and no local fallback is used.
                    </small>
                  </div>
                  <div className="field">
                    <label htmlFor="volume-priority">
                      Priority <span className="field-required">*</span>
                    </label>
                    <NumberInput
                      id="volume-priority"
                      min={0}
                      max={1000}
                      value={effectivePriority}
                      onChange={(value) => setPriority(Number(value) || 0)}
                    />
                    <small>
                      Higher priority indicates a preferred publication target.
                    </small>
                  </div>
                  <div className="field">
                    <label htmlFor="volume-minfree">Minimum free bytes</label>
                    <NumberInput
                      id="volume-minfree"
                      min={0}
                      max={Number.MAX_SAFE_INTEGER}
                      value={effectiveMinFree}
                      onChange={(value) => setMinFreeBytes(Number(value) || 0)}
                    />
                    <small>
                      Displayed as {formatBytes(effectiveMinFree)}. This is a policy
                      reserve, not measured free space.
                    </small>
                  </div>
                </div>
                {effectiveStatus !== volume.status ? (
                  <Notice tone="warning" title="Status change consequence">
                    Changing the status affects whether the server accepts new
                    publication on this volume. Existing assets are not moved or deleted
                    by this update.
                  </Notice>
                ) : null}
                {mutation.error ? (
                  <MutationError error={mutation.error} onReRead={detail.reload} />
                ) : null}
                <div className="button-row" style={{ marginTop: 12 }}>
                  <LinkButton
                    to={`/storage/assets?volume=${encodeURIComponent(volume.id)}`}
                  >
                    Assets on this volume
                  </LinkButton>
                  <Button
                    variant="primary"
                    icon={<IconCheck size={15} />}
                    pending={mutation.pending}
                    disabled={!changed}
                    onClick={async () => {
                      if (!volume) return;
                      const result = await mutation.run(volume.id, {
                        status: effectiveStatus,
                        priority: effectivePriority,
                        minFreeBytes: effectiveMinFree,
                        expectedOwnerEpoch: volume.ownerEpoch,
                      });
                      if (result) {
                        notify({
                          tone: "success",
                          title: "Volume updated",
                          message: `Owner epoch ${result.ownerEpoch}.`,
                        });
                        detail.reload();
                      }
                    }}
                  >
                    Save placement policy
                  </Button>
                  <Button
                    onClick={() => {
                      setStatus(null);
                      setPriority(null);
                      setMinFreeBytes(null);
                    }}
                  >
                    Reset draft
                  </Button>
                </div>
                <p className="form-note">
                  The mount path cannot be changed from this UI. Updates send the exact{" "}
                  <span className="mono">expectedOwnerEpoch</span> read above; a 409
                  means the volume changed.
                </p>
              </Panel>
              <div className="stack">
                <Panel title="Volume facts">
                  <KeyValueList
                    items={[
                      {
                        term: "Volume id",
                        value: <span className="mono-block">{volume.id}</span>,
                      },
                      { term: "Priority", value: formatCount(volume.priority) },
                      { term: "Minimum free", value: formatBytes(volume.minFreeBytes) },
                      { term: "Owner epoch", value: volume.ownerEpoch },
                    ]}
                  />
                </Panel>
                <Notice tone="info" title="Measured capacity is not inferred">
                  Minimum free bytes is the configured reserve. This page does not claim
                  a live free-space measurement; the storage report exposes only
                  returned byte accounting.
                </Notice>
                <LinkButton to={`/storage/assets?volume=${volume.id}`}>
                  View assets on this volume
                </LinkButton>
              </div>
            </div>
          ) : (
            <Notice tone="danger" title="Volume not found">
              No configured volume with this identifier was returned by{" "}
              <span className="mono">adminListStorageVolumes</span>.
            </Notice>
          )}
        </AsyncBoundary>
      )}
    </>
  );
}
