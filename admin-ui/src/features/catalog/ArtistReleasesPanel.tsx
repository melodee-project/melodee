import { useEffect, useMemo, useRef, useState } from "react";
import { Link, useSearchParams } from "react-router";
import { Checkbox, Modal, TextInput } from "@mantine/core";
import {
  IconAlertTriangle,
  IconArrowsExchange,
  IconCheck,
  IconDisc,
  IconExternalLink,
  IconInfoCircle,
  IconLayoutGrid,
  IconPhotoOff,
  IconSearch,
  IconTable,
  IconTrash,
} from "@tabler/icons-react";
import type {
  ArtistArtworkSummary,
  ArtworkSearchDetail,
  ArtworkSearchRequest,
  CatalogDeletionReport,
  Release,
} from "../../api/types";
import {
  cancelArtworkSearch,
  deleteAdminRelease,
  getArtistArtworkSummary,
  getArtworkSearch,
  listOwnerArtworks,
  previewArtworkSearch,
  submitArtworkSearch,
  updateArtist,
} from "../../api/endpoints";
import { ApiError } from "../../api/errors";
import { humanizeToken } from "../../shared/format";
import { usePaginationConfig } from "../../shared/pagination";
import { useApiResource } from "../../shared/useApiResource";
import { Button } from "../../design-system/Button";
import { ConfirmDialog } from "../../design-system/ConfirmDialog";
import { EmptyState, MutationError } from "../../design-system/AsyncBoundary";
import {
  DataTable,
  type Column,
  type SortDirection,
} from "../../design-system/DataTable";
import { Notice, Panel } from "../../design-system/layout";
import { useToast } from "../../design-system/Toast";
import { ArtworkThumbnail } from "./ArtworkThumbnail";
import { musicbrainzSearchUrl, parseMusicBrainzId } from "./providerIds";
import { ReleaseMergeDialog } from "./ReleaseMergeDialog";

type ReleaseView = "grid" | "table";
type ReleaseSortKey = "title" | "year" | "classification";
export type ArtworkFilter = "all" | "missing";
type ReplacementReason = "incorrect" | "poor_quality" | "different_image" | "";
type Selection = {
  release: Release;
  expectedArtworkId: string | null;
  expectedRevision: number | null;
};
type Confirmation = {
  request: ArtworkSearchRequest;
  total: number;
  missing: number;
  existing: number;
  manual: number;
  locked: number;
};

const REASON_OPTIONS: ReadonlyArray<{ value: ReplacementReason; label: string }> = [
  { value: "", label: "No reason (keep image eligible)" },
  { value: "incorrect", label: "Incorrect image" },
  { value: "poor_quality", label: "Poor quality" },
  { value: "different_image", label: "Different image" },
];

/** A Release is missing artwork only when the API explicitly reports that no
 * current primary artwork exists. An older response without the field is not
 * treated as missing. */
function isMissingArtwork(release: Release): boolean {
  return release.hasPrimaryArtwork === false;
}

function missingArtworkLabel(release: Release): string {
  return `${release.title} has no artwork`;
}

function ReleaseCover({
  release,
  selected,
  onToggle,
  draggable = false,
  isDragging = false,
  isDropTarget = false,
  onDragStart,
  onDragOver,
  onDragLeave,
  onDrop,
  onDragEnd,
}: {
  release: Release;
  selected: boolean;
  onToggle: () => void;
  draggable?: boolean;
  isDragging?: boolean;
  isDropTarget?: boolean;
  onDragStart?: (event: React.DragEvent<HTMLDivElement>) => void;
  onDragOver?: (event: React.DragEvent<HTMLDivElement>) => void;
  onDragLeave?: (event: React.DragEvent<HTMLDivElement>) => void;
  onDrop?: (event: React.DragEvent<HTMLDivElement>) => void;
  onDragEnd?: () => void;
}) {
  const cover = isMissingArtwork(release) ? (
    <div
      className="release-cover missing-cover"
      role="img"
      aria-label={missingArtworkLabel(release)}
    >
      <IconPhotoOff size={28} aria-hidden="true" />
      <span>No artwork</span>
      <span className="missing-flag">Missing</span>
    </div>
  ) : (
    <div className="release-cover">
      <ArtworkThumbnail ownerKind="release" ownerId={release.id} />
    </div>
  );
  return (
    <div
      className="release-card-shell"
      draggable={draggable}
      onDragStart={onDragStart}
      onDragOver={onDragOver}
      onDragLeave={onDragLeave}
      onDrop={onDrop}
      onDragEnd={onDragEnd}
      style={{
        opacity: isDragging ? 0.5 : 1,
        outline: isDropTarget ? "2px dashed var(--accent)" : undefined,
        outlineOffset: isDropTarget ? 2 : undefined,
        borderRadius: isDropTarget ? 10 : undefined,
        position: "relative",
        transition: "opacity 120ms ease, outline 120ms ease",
      }}
    >
      <input
        type="checkbox"
        className="release-select"
        checked={selected}
        onChange={onToggle}
        aria-label={`Select ${release.title}`}
      />
      <Link
        className={`release-card${isMissingArtwork(release) ? " missing" : ""}`}
        to={`/library/releases/${release.id}`}
        draggable={false}
      >
        {cover}
        <span className="release-body">
          <span className="release-title">{release.title}</span>
          <span className="release-meta">
            {release.originalYear} · {humanizeToken(release.classification)}
          </span>
        </span>
      </Link>
      {isDropTarget ? (
        <div
          aria-live="polite"
          style={{
            position: "absolute",
            inset: 0,
            display: "flex",
            alignItems: "center",
            justifyContent: "center",
            background: "rgba(15, 23, 42, 0.72)",
            borderRadius: 10,
            pointerEvents: "none",
            padding: 8,
            textAlign: "center",
          }}
        >
          <span
            className="small row-strong"
            style={{
              display: "inline-flex",
              alignItems: "center",
              gap: 6,
              padding: "6px 10px",
              borderRadius: 999,
              background: "var(--accent)",
              color: "var(--mantine-color-white)",
            }}
          >
            <IconArrowsExchange size={14} aria-hidden="true" />
            Drop to merge here
          </span>
        </div>
      ) : null}
    </div>
  );
}

function emptyMessage(filter: ArtworkFilter, pageHasReleases: boolean) {
  if (filter === "missing") {
    return pageHasReleases
      ? "No Releases on this page are missing artwork."
      : "No Releases in this Artist's discography are missing artwork.";
  }
  return pageHasReleases
    ? "No Releases match the current filter."
    : "No Releases were returned for this Artist page.";
}

function isTerminal(status: string | undefined): boolean {
  return status === "completed" || status === "cancelled" || status === "failed";
}

function currentPrimaryArtwork(
  items: Awaited<ReturnType<typeof listOwnerArtworks>>["items"],
): { id: string; revision: number; sourceKind: string } | null {
  const current =
    items.find(
      (item) => item.current && item.role === "primary" && item.purpose === "front",
    ) ?? items.find((item) => item.current && item.role === "primary");
  return current
    ? { id: current.id, revision: current.revision, sourceKind: current.sourceKind }
    : null;
}

export function ArtistReleasesPanel({
  artistId = "",
  artistName = "",
  artistRevision,
  artistMusicbrainzId = null,
  releases,
  releaseCount,
  cursor,
  nextCursor,
  pageSize,
  onPageSizeChange,
  onCursorChange,
  filter,
  onFilterChange,
  canMerge = true,
  canDelete = true,
  onReload = () => undefined,
}: {
  artistId?: string;
  artistName?: string;
  artistRevision?: number;
  artistMusicbrainzId?: string | null;
  releases: Release[];
  releaseCount: number;
  cursor: string | null;
  nextCursor: string | null;
  pageSize?: number;
  onPageSizeChange?: (size: number) => void;
  onCursorChange: (cursor: string | null) => void;
  filter?: ArtworkFilter;
  onFilterChange?: (filter: ArtworkFilter) => void;
  canMerge?: boolean;
  canDelete?: boolean;
  onReload?: () => void;
}) {
  const [view, setView] = useState<ReleaseView>("grid");
  const [sortKey, setSortKey] = useState<ReleaseSortKey>("year");
  const [sortDirection, setSortDirection] = useState<SortDirection>("desc");
  const [draggedRelease, setDraggedRelease] = useState<Release | null>(null);
  const [dropTargetId, setDropTargetId] = useState<string | null>(null);
  const [mergePair, setMergePair] = useState<{
    source: Release;
    target: Release;
  } | null>(null);
  const [localFilter, setLocalFilter] = useState<ArtworkFilter>("all");
  const [selected, setSelected] = useState<Record<string, Selection>>({});
  const [reason, setReason] = useState<ReplacementReason>("");
  const selectedIdempotencyKey = useRef<string | null>(null);
  const missingIdempotencyKey = useRef<string | null>(null);
  const [confirmation, setConfirmation] = useState<Confirmation | null>(null);
  const [searchParams, setSearchParams] = useSearchParams();
  const activeId = artistId ? searchParams.get("artworkBatch") : null;
  const [busy, setBusy] = useState(false);
  const [actionError, setActionError] = useState<ApiError | null>(null);
  const [identityDialogOpen, setIdentityDialogOpen] = useState(false);
  const [identityInput, setIdentityInput] = useState(artistMusicbrainzId ?? "");
  const [identityAttempted, setIdentityAttempted] = useState(false);
  const [identitySaving, setIdentitySaving] = useState(false);
  const [identityError, setIdentityError] = useState<ApiError | null>(null);
  const promptedIdentityBatch = useRef<string | null>(null);
  const [deleteDialogOpen, setDeleteDialogOpen] = useState(false);
  const [deleteTracks, setDeleteTracks] = useState(true);
  const [deleting, setDeleting] = useState(false);
  const [deleteProgress, setDeleteProgress] = useState({ completed: 0, total: 0 });
  const [deleteError, setDeleteError] = useState<ApiError | null>(null);
  const [deleteFailures, setDeleteFailures] = useState<
    Array<{ release: Release; message: string }>
  >([]);
  const { notify } = useToast();

  const summary = useApiResource(
    (signal) => getArtistArtworkSummary(artistId, "front", signal),
    `artist-artwork-summary:${artistId}`,
    { enabled: Boolean(artistId) },
  );
  const active = useApiResource(
    (signal) => getArtworkSearch(activeId ?? "", 100, null, signal),
    `artist-artwork-search:${activeId ?? "none"}`,
    { enabled: Boolean(activeId) },
  );
  const activeBatch = activeId ? (active.data as ArtworkSearchDetail | null) : null;
  const status = activeBatch?.status;

  const reloadActive = active.reload;
  useEffect(() => {
    if (!activeId || isTerminal(status)) return;
    const handle = window.setInterval(() => reloadActive(), 2_000);
    return () => window.clearInterval(handle);
  }, [activeId, status, reloadActive]);

  useEffect(() => {
    if (!activeId || !isTerminal(status)) return;
    summary.reload();
    onReload();
    // The status transition is the completion boundary. Reloading the parent
    // brings server-side pagination and cover state back in sync.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [activeId, status]);

  const activeNeedsIdentity = Boolean(
    activeBatch &&
    isTerminal(activeBatch.status) &&
    activeBatch.targets.some(
      (target) => target.outcomeCode === "artwork.identity.required",
    ),
  );
  const canProvideArtistIdentity = Boolean(
    artistId && typeof artistRevision === "number" && !artistMusicbrainzId,
  );

  useEffect(() => {
    if (
      !activeBatch ||
      !activeNeedsIdentity ||
      !canProvideArtistIdentity ||
      promptedIdentityBatch.current === activeBatch.id
    ) {
      return;
    }
    promptedIdentityBatch.current = activeBatch.id;
    setIdentityInput(artistMusicbrainzId ?? "");
    setIdentityAttempted(false);
    setIdentityError(null);
    setIdentityDialogOpen(true);
  }, [activeBatch, activeNeedsIdentity, canProvideArtistIdentity, artistMusicbrainzId]);

  async function saveIdentityAndRetry() {
    setIdentityAttempted(true);
    const parsed = parseMusicBrainzId(identityInput);
    if (!parsed || !artistId || typeof artistRevision !== "number") return;
    setIdentitySaving(true);
    setIdentityError(null);
    try {
      await updateArtist(artistId, {
        revision: artistRevision,
        musicbrainzId: parsed,
      });
      setIdentityDialogOpen(false);
      onReload();
      await findAllMissing();
    } catch (caught) {
      setIdentityError(
        caught instanceof ApiError
          ? caught
          : new ApiError({
              kind: "contract",
              status: 0,
              code: "unexpected_error",
              cause: caught,
            }),
      );
    } finally {
      setIdentitySaving(false);
    }
  }

  const effectiveFilter = filter ?? localFilter;
  const pageMissingKnown =
    releases.length > 0 &&
    releases.every((release) => typeof release.hasPrimaryArtwork === "boolean");
  const pageMissing = releases.filter(isMissingArtwork).length;
  const visible =
    effectiveFilter === "missing" ? releases.filter(isMissingArtwork) : releases;
  const visibleSelected = visible.filter((release) => selected[release.id]);
  const hiddenCount = Object.keys(selected).length - visibleSelected.length;
  const selectedCount = Object.keys(selected).length;
  const summaryData: ArtistArtworkSummary | null = summary.data;
  const completeDiscography =
    cursor === null && nextCursor === null && releases.length === releaseCount;
  const missingCount = artistId ? summaryData?.missingCount : pageMissing;
  const missingKnown = artistId ? missingCount !== undefined : pageMissingKnown;
  const missingSummary = !artistId
    ? releases.length === 0
      ? "No Releases"
      : !pageMissingKnown
        ? "Artwork status unavailable"
        : pageMissing === 0
          ? completeDiscography
            ? "All Releases have artwork"
            : "No missing artwork on this page"
          : completeDiscography
            ? `${pageMissing} of ${releaseCount} without artwork`
            : `${pageMissing} without artwork on this page`
    : summary.status === "error"
      ? "Artwork status unavailable"
      : summaryData === null
        ? "Artwork status loading"
        : missingCount === 0
          ? "All Releases have artwork"
          : `${missingCount} of ${releaseCount} without artwork`;

  function updateFilter(next: ArtworkFilter) {
    if (onFilterChange) onFilterChange(next);
    else setLocalFilter(next);
  }

  async function inspectRelease(release: Release): Promise<Selection> {
    if (!isMissingArtwork(release)) {
      const page = await listOwnerArtworks(
        { ownerKind: "release", ownerId: release.id, current: "primary" },
        1,
        null,
      );
      const current = currentPrimaryArtwork(page.items);
      if (!current) {
        throw new ApiError({
          kind: "contract",
          status: 409,
          code: "stale_artwork",
        });
      }
      return {
        release,
        expectedArtworkId: current.id,
        expectedRevision: current.revision,
      };
    }
    return { release, expectedArtworkId: null, expectedRevision: null };
  }

  async function toggle(release: Release) {
    selectedIdempotencyKey.current = null;
    setActionError(null);
    if (selected[release.id]) {
      setSelected((current) => {
        const next = { ...current };
        delete next[release.id];
        return next;
      });
      return;
    }
    try {
      const inspected = await inspectRelease(release);
      setSelected((current) => ({ ...current, [release.id]: inspected }));
    } catch (caught) {
      setActionError(
        caught instanceof ApiError
          ? caught
          : new ApiError({
              kind: "contract",
              status: 0,
              code: "unexpected_error",
              cause: caught,
            }),
      );
    }
  }

  async function selectThisPage() {
    selectedIdempotencyKey.current = null;
    setActionError(null);
    try {
      const inspected = await Promise.all(releases.map(inspectRelease));
      setSelected((current) => {
        const next = { ...current };
        for (const item of inspected) next[item.release.id] = item;
        return next;
      });
    } catch (caught) {
      setActionError(
        caught instanceof ApiError
          ? caught
          : new ApiError({
              kind: "contract",
              status: 0,
              code: "unexpected_error",
              cause: caught,
            }),
      );
    }
  }

  function clearSelection() {
    selectedIdempotencyKey.current = null;
    setSelected({});
    setConfirmation(null);
  }

  function requestForSelection(): ArtworkSearchRequest {
    return {
      scope: "targets",
      artistId,
      purpose: "front",
      targets: Object.values(selected).map((item) => ({
        ownerKind: "release" as const,
        ownerId: item.release.id,
        intent: item.expectedArtworkId ? ("replace" as const) : ("fill" as const),
        ...(item.expectedArtworkId
          ? {
              expectedArtworkId: item.expectedArtworkId,
              expectedRevision: item.expectedRevision ?? 1,
              ...(reason ? { reason } : {}),
            }
          : {}),
      })),
    };
  }

  async function prepareConfirmation() {
    if (selectedCount === 0) return;
    setBusy(true);
    setActionError(null);
    try {
      const request = requestForSelection();
      const preview = await previewArtworkSearch(request);
      setConfirmation({
        request,
        total: preview.total,
        missing: preview.missing,
        existing: preview.existing,
        manual: preview.manual,
        locked: preview.locked,
      });
    } catch (caught) {
      setActionError(
        caught instanceof ApiError
          ? caught
          : new ApiError({
              kind: "contract",
              status: 0,
              code: "unexpected_error",
              cause: caught,
            }),
      );
    } finally {
      setBusy(false);
    }
  }

  async function submit(request: ArtworkSearchRequest, action: "selected" | "missing") {
    const idempotencyKey =
      action === "selected" ? selectedIdempotencyKey : missingIdempotencyKey;
    idempotencyKey.current ??= crypto.randomUUID();
    setBusy(true);
    setActionError(null);
    try {
      const batch = await submitArtworkSearch(
        request,
        idempotencyKey.current ?? undefined,
      );
      idempotencyKey.current = null;
      const next = new URLSearchParams(searchParams);
      next.set("artworkBatch", batch.id);
      setSearchParams(next, { replace: true });
      setConfirmation(null);
      setSelected({});
      active.reload();
    } catch (caught) {
      setActionError(
        caught instanceof ApiError
          ? caught
          : new ApiError({
              kind: "contract",
              status: 0,
              code: "unexpected_error",
              cause: caught,
            }),
      );
    } finally {
      setBusy(false);
    }
  }

  async function findAllMissing() {
    await submit({ scope: "artist_missing", artistId, purpose: "front" }, "missing");
  }

  async function cancelActive() {
    if (!activeId) return;
    setBusy(true);
    try {
      await cancelArtworkSearch(activeId);
      active.reload();
    } catch (caught) {
      setActionError(
        caught instanceof ApiError
          ? caught
          : new ApiError({
              kind: "contract",
              status: 0,
              code: "unexpected_error",
              cause: caught,
            }),
      );
    } finally {
      setBusy(false);
    }
  }

  async function deleteSelectedReleases() {
    const targets = Object.values(selected).map((item) => item.release);
    if (targets.length === 0) return;
    setDeleting(true);
    setDeleteError(null);
    setDeleteFailures([]);
    setDeleteProgress({ completed: 0, total: targets.length });

    const succeededIds: string[] = [];
    const failures: Array<{ release: Release; error: ApiError; message: string }> = [];
    const totals = {
      releasesDeleted: 0,
      tracksDeleted: 0,
      tracksDetached: 0,
      assetsDeleted: 0,
      storageCleanupPending: 0,
    };

    try {
      for (const release of targets) {
        try {
          const report: CatalogDeletionReport = await deleteAdminRelease(
            release.id,
            deleteTracks,
          );
          succeededIds.push(release.id);
          totals.releasesDeleted += report.releasesDeleted;
          totals.tracksDeleted += report.tracksDeleted;
          totals.tracksDetached += report.tracksDetached;
          totals.assetsDeleted += report.assetsDeleted;
          totals.storageCleanupPending += report.storageCleanupPending;
        } catch (caught) {
          const apiError =
            caught instanceof ApiError
              ? caught
              : new ApiError({
                  kind: "contract",
                  status: 0,
                  code: "unexpected_error",
                  cause: caught,
                });
          failures.push({
            release,
            error: apiError,
            message: apiError.detail ?? apiError.code,
          });
        }
        setDeleteProgress((prev) => ({ ...prev, completed: prev.completed + 1 }));
      }
    } finally {
      setDeleting(false);
    }

    if (succeededIds.length > 0) {
      selectedIdempotencyKey.current = null;
      setSelected((current) => {
        const next = { ...current };
        for (const id of succeededIds) delete next[id];
        return next;
      });
      if (artistId) summary.reload();
      onReload();
    }

    if (failures.length === 0) {
      setDeleteDialogOpen(false);
      notify({
        tone: "success",
        title:
          succeededIds.length === 1
            ? "Release deleted"
            : `${succeededIds.length} Releases deleted`,
        message: `Releases ${totals.releasesDeleted} · Tracks ${totals.tracksDeleted} · Detached ${totals.tracksDetached} · Assets ${totals.assetsDeleted}${totals.storageCleanupPending > 0 ? ` · Pending storage cleanup ${totals.storageCleanupPending}` : ""}`,
      });
    } else {
      const [firstFailure] = failures;
      setDeleteError(firstFailure ? firstFailure.error : null);
      setDeleteFailures(
        failures.map((item) => ({ release: item.release, message: item.message })),
      );
      if (succeededIds.length > 0) {
        notify({
          tone: "warning",
          title: `${succeededIds.length} of ${targets.length} Releases deleted`,
          message: `${failures.length} Release${failures.length === 1 ? "" : "s"} could not be deleted and remain selected.`,
        });
      }
    }
  }

  const handleSort = (key: string) => {
    const nextKey = key as ReleaseSortKey;
    if (sortKey === nextKey) {
      setSortDirection((prev) => (prev === "asc" ? "desc" : "asc"));
    } else {
      setSortKey(nextKey);
      setSortDirection(nextKey === "year" ? "desc" : "asc");
    }
  };

  const sortedVisible = useMemo(() => {
    if (view !== "table") return visible;
    const copy = [...visible];
    const dir = sortDirection === "asc" ? 1 : -1;
    copy.sort((a, b) => {
      if (sortKey === "year") {
        const diff = (a.originalYear ?? 0) - (b.originalYear ?? 0);
        if (diff !== 0) return diff * dir;
        return a.title.localeCompare(b.title);
      }
      if (sortKey === "classification") {
        const diff = humanizeToken(a.classification).localeCompare(
          humanizeToken(b.classification),
        );
        if (diff !== 0) return diff * dir;
        return a.title.localeCompare(b.title);
      }
      const diff = a.title.localeCompare(b.title);
      if (diff !== 0) return diff * dir;
      return (b.originalYear ?? 0) - (a.originalYear ?? 0);
    });
    return copy;
  }, [visible, view, sortKey, sortDirection]);

  const columns: ReadonlyArray<Column<Release>> = useMemo(
    () => [
      {
        key: "select",
        header: "Select",
        srOnlyHeader: true,
        width: "44px",
        render: (release) => (
          <input
            type="checkbox"
            checked={Boolean(selected[release.id])}
            onChange={() => void toggle(release)}
            aria-label={`Select ${release.title}`}
          />
        ),
      },
      {
        key: "artwork",
        header: "Artwork",
        srOnlyHeader: true,
        width: "48px",
        render: (release) =>
          isMissingArtwork(release) ? (
            <span className="cover-missing" title="No artwork">
              <IconPhotoOff size={16} aria-hidden="true" />
              <span className="visually-hidden">No artwork</span>
            </span>
          ) : (
            <ArtworkThumbnail ownerKind="release" ownerId={release.id} />
          ),
      },
      {
        key: "title",
        header: "Release",
        sortable: true,
        render: (release) => (
          <span className="release-title-cell">
            <Link to={`/library/releases/${release.id}`} className="row-strong">
              {release.title}
            </Link>
            {isMissingArtwork(release) ? (
              <span className="art-missing-label">
                <IconPhotoOff size={12} aria-hidden="true" />
                Missing artwork
              </span>
            ) : null}
          </span>
        ),
      },
      {
        key: "year",
        header: "Year",
        numeric: true,
        sortable: true,
        render: (release) => release.originalYear,
      },
      {
        key: "classification",
        header: "Classification",
        sortable: true,
        render: (release) => humanizeToken(release.classification),
      },
    ],
    [selected, toggle],
  );

  const { defaultPageSize, pageSizeOptions } = usePaginationConfig();
  const activePageSize = pageSize ?? defaultPageSize;
  const sizeOptions = pageSizeOptions.includes(activePageSize)
    ? pageSizeOptions
    : [...pageSizeOptions, activePageSize].sort((a, b) => a - b);

  return (
    <Panel
      className="release-panel"
      title="Releases"
      icon={<IconDisc size={17} aria-hidden="true" />}
      sub={missingSummary}
      actions={
        <div className="release-controls">
          <div
            className="segmented"
            role="group"
            aria-label="Filter Releases by artwork"
          >
            <button
              type="button"
              className={effectiveFilter === "all" ? "active" : undefined}
              aria-pressed={effectiveFilter === "all"}
              onClick={() => {
                if (effectiveFilter !== "all") updateFilter("all");
              }}
            >
              All <span className="count">{releaseCount}</span>
            </button>
            <button
              type="button"
              className={effectiveFilter === "missing" ? "active" : undefined}
              aria-pressed={effectiveFilter === "missing"}
              disabled={!missingKnown}
              onClick={() => {
                if (effectiveFilter !== "missing") updateFilter("missing");
              }}
            >
              <span className="warn-dot" aria-hidden="true" />
              Missing artwork{" "}
              <span className="count">{missingKnown ? missingCount : "unknown"}</span>
            </button>
          </div>
          <div className="segmented" role="group" aria-label="Release view">
            <button
              type="button"
              className={view === "grid" ? "active" : undefined}
              aria-pressed={view === "grid"}
              onClick={() => setView("grid")}
            >
              <IconLayoutGrid size={15} aria-hidden="true" />
              Grid
            </button>
            <button
              type="button"
              className={view === "table" ? "active" : undefined}
              aria-pressed={view === "table"}
              onClick={() => setView("table")}
            >
              <IconTable size={15} aria-hidden="true" />
              Table
            </button>
          </div>
        </div>
      }
      flush
    >
      <div className="stack-sm" style={{ padding: "0 16px 12px" }}>
        <div className="button-row" aria-label="Cover discovery actions">
          <Button
            compact
            icon={<IconSearch size={15} aria-hidden />}
            disabled={
              selectedCount === 0 ||
              busy ||
              deleting ||
              (Boolean(activeId) && !isTerminal(status))
            }
            onClick={() => void prepareConfirmation()}
          >
            Find images for selected ({selectedCount})
          </Button>
          <Button
            compact
            variant="primary"
            icon={<IconSearch size={15} aria-hidden />}
            disabled={
              !artistId ||
              !missingKnown ||
              missingCount === 0 ||
              busy ||
              deleting ||
              (Boolean(activeId) && !isTerminal(status))
            }
            onClick={() => void findAllMissing()}
          >
            Find all missing covers ({missingKnown ? missingCount : "unknown"})
          </Button>
          {selectedCount > 0 ? (
            <>
              <Button
                compact
                disabled={busy || deleting}
                onClick={() => void selectThisPage()}
              >
                Select this page
              </Button>
              <Button
                compact
                variant="ghost"
                disabled={busy || deleting}
                onClick={clearSelection}
              >
                Clear selection
              </Button>
              {canDelete ? (
                <Button
                  compact
                  variant="danger"
                  icon={<IconTrash size={15} aria-hidden />}
                  disabled={busy || deleting}
                  onClick={() => {
                    setDeleteError(null);
                    setDeleteFailures([]);
                    setDeleteTracks(true);
                    setDeleteDialogOpen(true);
                  }}
                >
                  Delete Selected ({selectedCount})
                </Button>
              ) : null}
            </>
          ) : null}
        </div>
        {selectedCount > 0 ? (
          <p className="small">
            Selected {selectedCount} · hidden on other pages {Math.max(0, hiddenCount)}{" "}
            · {releases.length} on this page
            {hiddenCount > 0
              ? ` · ${hiddenCount} hidden selection${hiddenCount === 1 ? "" : "s"}`
              : ""}
          </p>
        ) : null}
        <p className="form-note">
          “Find all missing covers” evaluates the complete Artist discography
          server-side and never replaces an existing cover. Selection is kept by stable
          Release id across pages and views; changing Artist clears it. A credited or
          shared Release has one cover, so replacing it here updates the cover seen
          elsewhere.
        </p>
        {confirmation ? (
          <div className="stack-sm" role="dialog" aria-label="Confirm artwork search">
            <p>
              Find <strong>{confirmation.missing} missing covers</strong> and replace{" "}
              <strong>{confirmation.existing} existing covers</strong>? Current images
              stay visible until a replacement is ready.
            </p>
            <p className="small">
              {confirmation.total} selected · {confirmation.manual} manually supplied ·{" "}
              {confirmation.locked} locked · stale selections are skipped.
            </p>
            <label className="field" htmlFor="bulk-replacement-reason">
              <span className="small">Replacement reason (optional)</span>
              <select
                id="bulk-replacement-reason"
                value={reason}
                onChange={(event) => setReason(event.target.value as ReplacementReason)}
                disabled={confirmation.existing === 0}
              >
                {REASON_OPTIONS.map((option) => (
                  <option key={option.value} value={option.value}>
                    {option.label}
                  </option>
                ))}
              </select>
            </label>
            <div className="button-row">
              <Button
                variant="primary"
                pending={busy}
                onClick={() =>
                  void submit(
                    {
                      ...confirmation.request,
                      targets: confirmation.request.targets?.map((target) => ({
                        ...target,
                        ...(target.expectedArtworkId && reason ? { reason } : {}),
                      })),
                    },
                    "selected",
                  )
                }
              >
                Confirm and find
              </Button>
              <Button variant="ghost" onClick={() => setConfirmation(null)}>
                Cancel
              </Button>
            </div>
          </div>
        ) : null}
        {actionError ? <MutationError error={actionError} /> : null}
        {activeId && active.status === "error" && active.error ? (
          <MutationError error={active.error} />
        ) : null}
        {activeId && !activeBatch && active.status === "loading" ? (
          <Notice
            tone="info"
            icon={<IconInfoCircle size={16} aria-hidden="true" />}
            title="Artwork search queued"
          >
            Checking artwork search progress…
          </Notice>
        ) : null}
        {activeBatch
          ? (() => {
              const disabledProviders = activeBatch.targets.some(
                (target) => target.outcomeCode === "artwork.provider.disabled",
              );
              const notReadyProviders = activeBatch.targets.some(
                (target) => target.outcomeCode === "artwork.provider.not_ready",
              );
              const missingIdentity = activeBatch.targets.some(
                (target) => target.outcomeCode === "artwork.identity.required",
              );
              const tone =
                activeBatch.status === "failed" ||
                activeBatch.failed > 0 ||
                disabledProviders ||
                notReadyProviders ||
                (isTerminal(activeBatch.status) &&
                  activeBatch.filled === 0 &&
                  activeBatch.replaced === 0 &&
                  activeBatch.needsReview > 0)
                  ? "warning"
                  : isTerminal(activeBatch.status) &&
                      (activeBatch.filled > 0 || activeBatch.replaced > 0)
                    ? "success"
                    : "info";
              return (
                <div role="status" aria-live="polite">
                  <Notice
                    tone={tone}
                    icon={
                      tone === "warning" ? (
                        <IconAlertTriangle size={16} aria-hidden="true" />
                      ) : (
                        <IconInfoCircle size={16} aria-hidden="true" />
                      )
                    }
                    title={`Artwork search: ${activeBatch.status}`}
                  >
                    <div className="stack-sm">
                      <p className="small">
                        <strong>Artwork search:</strong> {activeBatch.status} ·
                        processed {activeBatch.processed}/{activeBatch.totalTargets} ·
                        filled {activeBatch.filled} · replaced {activeBatch.replaced} ·
                        unchanged {activeBatch.unchanged} · skipped{" "}
                        {activeBatch.skipped} · needs review {activeBatch.needsReview} ·
                        failed {activeBatch.failed}
                      </p>
                      {disabledProviders ? (
                        <p className="small">
                          No external artwork providers are enabled on this server (
                          <code>artwork.provider.disabled</code>). Configure{" "}
                          <code>MELODEE_ARTWORK_PROVIDERS</code> in{" "}
                          <code>config/api.env</code> and inspect provider status under{" "}
                          <Link to="/operations/schedules">
                            Ingest / Jobs → Schedules
                          </Link>
                          .
                        </p>
                      ) : null}
                      {notReadyProviders ? (
                        <p className="small">
                          Configured artwork providers are not ready for automatic
                          search (<code>artwork.provider.not_ready</code>). Check
                          credentials and readiness under{" "}
                          <Link to="/operations/schedules">
                            Ingest / Jobs → Schedules
                          </Link>
                          .
                        </p>
                      ) : null}
                      {missingIdentity ? (
                        <div className="stack-sm">
                          <p className="small">
                            Artwork providers need a verified MusicBrainz identifier
                            before they can match covers (
                            <code>artwork.identity.required</code>).
                            {canProvideArtistIdentity
                              ? " Provide this Artist’s MusicBrainz ID to retry automatically."
                              : " Open a Release to add its MusicBrainz Release ID or upload a cover directly."}
                          </p>
                          {canProvideArtistIdentity ? (
                            <div className="button-row">
                              <Button
                                compact
                                variant="primary"
                                onClick={() => {
                                  setIdentityInput(artistMusicbrainzId ?? "");
                                  setIdentityAttempted(false);
                                  setIdentityError(null);
                                  setIdentityDialogOpen(true);
                                }}
                              >
                                Provide MusicBrainz ID & retry
                              </Button>
                            </div>
                          ) : null}
                        </div>
                      ) : null}
                      {activeBatch.targets.length > 0 ? (
                        <details>
                          <summary className="small">
                            Per-Release results ({activeBatch.targets.length})
                          </summary>
                          <ul
                            className="stack-sm"
                            style={{ listStyle: "none", padding: 0 }}
                          >
                            {activeBatch.targets.map((target) => {
                              const release = releases.find(
                                (item) => item.id === target.ownerId,
                              );
                              return (
                                <li key={target.id} className="small">
                                  {release?.title ?? target.ownerId} · {target.state}
                                  {target.outcomeCode ? ` · ${target.outcomeCode}` : ""}
                                  {target.provider ? ` · ${target.provider}` : ""}
                                  {target.outcomeDetail
                                    ? ` — ${target.outcomeDetail}`
                                    : ""}
                                </li>
                              );
                            })}
                          </ul>
                        </details>
                      ) : null}
                      {activeBatch.status === "pending" ||
                      activeBatch.status === "running" ? (
                        <Button
                          compact
                          pending={busy}
                          onClick={() => void cancelActive()}
                        >
                          Cancel outstanding work
                        </Button>
                      ) : (
                        <Button
                          compact
                          variant="ghost"
                          onClick={() => {
                            const next = new URLSearchParams(searchParams);
                            next.delete("artworkBatch");
                            setSearchParams(next, { replace: true });
                          }}
                        >
                          Dismiss result
                        </Button>
                      )}
                    </div>
                  </Notice>
                </div>
              );
            })()
          : null}
      </div>
      {view === "grid" ? (
        visible.length === 0 ? (
          <div className="release-empty">
            <EmptyState
              title="No Releases to show"
              actions={
                effectiveFilter === "missing" ? (
                  <Button compact onClick={() => updateFilter("all")}>
                    Show all Releases
                  </Button>
                ) : undefined
              }
            >
              {emptyMessage(effectiveFilter, releaseCount > 0)}
            </EmptyState>
          </div>
        ) : (
          <div className="release-grid">
            {visible.map((release) => (
              <ReleaseCover
                key={release.id}
                release={release}
                selected={Boolean(selected[release.id])}
                onToggle={() => void toggle(release)}
                draggable={canMerge && visible.length > 1}
                isDragging={draggedRelease?.id === release.id}
                isDropTarget={
                  dropTargetId === release.id &&
                  draggedRelease !== null &&
                  draggedRelease.id !== release.id
                }
                onDragStart={(event) => {
                  if (!canMerge) return;
                  setDraggedRelease(release);
                  event.dataTransfer.setData("text/plain", release.id);
                  event.dataTransfer.effectAllowed = "move";
                }}
                onDragOver={(event) => {
                  if (
                    !canMerge ||
                    !draggedRelease ||
                    draggedRelease.id === release.id
                  ) {
                    return;
                  }
                  event.preventDefault();
                  event.dataTransfer.dropEffect = "move";
                  if (dropTargetId !== release.id) {
                    setDropTargetId(release.id);
                  }
                }}
                onDragLeave={(event) => {
                  if (
                    dropTargetId === release.id &&
                    !event.currentTarget.contains(event.relatedTarget as Node | null)
                  ) {
                    setDropTargetId(null);
                  }
                }}
                onDrop={(event) => {
                  event.preventDefault();
                  const source =
                    draggedRelease ??
                    visible.find(
                      (item) => item.id === event.dataTransfer.getData("text/plain"),
                    ) ??
                    null;
                  setDraggedRelease(null);
                  setDropTargetId(null);
                  if (canMerge && source && source.id !== release.id) {
                    setMergePair({ source, target: release });
                  }
                }}
                onDragEnd={() => {
                  setDraggedRelease(null);
                  setDropTargetId(null);
                }}
              />
            ))}
          </div>
        )
      ) : (
        <DataTable
          rows={sortedVisible}
          columns={columns}
          rowKey={(release) => release.id}
          caption="Releases where this Artist is main or credited"
          minWidth={720}
          sortKey={sortKey}
          sortDirection={sortDirection}
          onSort={handleSort}
          empty={
            <EmptyState
              title="No Releases to show"
              actions={
                effectiveFilter === "missing" ? (
                  <Button compact onClick={() => updateFilter("all")}>
                    Show all Releases
                  </Button>
                ) : undefined
              }
            >
              {emptyMessage(effectiveFilter, releaseCount > 0)}
            </EmptyState>
          }
        />
      )}
      <div className="release-foot">
        <span>Releases where this Artist is main or credited</span>
        <span className="release-foot-actions">
          <span>
            {effectiveFilter === "missing"
              ? `Showing ${visible.length} missing on this page · ${missingSummary}`
              : cursor !== null || nextCursor !== null
                ? `Showing ${releases.length} of ${releaseCount} Releases`
                : `${releases.length} Releases`}
          </span>
          {onPageSizeChange ? (
            <label className="row-between" style={{ gap: 6 }}>
              <span>Rows</span>
              <select
                aria-label="Releases per page"
                value={activePageSize}
                onChange={(event) => onPageSizeChange(Number(event.target.value))}
                style={{
                  minHeight: 28,
                  background: "var(--surface)",
                  color: "var(--text)",
                  border: "1px solid var(--border-control)",
                  borderRadius: 6,
                  padding: "2px 6px",
                }}
              >
                {sizeOptions.map((size) => (
                  <option key={size} value={size}>
                    {size}
                  </option>
                ))}
              </select>
            </label>
          ) : null}
          {cursor !== null ? (
            <Button compact onClick={() => onCursorChange(null)}>
              First page
            </Button>
          ) : null}
          {nextCursor !== null ? (
            <Button compact onClick={() => onCursorChange(nextCursor)}>
              Next Releases page
            </Button>
          ) : null}
        </span>
      </div>
      <Modal
        opened={identityDialogOpen}
        onClose={() => {
          if (!identitySaving) setIdentityDialogOpen(false);
        }}
        title="Artist MusicBrainz ID required"
        size="md"
        closeOnClickOutside={!identitySaving}
        closeOnEscape={!identitySaving}
        closeButtonProps={{ "aria-label": "Close MusicBrainz ID dialog" }}
      >
        <div className="stack-sm">
          <p className="small">
            External artwork providers need a MusicBrainz Artist ID for{" "}
            <strong>{artistName || "this Artist"}</strong> before they can look up
            missing release covers. Paste the UUID or MusicBrainz artist URL below to
            save it and retry automatically.
          </p>
          <div className="field">
            <label htmlFor="artist-missing-mbid">
              MusicBrainz Artist ID <span className="field-required">*</span>
            </label>
            <TextInput
              id="artist-missing-mbid"
              value={identityInput}
              placeholder="UUID or https://musicbrainz.org/artist/…"
              aria-required="true"
              error={
                identityAttempted && !parseMusicBrainzId(identityInput)
                  ? "Enter a valid MusicBrainz UUID or paste a MusicBrainz artist URL."
                  : undefined
              }
              onChange={(event) => setIdentityInput(event.currentTarget.value)}
              disabled={identitySaving}
            />
            <small>
              <a
                href={musicbrainzSearchUrl("artist", artistName || "artist")}
                target="_blank"
                rel="noreferrer"
              >
                Search MusicBrainz for {artistName || "this Artist"}{" "}
                <IconExternalLink size={12} aria-hidden />
              </a>
            </small>
          </div>
          {identityError ? <MutationError error={identityError} /> : null}
          <div className="button-row">
            <Button
              variant="primary"
              icon={<IconCheck size={15} />}
              pending={identitySaving}
              onClick={() => void saveIdentityAndRetry()}
            >
              Save ID & find covers
            </Button>
            <Button
              variant="ghost"
              disabled={identitySaving}
              onClick={() => setIdentityDialogOpen(false)}
            >
              Cancel
            </Button>
          </div>
        </div>
      </Modal>
      {mergePair ? (
        <ReleaseMergeDialog
          key={`${mergePair.source.id}:${mergePair.target.id}`}
          opened
          source={mergePair.source}
          initialTarget={mergePair.target}
          onClose={() => setMergePair(null)}
          onMerged={() => {
            setMergePair(null);
            onReload();
          }}
        />
      ) : null}
      <ConfirmDialog
        opened={deleteDialogOpen}
        title={
          selectedCount === 1
            ? "Delete selected Release"
            : `Delete ${selectedCount} selected Releases`
        }
        intro={`This permanently removes ${selectedCount} selected Release${selectedCount === 1 ? "" : "s"} and their dependent catalog rows. It cannot be undone.`}
        consequence={
          deleteTracks
            ? "Memberships, credits, artwork, listener state and each Release's exclusive Tracks (plus unreferenced media assets) are permanently deleted. Tracks shared with another surviving Release are detached rather than deleted."
            : "Memberships, credits, artwork and listener state for each selected Release are deleted. Member Tracks survive without a Release."
        }
        confirmLabel={
          deleting
            ? `Deleting (${deleteProgress.completed}/${deleteProgress.total})…`
            : `Delete ${selectedCount} Release${selectedCount === 1 ? "" : "s"}`
        }
        destructive
        requirePhrase="DELETE"
        pending={deleting}
        error={deleteError}
        onCancel={() => {
          if (!deleting) {
            setDeleteDialogOpen(false);
            setDeleteError(null);
            setDeleteFailures([]);
          }
        }}
        onConfirm={() => void deleteSelectedReleases()}
        onResolveConflict={() => {
          setDeleteDialogOpen(false);
          setDeleteError(null);
          setDeleteFailures([]);
          onReload();
        }}
      >
        <div
          className="stack-sm"
          style={{
            maxHeight: 180,
            overflowY: "auto",
            padding: "8px 10px",
            border: "1px solid var(--border-control)",
            borderRadius: 6,
          }}
        >
          {Object.values(selected).map(({ release }) => (
            <div key={release.id} className="small row-between" style={{ gap: 8 }}>
              <span className="row-strong">{release.title}</span>
              <span className="muted-block">{release.originalYear}</span>
            </div>
          ))}
        </div>
        <div className="field">
          <Checkbox
            checked={deleteTracks}
            onChange={(event) => setDeleteTracks(event.currentTarget.checked)}
            label="Also delete each Release's exclusive Tracks (shared Tracks are detached)"
            disabled={deleting}
          />
        </div>
        {deleteFailures.length > 0 ? (
          <ul
            className="stack-sm"
            style={{ listStyle: "none", padding: 0 }}
            aria-label="Failed Release deletions"
          >
            {deleteFailures.map(({ release, message }) => (
              <li key={release.id} className="small field-error">
                <strong>{release.title}</strong>: {message}
              </li>
            ))}
          </ul>
        ) : null}
      </ConfirmDialog>
    </Panel>
  );
}
