import { useState } from "react";
import { NavLink, useNavigate } from "react-router";
import { IconDatabase, IconRefresh } from "@tabler/icons-react";
import { listStorageVolumes } from "../../api/endpoints";
import type { StorageVolume } from "../../api/types";
import { useApiResource } from "../../shared/useApiResource";
import { usePageTitle } from "../../shared/usePageTitle";
import {
  PageHeader,
  Panel,
  StatusPill,
  KeyValueList,
  Notice,
} from "../../design-system/layout";
import {
  AsyncBoundary,
  ForbiddenState,
  EmptyState,
} from "../../design-system/AsyncBoundary";
import { DataTable, type Column } from "../../design-system/DataTable";
import { Button, LinkButton } from "../../design-system/Button";
import { formatBytes, formatCount } from "../../shared/format";
import { volumeStatus } from "../../shared/status";
import { useCapabilities } from "../capabilities/CapabilitiesProvider";

const COLUMNS: ReadonlyArray<Column<StorageVolume>> = [
  {
    key: "name",
    header: "Volume",
    render: (volume) => (
      <NavLink to={`/storage/volumes/${volume.id}`} className="row-strong">
        {volume.name}
      </NavLink>
    ),
  },
  { key: "kind", header: "Kind", render: (volume) => volume.kind },
  {
    key: "status",
    header: "Status",
    render: (volume) => {
      const status = volumeStatus(volume.status);
      return (
        <StatusPill tone={status.tone} label={status.label} tooltip={status.tooltip} />
      );
    },
  },
  {
    key: "priority",
    header: "Priority",
    numeric: true,
    render: (volume) => volume.priority,
  },
  {
    key: "minfree",
    header: "Minimum free",
    numeric: true,
    render: (volume) => formatBytes(volume.minFreeBytes),
  },
  {
    key: "epoch",
    header: "Owner epoch",
    numeric: true,
    render: (volume) => volume.ownerEpoch,
  },
];

export function StorageVolumesPage() {
  usePageTitle("Storage · Volumes");
  const navigate = useNavigate();
  const capabilities = useCapabilities();
  const storageDenied = capabilities.check("admin_storage") === "denied";
  const volumes = useApiResource(
    (signal) => listStorageVolumes(signal),
    "storage-volumes",
  );
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const selected = volumes.data?.find((volume) => volume.id === selectedId) ?? null;

  return (
    <>
      <PageHeader
        title="Storage Locations"
        description="Inspect configured physical volumes, placement policy and available storage. Volume creation and mount management are out of band."
        actions={
          <>
            <Button
              icon={<IconRefresh size={15} />}
              onClick={volumes.reload}
              pending={volumes.refreshing}
            >
              Refresh
            </Button>
            <LinkButton to="/reports/storage">Storage report</LinkButton>
            <LinkButton to="/storage/assets">Assets</LinkButton>
          </>
        }
      />
      <Notice tone="info" title="Mount paths are not displayed">
        The API returns a mount path, but this UI deliberately does not render or copy
        private filesystem paths. Volume configuration happens out of band; this screen
        never mounts, creates or deletes a volume.
      </Notice>
      {storageDenied ? (
        <ForbiddenState capability="admin_storage" retry={volumes.reload} />
      ) : (
        <div className="split">
          <Panel title="Volumes" icon={<IconDatabase size={17} />} flush>
            <AsyncBoundary
              status={volumes.status}
              error={volumes.error}
              data={volumes.data}
              onRetry={volumes.reload}
              isEmpty={(volumes.data?.length ?? 0) === 0 && volumes.status === "ready"}
              emptyTitle="No storage volumes"
              emptyBody="No volume is configured. Configuration is out of band, not a stub action."
              forbiddenCapability="admin_storage"
              stale={volumes.stale}
              updatedAt={volumes.updatedAt}
            >
              <DataTable
                rows={volumes.data ?? []}
                columns={COLUMNS}
                rowKey={(volume) => volume.id}
                caption="Configured storage volumes"
                selectedKey={selectedId}
                onSelect={(volume) => setSelectedId(volume.id)}
                onOpen={(volume) => navigate(`/storage/volumes/${volume.id}`)}
                minWidth={760}
                empty={<EmptyState title="No storage volumes" />}
              />
            </AsyncBoundary>
          </Panel>
          <Panel title="Volume inspector" className="inspector">
            {selected ? (
              <>
                <div className="detail-hero">
                  <div>
                    <h2>{selected.name}</h2>
                    <div className="hero-meta">
                      <StatusPill {...volumeStatus(selected.status)} />
                      <span className="mono">{selected.id}</span>
                    </div>
                  </div>
                </div>
                <KeyValueList
                  items={[
                    { term: "Kind", value: selected.kind },
                    { term: "Priority", value: formatCount(selected.priority) },
                    { term: "Minimum free", value: formatBytes(selected.minFreeBytes) },
                    { term: "Owner epoch", value: selected.ownerEpoch },
                    {
                      term: "Mount path",
                      value: "Not displayed (private server path)",
                    },
                  ]}
                />
                <p className="muted-block">
                  Changing status, priority or minimum free space is a placement-policy
                  change. The editor uses the exact owner epoch for optimistic
                  concurrency.
                </p>
                <div className="inspector-actions">
                  <LinkButton to={`/storage/volumes/${selected.id}`} variant="primary">
                    Edit volume
                  </LinkButton>
                  <LinkButton to={`/storage/assets?volume=${selected.id}`}>
                    View assets
                  </LinkButton>
                </div>
              </>
            ) : (
              <div className="inspector-empty">
                Select a volume to inspect its control fields.
              </div>
            )}
          </Panel>
        </div>
      )}
    </>
  );
}
