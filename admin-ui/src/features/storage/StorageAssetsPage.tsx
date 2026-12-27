import { useState } from "react";
import { NavLink, useNavigate } from "react-router";
import { Select, TextInput } from "@mantine/core";
import { IconDatabase, IconRefresh } from "@tabler/icons-react";
import { listStorageAssets, listStorageVolumes } from "../../api/endpoints";
import type { StorageAsset } from "../../api/types";
import { useApiResource } from "../../shared/useApiResource";
import { useListNavigation } from "../../shared/useListNavigation";
import { usePageTitle } from "../../shared/usePageTitle";
import { formatBytes, humanizeToken } from "../../shared/format";
import {
  PageHeader,
  Panel,
  StatusPill,
  KeyValueList,
} from "../../design-system/layout";
import {
  AsyncBoundary,
  ForbiddenState,
  EmptyState,
} from "../../design-system/AsyncBoundary";
import { DataTable, type Column } from "../../design-system/DataTable";
import { CursorFooter } from "../../design-system/Pagination";
import { Button, LinkButton } from "../../design-system/Button";
import { assetStatus } from "../../shared/status";
import { useCapabilities } from "../capabilities/CapabilitiesProvider";

const UUID = /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i;

const COLUMNS = (
  volumeName: (id: string | null | undefined) => string,
): ReadonlyArray<Column<StorageAsset>> => [
  {
    key: "id",
    header: "Asset",
    render: (asset) => (
      <NavLink to={`/storage/assets/${asset.id}`} state={{ asset }} className="id-cell">
        {asset.id.slice(0, 8)}
      </NavLink>
    ),
  },
  {
    key: "track",
    header: "Track",
    render: (asset) => (
      <NavLink to={`/library/tracks/${asset.trackId}`} className="mono">
        {asset.trackId.slice(0, 8)}
      </NavLink>
    ),
  },
  {
    key: "format",
    header: "Format",
    render: (asset) => humanizeToken(asset.mediaFormat),
  },
  {
    key: "volume",
    header: "Volume",
    render: (asset) => volumeName(asset.storageVolumeId),
  },
  {
    key: "bytes",
    header: "Bytes",
    numeric: true,
    render: (asset) => formatBytes(asset.byteSize),
  },
  {
    key: "state",
    header: "Lifecycle",
    render: (asset) => {
      const status = assetStatus(asset.lifecycleState);
      return (
        <StatusPill tone={status.tone} label={status.label} tooltip={status.tooltip} />
      );
    },
  },
  {
    key: "flags",
    header: "Flags",
    render: (asset) => (
      <span className="button-row" style={{ gap: 4 }}>
        {asset.preferred ? <span className="status primary">Preferred</span> : null}
        {asset.quarantined ? <span className="status danger">Quarantined</span> : null}
        {asset.locked ? <span className="status neutral">Locked</span> : null}
        {!asset.available ? <span className="status danger">Unavailable</span> : null}
      </span>
    ),
  },
  {
    key: "path",
    header: "Relative path",
    render: (asset) => <span className="mono">{asset.relativePath ?? "—"}</span>,
  },
];

export function StorageAssetsPage() {
  usePageTitle("Storage · Assets");
  const navigate = useNavigate();
  const capabilities = useCapabilities();
  const storageDenied = capabilities.check("admin_storage") === "denied";
  const navigation = useListNavigation();
  const [trackInput, setTrackInput] = useState(navigation.params.get("track") ?? "");
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const volumes = useApiResource(
    (signal) => listStorageVolumes(signal),
    "asset-volumes",
  );
  const volume = navigation.params.get("volume") ?? undefined;
  const availability = navigation.params.get("availability") ?? undefined;
  const format = navigation.params.get("format") ?? undefined;
  const integrity = navigation.params.get("integrity") ?? undefined;
  const preferred = navigation.params.get("preferred") === "true";
  const quarantined = navigation.params.get("quarantined") === "true";
  const locked = navigation.params.get("locked") === "true";
  const track = navigation.params.get("track") ?? undefined;
  const assets = useApiResource(
    (signal) =>
      listStorageAssets(
        navigation.limit,
        navigation.cursor,
        {
          ...(volume ? { volume } : {}),
          ...(availability ? { availability } : {}),
          ...(format ? { format } : {}),
          ...(integrity ? { integrity } : {}),
          ...(preferred ? { preferred: true } : {}),
          ...(quarantined ? { quarantined: true } : {}),
          ...(locked ? { locked: true } : {}),
          ...(track ? { track } : {}),
        },
        signal,
      ),
    `assets:${navigation.limit}:${navigation.cursor ?? ""}:${volume ?? ""}:${availability ?? ""}:${format ?? ""}:${integrity ?? ""}:${preferred}:${quarantined}:${locked}:${track ?? ""}`,
    { keepPreviousData: true },
  );
  const selected =
    (assets.data?.items ?? []).find((asset) => asset.id === selectedId) ?? null;
  const volumeName = (id: string | null | undefined) =>
    volumes.data?.find((item) => item.id === id)?.name ?? (id ? id.slice(0, 8) : "—");

  return (
    <>
      <PageHeader
        title="Storage Assets"
        description="Find preferred, quarantined, locked and unavailable physical media assets. Asset identity is separate from the canonical Track identity."
        actions={
          <>
            <Button
              icon={<IconRefresh size={15} />}
              onClick={assets.reload}
              pending={assets.refreshing}
            >
              Refresh
            </Button>
            <LinkButton to="/storage/volumes">Volumes</LinkButton>
          </>
        }
      />
      {storageDenied ? (
        <ForbiddenState capability="admin_storage" retry={assets.reload} />
      ) : (
        <>
          <div className="toolbar">
            <div className="field" style={{ marginBottom: 0, minWidth: 200 }}>
              <label htmlFor="asset-volume">Volume</label>
              <Select
                id="asset-volume"
                value={volume ?? null}
                placeholder="All volumes"
                clearable
                data={(volumes.data ?? []).map((item) => ({
                  value: item.id,
                  label: item.name,
                }))}
                onChange={(value) => navigation.setFilter("volume", value)}
              />
            </div>
            <div className="field" style={{ marginBottom: 0, minWidth: 160 }}>
              <label htmlFor="asset-availability">Availability</label>
              <Select
                id="asset-availability"
                value={availability ?? null}
                placeholder="Any"
                clearable
                data={["available", "quarantined", "unavailable"].map((value) => ({
                  value,
                  label: humanizeToken(value),
                }))}
                onChange={(value) => navigation.setFilter("availability", value)}
              />
            </div>
            <div className="field" style={{ marginBottom: 0, minWidth: 140 }}>
              <label htmlFor="asset-format">Format</label>
              <TextInput
                id="asset-format"
                value={format ?? ""}
                onChange={(event) =>
                  navigation.setFilter("format", event.currentTarget.value || null)
                }
                placeholder="e.g. flac"
              />
            </div>
            <div className="inline-fields">
              <label className="checkline" style={{ marginBottom: 0 }}>
                <input
                  type="checkbox"
                  checked={preferred}
                  onChange={(event) =>
                    navigation.setFilter(
                      "preferred",
                      event.target.checked ? "true" : null,
                    )
                  }
                />{" "}
                Preferred
              </label>
              <label className="checkline" style={{ marginBottom: 0 }}>
                <input
                  type="checkbox"
                  checked={quarantined}
                  onChange={(event) =>
                    navigation.setFilter(
                      "quarantined",
                      event.target.checked ? "true" : null,
                    )
                  }
                />{" "}
                Quarantined
              </label>
              <label className="checkline" style={{ marginBottom: 0 }}>
                <input
                  type="checkbox"
                  checked={locked}
                  onChange={(event) =>
                    navigation.setFilter("locked", event.target.checked ? "true" : null)
                  }
                />{" "}
                Locked
              </label>
            </div>
            <div className="field" style={{ marginBottom: 0, minWidth: 220 }}>
              <label htmlFor="asset-track">Track id</label>
              <div className="inline-fields">
                <TextInput
                  id="asset-track"
                  value={trackInput}
                  onChange={(event) => setTrackInput(event.currentTarget.value)}
                  placeholder="Track UUID"
                />
                <Button
                  onClick={() =>
                    navigation.setFilter(
                      "track",
                      UUID.test(trackInput) ? trackInput : null,
                    )
                  }
                >
                  Apply
                </Button>
              </div>
            </div>
            <Button
              variant="ghost"
              onClick={() => {
                setTrackInput("");
                navigation.reset([
                  "volume",
                  "availability",
                  "format",
                  "integrity",
                  "preferred",
                  "quarantined",
                  "locked",
                  "track",
                ]);
              }}
            >
              Reset
            </Button>
          </div>

          <div className="split">
            <Panel title="Assets" icon={<IconDatabase size={17} />} flush>
              <AsyncBoundary
                status={assets.status}
                error={assets.error}
                data={assets.data}
                onRetry={assets.reload}
                isEmpty={
                  (assets.data?.items.length ?? 0) === 0 && assets.status === "ready"
                }
                emptyTitle="No matching assets"
                emptyBody="No physical media asset matched the supported server filters."
                forbiddenCapability="admin_storage"
                stale={assets.stale}
                updatedAt={assets.updatedAt}
              >
                <DataTable
                  rows={assets.data?.items ?? []}
                  columns={COLUMNS(volumeName)}
                  rowKey={(asset) => asset.id}
                  caption="Physical media assets returned by the cursor page"
                  selectedKey={selectedId}
                  onSelect={(asset) => setSelectedId(asset.id)}
                  onOpen={(asset) =>
                    navigate(`/storage/assets/${asset.id}`, { state: { asset } })
                  }
                  minWidth={1080}
                  empty={<EmptyState title="No matching assets" />}
                  footer={
                    <CursorFooter
                      pageSize={navigation.limit}
                      onPageSize={navigation.setLimit}
                      hasPrevious={navigation.hasPrevious}
                      hasNext={Boolean(assets.data?.nextCursor)}
                      onPrevious={navigation.previous}
                      onNext={() => {
                        const next = assets.data?.nextCursor;
                        if (next) navigation.next(next);
                      }}
                      busy={assets.refreshing}
                      shown={assets.data?.items.length ?? 0}
                      coverage="Cursor page; no total is returned"
                    />
                  }
                />
              </AsyncBoundary>
            </Panel>

            <Panel title="Asset inspector" className="inspector">
              {selected ? (
                <>
                  <div className="detail-hero">
                    <div>
                      <h2>{humanizeToken(selected.mediaFormat)} asset</h2>
                      <div className="hero-meta">
                        <span className="mono">{selected.id}</span>
                        <StatusPill {...assetStatus(selected.lifecycleState)} />
                      </div>
                    </div>
                  </div>
                  <KeyValueList
                    items={[
                      {
                        term: "Track",
                        value: <span className="mono-block">{selected.trackId}</span>,
                      },
                      { term: "Volume", value: volumeName(selected.storageVolumeId) },
                      { term: "Bytes", value: formatBytes(selected.byteSize) },
                      { term: "Format", value: humanizeToken(selected.mediaFormat) },
                      { term: "Location state", value: selected.locationState ?? "—" },
                      { term: "Preferred", value: selected.preferred ? "Yes" : "No" },
                      { term: "Available", value: selected.available ? "Yes" : "No" },
                      { term: "Locked", value: selected.locked ? "Yes" : "No" },
                      {
                        term: "Relative path",
                        value: (
                          <span className="mono-block">
                            {selected.relativePath ?? "—"}
                          </span>
                        ),
                      },
                    ]}
                  />
                  <div className="inspector-actions">
                    <LinkButton
                      to={`/storage/assets/${selected.id}`}
                      state={{ asset: selected }}
                      variant="primary"
                    >
                      Open asset
                    </LinkButton>
                    <LinkButton to={`/library/tracks/${selected.trackId}`}>
                      Open Track
                    </LinkButton>
                  </div>
                </>
              ) : (
                <div className="inspector-empty">
                  Select an asset to inspect its physical attributes and lifecycle.
                  Asset identity is not Track identity.
                </div>
              )}
            </Panel>
          </div>
          <p className="subtle tiny">
            Filters are the exact supported query parameters: volume, format,
            availability, integrity, preferred, quarantined, locked, track and creation
            range. No file delete is offered.
          </p>
        </>
      )}
    </>
  );
}
