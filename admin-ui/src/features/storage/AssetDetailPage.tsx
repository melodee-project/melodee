import { useState } from "react";
import { useLocation, useNavigate, useParams, useSearchParams } from "react-router";
import { Select } from "@mantine/core";
import {
  IconAlertTriangle,
  IconDatabase,
  IconArrowsLeftRight,
  IconShield,
} from "@tabler/icons-react";
import {
  enqueueStorageMove,
  listStorageAssets,
  listStorageVolumes,
  quarantineAsset,
  releaseAssetQuarantine,
} from "../../api/endpoints";
import type { StorageAsset } from "../../api/types";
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
import { ForbiddenState, MutationError } from "../../design-system/AsyncBoundary";
import { LinkButton } from "../../design-system/Button";
import { ConfirmDialog } from "../../design-system/ConfirmDialog";
import { formatBytes, formatDateTime, humanizeToken } from "../../shared/format";
import { assetStatus, volumeStatus } from "../../shared/status";

function AssetView({ asset }: { asset: StorageAsset }) {
  return (
    <KeyValueList
      items={[
        { term: "Asset id", value: <span className="mono-block">{asset.id}</span> },
        {
          term: "Canonical Track",
          value: (
            <LinkButton to={`/library/tracks/${asset.trackId}`} variant="ghost">
              {asset.trackId}
            </LinkButton>
          ),
        },
        { term: "Media format", value: humanizeToken(asset.mediaFormat) },
        { term: "Byte size", value: formatBytes(asset.byteSize) },
        {
          term: "Duration",
          value:
            asset.durationMs != null ? `${Math.round(asset.durationMs / 1000)} s` : "—",
        },
        {
          term: "Sample rate",
          value: asset.sampleRateHz ? `${asset.sampleRateHz} Hz` : "—",
        },
        { term: "Channels", value: asset.channelCount ?? "—" },
        {
          term: "Bitrate",
          value: asset.bitrateKbps ? `${asset.bitrateKbps} kbps` : "—",
        },
        {
          term: "Digest",
          value: (
            <span className="mono-block">
              {asset.digestAlgorithm}:{asset.contentDigest}
            </span>
          ),
        },
        {
          term: "Lifecycle",
          value: <StatusPill {...assetStatus(asset.lifecycleState)} />,
        },
        { term: "Location state", value: asset.locationState ?? "—" },
        {
          term: "Relative path",
          value: <span className="mono-block">{asset.relativePath ?? "—"}</span>,
        },
        { term: "Preferred", value: asset.preferred ? "Yes" : "No" },
        { term: "Available", value: asset.available ? "Yes" : "No" },
        { term: "Quarantined", value: asset.quarantined ? "Yes" : "No" },
        { term: "Locked", value: asset.locked ? "Yes" : "No" },
        {
          term: "Verified",
          value: asset.verifiedAtMs ? formatDateTime(asset.verifiedAtMs) : "—",
        },
      ]}
    />
  );
}

export function AssetDetailPage() {
  const { assetId = "" } = useParams();
  const location = useLocation();
  const navigate = useNavigate();
  const [params, setParams] = useSearchParams();
  const action = params.get("action");
  usePageTitle("Storage asset");
  const capabilities = useCapabilities();
  const storageDenied = capabilities.check("admin_storage") === "denied";
  const { notify } = useToast();

  const initial = (location.state as { asset?: StorageAsset } | null)?.asset;
  const [seed] = useState<StorageAsset | null>(
    initial && initial.id === assetId ? initial : null,
  );
  const inventory = useApiResource(
    (signal) => listStorageAssets(100, null, {}, signal),
    "asset-detail-inventory",
    { enabled: seed === null && !storageDenied },
  );
  const volumes = useApiResource(
    (signal) => listStorageVolumes(signal),
    "asset-detail-volumes",
  );
  const asset =
    seed ?? inventory.data?.items.find((item) => item.id === assetId) ?? null;

  const [targetVolume, setTargetVolume] = useState<string | null>(null);
  const move = useMutation((target: string) => enqueueStorageMove(assetId, target));
  const quarantine = useMutation(() => quarantineAsset(assetId));
  const release = useMutation(() => releaseAssetQuarantine(assetId));

  const closeAction = () => {
    const next = new URLSearchParams(params);
    next.delete("action");
    setParams(next, { replace: true });
    setTargetVolume(null);
    move.reset();
    quarantine.reset();
    release.reset();
  };
  const reloadAll = () => {
    inventory.reload();
    volumes.reload();
  };

  return (
    <>
      <PageHeader
        title={asset ? `${humanizeToken(asset.mediaFormat)} asset` : "Storage asset"}
        eyebrow="Physical media"
        description={<span className="mono">{assetId}</span>}
        actions={
          <>
            <LinkButton to="/storage/assets">Back to Assets</LinkButton>
            {asset && !asset.quarantined ? (
              <LinkButton
                to={`/storage/assets/${assetId}?action=quarantine`}
                variant="danger"
                icon={<IconShield size={15} />}
              >
                Quarantine
              </LinkButton>
            ) : null}
            {asset?.quarantined ? (
              <LinkButton
                to={`/storage/assets/${assetId}?action=release`}
                icon={<IconShield size={15} />}
              >
                Release quarantine
              </LinkButton>
            ) : null}
            {asset ? (
              <LinkButton
                to={`/storage/assets/${assetId}?action=move`}
                icon={<IconArrowsLeftRight size={15} />}
              >
                Queue move
              </LinkButton>
            ) : null}
          </>
        }
      />

      {storageDenied ? (
        <ForbiddenState capability="admin_storage" retry={inventory.reload} />
      ) : (
        <>
          {!asset ? (
            <Notice tone="warning" title="Asset detail could not be rehydrated">
              The pinned API publishes no asset GET and no asset-id inventory filter.
              This page can rehydrate from a selected inventory row or from the first
              bounded inventory page. This identifier was not present, so no asset is
              displayed rather than guessed.
            </Notice>
          ) : null}
          <div className="split">
            <Panel title="Asset attributes" icon={<IconDatabase size={17} />}>
              {asset ? (
                <AssetView asset={asset} />
              ) : (
                <div className="inspector-empty">No asset attributes available.</div>
              )}
            </Panel>
            <div className="stack">
              <Panel title="Actions">
                <div className="stack-sm">
                  <LinkButton to={`/storage/assets/${assetId}?action=move`}>
                    Queue cross-volume move
                  </LinkButton>
                  {asset?.quarantined ? (
                    <LinkButton to={`/storage/assets/${assetId}?action=release`}>
                      Release quarantine
                    </LinkButton>
                  ) : (
                    <LinkButton to={`/storage/assets/${assetId}?action=quarantine`}>
                      Quarantine asset
                    </LinkButton>
                  )}
                  {asset ? (
                    <LinkButton to={`/library/tracks/${asset.trackId}`}>
                      Open canonical Track
                    </LinkButton>
                  ) : null}
                </div>
              </Panel>
              <Notice tone="info" title="No file deletion or direct move">
                This UI does not delete files. Cross-volume movement is queued as a
                durable job and returns a job id; the UI does not optimistically report
                that the move happened.
              </Notice>
              <Panel title="Location" icon={<IconDatabase size={17} />}>
                <p className="muted-block">
                  The relative path is safe server-relative metadata. Private mount
                  paths are not displayed. Availability reflects database/location
                  state, not a live filesystem probe.
                </p>
              </Panel>
            </div>
          </div>
        </>
      )}

      <ConfirmDialog
        opened={action === "move"}
        title="Queue a cross-volume asset move"
        intro="The server will create a durable move job that copies, verifies, switches and reclaims the old location. The move is not complete when the job is queued."
        entity={{ label: "Asset", value: assetId }}
        confirmLabel="Queue move job"
        pending={move.pending}
        error={move.error}
        onCancel={closeAction}
        onConfirm={async () => {
          if (!targetVolume || !asset) return;
          const result = await move.run(targetVolume);
          if (result) {
            notify({
              tone: "success",
              title: "Move queued",
              message: `Job ${result.jobId} is ${result.state}.`,
            });
            closeAction();
            navigate(`/operations/jobs/${result.jobId}`);
          }
        }}
        onResolveConflict={reloadAll}
      >
        <div className="field">
          <label htmlFor="move-target">
            Target volume <span className="field-required">*</span>
          </label>
          <Select
            id="move-target"
            data={(volumes.data ?? [])
              .filter(
                (volume) =>
                  volume.id !== asset?.storageVolumeId && volume.status === "active",
              )
              .map((volume) => ({
                value: volume.id,
                label: `${volume.name} · ${volumeStatus(volume.status).label}`,
              }))}
            value={targetVolume}
            onChange={setTargetVolume}
            placeholder="Select a distinct active volume"
            nothingFoundMessage="No distinct active volume"
          />
          <small>
            A compatible target must be distinct from the source volume and active.
          </small>
        </div>
      </ConfirmDialog>

      <ConfirmDialog
        opened={action === "quarantine"}
        title="Quarantine this asset"
        intro="Quarantine restricts availability of this physical asset. The server reports the resulting availability; the UI does not keep the asset available optimistically."
        entity={{ label: "Asset", value: assetId }}
        consequence="The Track may become unavailable if this was its preferred playable asset. Quarantine does not delete the file."
        confirmLabel="Quarantine asset"
        destructive
        pending={quarantine.pending}
        error={quarantine.error}
        onCancel={closeAction}
        onConfirm={async () => {
          const result = await quarantine.run();
          if (result !== null) {
            notify({
              tone: "success",
              title: "Asset quarantined",
              message: "Re-read availability before relying on the Track.",
            });
            closeAction();
            reloadAll();
          }
        }}
        onResolveConflict={reloadAll}
      />

      <ConfirmDialog
        opened={action === "release"}
        title="Release quarantine"
        intro="Release the quarantine restriction on this asset. Availability is not guaranteed and must be re-read from the server."
        entity={{ label: "Asset", value: assetId }}
        confirmLabel="Release quarantine"
        pending={release.pending}
        error={release.error}
        onCancel={closeAction}
        onConfirm={async () => {
          const result = await release.run();
          if (result !== null) {
            notify({
              tone: "success",
              title: "Quarantine released",
              message: "Availability was not assumed; the asset was re-read.",
            });
            closeAction();
            reloadAll();
          }
        }}
        onResolveConflict={reloadAll}
      />

      {inventory.error ? (
        <MutationError error={inventory.error} onReRead={inventory.reload} />
      ) : null}
      {action && !asset ? (
        <Notice
          tone="warning"
          icon={<IconAlertTriangle size={16} />}
          title="Action disabled"
        >
          The asset is not available for a move or quarantine because its inventory row
          could not be rehydrated.
        </Notice>
      ) : null}
    </>
  );
}
