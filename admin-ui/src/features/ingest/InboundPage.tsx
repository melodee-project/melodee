import { useState } from "react";
import { Select } from "@mantine/core";
import {
  IconArrowUp,
  IconFolder,
  IconRefresh,
  IconShieldCheck,
  IconUpload,
} from "@tabler/icons-react";
import {
  browseInbound,
  browseInboundReviews,
  listStorageVolumes,
} from "../../api/endpoints";
import type { InboundEntry } from "../../api/types";
import { useApiResource } from "../../shared/useApiResource";
import { useAutoRefresh } from "../../shared/useAutoRefresh";
import { useCapabilities } from "../capabilities/CapabilitiesProvider";
import { usePageTitle } from "../../shared/usePageTitle";
import {
  PageHeader,
  Panel,
  Notice,
  StatusPill,
  KeyValueList,
} from "../../design-system/layout";
import {
  AsyncBoundary,
  ForbiddenState,
  MutationError,
} from "../../design-system/AsyncBoundary";
import { DataTable, type Column } from "../../design-system/DataTable";
import { Button, LinkButton } from "../../design-system/Button";
import { formatBytes, formatCount, formatDateTime } from "../../shared/format";
import { jobStatus, volumeStatus } from "../../shared/status";
import { InboundReviewDialog } from "./InboundReviewDialog";
import { reviewReasonLabel } from "./reviewReasons";

function relativePathError(value: string): string | null {
  if (value.length > 1000) return "The relative path is longer than 1,000 characters.";
  if (value.startsWith("/"))
    return "Enter a path relative to the selected inbound volume, not an absolute path.";
  if (value.includes("\\"))
    return "Backslashes are not accepted in a server-relative path.";
  if (/[\p{Cc}]/u.test(value)) return "Control characters are not accepted.";
  const segments = value.split("/").filter(Boolean);
  if (segments.some((segment) => segment === ".." || segment === ".")) {
    return "Traversal segments (“..” or “.”) are not accepted.";
  }
  return null;
}

export function InboundPage() {
  usePageTitle("Inbound Storage Browser");
  const capabilities = useCapabilities();
  const storageDenied = capabilities.check("admin_storage") === "denied";
  const catalogDenied = capabilities.check("admin_catalog") === "denied";
  const [volumeId, setVolumeId] = useState<string | null>(null);
  const [path, setPath] = useState("");
  const [pathDraft, setPathDraft] = useState("");
  const [pathError, setPathError] = useState<string | null>(null);
  const [reviewTarget, setReviewTarget] = useState<{
    label: string;
    relativePath: string;
  } | null>(null);
  const volumes = useApiResource(
    (signal) => listStorageVolumes(signal),
    "inbound-volumes",
  );
  const selectedVolume = volumeId ?? volumes.data?.[0]?.id ?? "";
  const entries = useApiResource(
    (signal) => browseInbound(selectedVolume, path, 200, signal),
    `inbound:${selectedVolume}:${path}`,
    { enabled: Boolean(selectedVolume) && !storageDenied, keepPreviousData: true },
  );
  const reviewDiagnosticsEnabled =
    Boolean(selectedVolume) && !storageDenied && !catalogDenied;
  const reviewSummary = useApiResource(
    (signal) => browseInboundReviews(selectedVolume, path, 200, 100, signal),
    `inbound-reviews:${selectedVolume}:${path}`,
    { enabled: reviewDiagnosticsEnabled, keepPreviousData: true },
  );
  useAutoRefresh({
    enabled: Boolean(selectedVolume) && !storageDenied,
    intervalSeconds: 30,
    onRefresh: () => {
      entries.reload();
      if (reviewDiagnosticsEnabled) reviewSummary.reload();
    },
  });
  const currentReviewSummary = reviewSummary.data;

  const segments = path.split("/").filter(Boolean);
  const breadcrumb = [
    { label: "Inbound root", value: "" },
    ...segments.map((segment, index) => ({
      label: segment,
      value: segments.slice(0, index + 1).join("/"),
    })),
  ];

  const columns: ReadonlyArray<Column<InboundEntry>> = [
    {
      key: "name",
      header: "Name",
      render: (entry) =>
        entry.kind === "directory" ? (
          <button
            type="button"
            className="btn-link"
            onClick={() => {
              const next = path ? `${path}/${entry.name}` : entry.name;
              setPath(next);
              setPathDraft(next);
            }}
          >
            <IconFolder size={14} aria-hidden="true" /> {entry.name}
          </button>
        ) : (
          <span>{entry.name}</span>
        ),
    },
    { key: "kind", header: "Kind", render: (entry) => entry.kind },
    {
      key: "reviews",
      header: "Open reviews",
      render: (entry) => {
        if (!reviewDiagnosticsEnabled) {
          return <span className="subtle">—</span>;
        }
        if (!currentReviewSummary) {
          return (
            <span className="subtle">
              {reviewSummary.status === "loading" ? "Loading…" : "—"}
            </span>
          );
        }
        const summary = currentReviewSummary.entries.find(
          (candidate) => candidate.name === entry.name,
        );
        if (!summary || summary.openReviewCount === 0) {
          return <span className="subtle">None</span>;
        }
        const direct = summary.directOpenReviewCount > 0;
        const label = direct
          ? `${formatCount(summary.openReviewCount)} open`
          : `${formatCount(summary.openReviewCount)} inside`;
        const tooltip = summary.reasonCounts
          .map((reason) => `${reason.reasonCode}: ${formatCount(reason.count)}`)
          .join("; ");
        return (
          <button
            type="button"
            className="btn-link"
            aria-label={`View open reviews for ${entry.name}`}
            onClick={(event) => {
              event.stopPropagation();
              setReviewTarget({
                label: entry.name,
                relativePath: path ? `${path}/${entry.name}` : entry.name,
              });
            }}
          >
            <StatusPill
              tone={direct ? "danger" : "warning"}
              label={label}
              tooltip={tooltip || undefined}
            />
          </button>
        );
      },
    },
    {
      key: "size",
      header: "Size",
      numeric: true,
      render: (entry) => formatBytes(entry.size),
    },
    {
      key: "modified",
      header: "Modified",
      render: (entry) => formatDateTime(entry.modifiedAtMs),
    },
  ];

  return (
    <>
      <PageHeader
        title="Inbound Storage Browser"
        description="Browse one bounded directory on a configured inbound volume. Selecting a directory never enqueues ingestion automatically."
        actions={
          <>
            <Button
              icon={<IconRefresh size={15} />}
              onClick={entries.reload}
              pending={entries.refreshing}
            >
              Refresh
            </Button>
            <LinkButton to="/storage/volumes">Storage volumes</LinkButton>
          </>
        }
      />
      {storageDenied ? (
        <ForbiddenState capability="admin_storage" retry={volumes.reload} />
      ) : (
        <>
          <div className="toolbar">
            <div className="field" style={{ marginBottom: 0, minWidth: 240 }}>
              <label htmlFor="inbound-volume">Inbound volume</label>
              <Select
                id="inbound-volume"
                value={selectedVolume || null}
                placeholder="Select a volume"
                data={(volumes.data ?? []).map((volume) => ({
                  value: volume.id,
                  label: `${volume.name} · ${volume.status}`,
                }))}
                onChange={(value) => {
                  setVolumeId(value);
                  setPath("");
                  setPathDraft("");
                }}
                disabled={volumes.status !== "ready"}
              />
            </div>
            <div className="field" style={{ marginBottom: 0, flex: 2 }}>
              <label htmlFor="inbound-path">Relative path</label>
              <div className="inline-fields">
                <input
                  id="inbound-path"
                  value={pathDraft}
                  onChange={(event) => setPathDraft(event.target.value)}
                  placeholder="e.g. new-releases"
                  aria-invalid={pathError ? true : undefined}
                  style={{
                    minHeight: 36,
                    border: "1px solid var(--border-control)",
                    borderRadius: 6,
                    padding: "6px 8px",
                    background: "var(--surface)",
                    color: "var(--text)",
                    flex: 1,
                  }}
                />
                <Button
                  onClick={() => {
                    const error = relativePathError(pathDraft);
                    setPathError(error);
                    if (!error)
                      setPath(pathDraft.replace(/^\/*/, "").replace(/\/+$/, ""));
                  }}
                >
                  Go
                </Button>
              </div>
              {pathError ? (
                <span className="field-error" role="alert">
                  {pathError}
                </span>
              ) : null}
            </div>
          </div>
          {volumes.status === "ready" && volumes.data?.length === 0 ? (
            <Notice tone="warning" title="No storage volumes">
              No volume is configured. Volume creation and mount management are out of
              band.
            </Notice>
          ) : null}
          <div className="split">
            <Panel
              title="Directory"
              icon={<IconFolder size={17} />}
              flush
              actions={
                <>
                  <Button
                    icon={<IconArrowUp size={15} />}
                    disabled={path === ""}
                    onClick={() => {
                      const parent = segments.slice(0, -1).join("/");
                      setPath(parent);
                      setPathDraft(parent);
                    }}
                  >
                    Parent directory
                  </Button>
                  <Button
                    icon={<IconShieldCheck size={15} />}
                    disabled={!reviewDiagnosticsEnabled || !currentReviewSummary}
                    onClick={() =>
                      setReviewTarget({
                        label: path || "/",
                        relativePath: path,
                      })
                    }
                  >
                    Inspect diagnostics
                  </Button>
                  <LinkButton
                    to="/ingest/new"
                    variant="primary"
                    icon={<IconUpload size={15} />}
                    state={{ volume: selectedVolume, sourcePath: path }}
                  >
                    Queue ingest
                  </LinkButton>
                </>
              }
            >
              <div
                className="button-row"
                style={{
                  padding: "10px 14px",
                  borderBottom: "1px solid var(--border)",
                }}
              >
                {breadcrumb.map((part, index) => (
                  <span
                    key={part.value || "root"}
                    className="button-row"
                    style={{ gap: 4 }}
                  >
                    {index > 0 ? <span className="subtle">/</span> : null}
                    <button
                      type="button"
                      className="btn-link"
                      onClick={() => {
                        setPath(part.value);
                        setPathDraft(part.value);
                      }}
                    >
                      {part.label}
                    </button>
                  </span>
                ))}
              </div>
              {reviewDiagnosticsEnabled && currentReviewSummary ? (
                <div
                  style={{
                    padding: "10px 14px",
                    borderBottom: "1px solid var(--border)",
                  }}
                >
                  <Notice
                    tone={
                      currentReviewSummary.openReviewCount > 0 ? "warning" : "success"
                    }
                    title={
                      currentReviewSummary.openReviewCount > 0
                        ? `${formatCount(currentReviewSummary.openReviewCount)} open review case(s) in this directory`
                        : "No open reviews in this directory"
                    }
                    actions={
                      <LinkButton to="/corrections/reviews">Review queue</LinkButton>
                    }
                  >
                    {currentReviewSummary.reasonCounts.length > 0 ? (
                      <div className="button-row" style={{ gap: 6, flexWrap: "wrap" }}>
                        {currentReviewSummary.reasonCounts.map((reason) => (
                          <span className="chip" key={reason.reasonCode}>
                            <strong>{reviewReasonLabel(reason.reasonCode)}</strong>{" "}
                            {formatCount(reason.count)}
                            {reason.missingFields.length > 0
                              ? ` · missing ${reason.missingFields.join(", ")}`
                              : ""}
                          </span>
                        ))}
                      </div>
                    ) : (
                      <span className="muted-block">
                        No open review cases apply to this directory or its descendants.
                      </span>
                    )}
                    {currentReviewSummary.latestScan ? (
                      <p className="muted-block" style={{ marginTop: 8 }}>
                        Latest watcher scan:{" "}
                        {currentReviewSummary.latestScan.state ?? "unknown"} ·{" "}
                        {formatCount(currentReviewSummary.latestScan.candidates ?? 0)}{" "}
                        candidate(s),{" "}
                        {formatCount(currentReviewSummary.latestScan.enqueued ?? 0)}{" "}
                        enqueued,{" "}
                        {formatCount(currentReviewSummary.latestScan.deferred ?? 0)}{" "}
                        deferred,{" "}
                        {formatCount(currentReviewSummary.latestScan.skipped ?? 0)}{" "}
                        skipped
                      </p>
                    ) : null}
                  </Notice>
                </div>
              ) : null}
              <AsyncBoundary
                status={entries.status}
                error={entries.error}
                data={entries.data}
                onRetry={entries.reload}
                isEmpty={
                  (entries.data?.length ?? 0) === 0 && entries.status === "ready"
                }
                emptyTitle="Directory is empty"
                emptyBody="No entries were returned for this relative directory. Hidden volume internals are skipped by the server."
                loadingLabel="Browsing inbound volume"
                forbiddenCapability="admin_storage"
                stale={entries.stale}
                updatedAt={entries.updatedAt}
              >
                <DataTable
                  rows={entries.data ?? []}
                  columns={columns}
                  rowKey={(entry) => entry.name}
                  caption={`Inbound entries in ${path || "the volume root"}`}
                  minWidth={640}
                  empty={<div className="empty">Directory is empty.</div>}
                />
              </AsyncBoundary>
            </Panel>
            <Panel title="Selected directory" icon={<IconFolder size={17} />}>
              <KeyValueList
                items={[
                  {
                    term: "Volume",
                    value: (() => {
                      const volume = volumes.data?.find(
                        (item) => item.id === selectedVolume,
                      );
                      return volume ? (
                        <span className="button-row" style={{ gap: 6 }}>
                          {volume.name}
                          <StatusPill {...volumeStatus(volume.status)} />
                        </span>
                      ) : (
                        "Unavailable"
                      );
                    })(),
                  },
                  {
                    term: "Relative path",
                    value: <span className="mono-block">{path || "/"}</span>,
                  },
                  { term: "Kind", value: "Directory" },
                  { term: "Entries", value: `${entries.data?.length ?? 0}` },
                  {
                    term: "Modified",
                    value: "Not returned for the directory itself",
                  },
                  {
                    term: "Open reviews",
                    value: !reviewDiagnosticsEnabled ? (
                      <span className="subtle">Requires admin_catalog</span>
                    ) : currentReviewSummary ? (
                      <span className="button-row" style={{ gap: 6 }}>
                        {formatCount(currentReviewSummary.openReviewCount)} open
                        {currentReviewSummary.directOpenReviewCount > 0
                          ? ` (${formatCount(currentReviewSummary.directOpenReviewCount)} direct)`
                          : ""}
                        <Button
                          onClick={() =>
                            setReviewTarget({
                              label: path || "/",
                              relativePath: path,
                            })
                          }
                        >
                          Inspect
                        </Button>
                      </span>
                    ) : (
                      "Loading…"
                    ),
                  },
                  {
                    term: "Ingest state",
                    value: currentReviewSummary?.ingestState?.lastJobState ? (
                      <span className="button-row" style={{ gap: 6 }}>
                        <StatusPill
                          {...jobStatus(currentReviewSummary.ingestState.lastJobState)}
                        />
                        {currentReviewSummary.ingestState.reasonCode ? (
                          <span className="mono">
                            {currentReviewSummary.ingestState.reasonCode}
                          </span>
                        ) : null}
                      </span>
                    ) : (
                      "No recorded watcher state"
                    ),
                  },
                  {
                    term: "Latest watcher scan",
                    value: currentReviewSummary?.latestScan?.state ? (
                      <StatusPill
                        {...jobStatus(currentReviewSummary.latestScan.state)}
                      />
                    ) : (
                      "Not recorded"
                    ),
                  },
                ]}
              />
              <Notice tone="info" title="Server-relative browsing">
                Paths are relative to the configured inbound volume. No local browser
                upload or arbitrary filesystem browsing is available.
              </Notice>
              <div className="inspector-actions">
                <LinkButton
                  to="/ingest/new"
                  variant="primary"
                  icon={<IconUpload size={15} />}
                  state={{ volume: selectedVolume, sourcePath: path }}
                >
                  Configure ingest
                </LinkButton>
              </div>
            </Panel>
          </div>
          <p className="subtle tiny">
            Selected volume status:{" "}
            {volumes.data?.find((volume) => volume.id === selectedVolume) ? (
              <StatusPill
                {...volumeStatus(
                  volumes.data.find((volume) => volume.id === selectedVolume)!.status,
                )}
              />
            ) : (
              "unavailable"
            )}
            . Browsing reads the current directory only; it does not verify mount
            hygiene or media readiness.
          </p>
        </>
      )}
      {entries.error ? (
        <MutationError error={entries.error} onReRead={entries.reload} />
      ) : null}
      <InboundReviewDialog
        opened={reviewTarget !== null}
        volumeId={selectedVolume}
        relativePath={reviewTarget?.relativePath ?? ""}
        entryLabel={reviewTarget?.label ?? ""}
        onClose={() => setReviewTarget(null)}
      />
    </>
  );
}
