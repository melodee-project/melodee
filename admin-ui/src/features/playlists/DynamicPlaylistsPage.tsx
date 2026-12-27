import { useEffect, useMemo, useRef, useState } from "react";
import { Link } from "react-router";
import { useMediaQuery } from "@mantine/hooks";
import {
  IconDownload,
  IconFileImport,
  IconMinus,
  IconPlus,
  IconRefresh,
  IconShare,
  IconStar,
  IconTrash,
} from "@tabler/icons-react";
import { ApiError, isAborted } from "../../api/errors";
import {
  adminDeleteDynamicPlaylist,
  adminExportDynamicPlaylistDefinition,
  listAdminDynamicPlaylists,
  adminSetDynamicPlaylistActive,
  exportDynamicPlaylistDefinition,
  listDynamicPlaylistDefinitions,
  retireDynamicPlaylistDefinition,
  setDynamicPlaylistActive,
} from "../../api/endpoints";
import type {
  DynamicPlaylistDefinition,
  DynamicPlaylistPage,
  DynamicPlaylistResultPolicy,
} from "../../api/types";
import { useApiResource } from "../../shared/useApiResource";
import { useMutation } from "../../shared/useMutation";
import { useListNavigation } from "../../shared/useListNavigation";
import { usePageTitle } from "../../shared/usePageTitle";
import { downloadJson } from "../../shared/download";
import { formatDateTime } from "../../shared/format";
import { PageHeader, Panel, StatusPill } from "../../design-system/layout";
import {
  AsyncBoundary,
  EmptyState,
  MutationError,
} from "../../design-system/AsyncBoundary";
import { DataTable, type Column } from "../../design-system/DataTable";
import { CursorFooter } from "../../design-system/Pagination";
import { Button, LinkButton } from "../../design-system/Button";
import { ConfirmDialog } from "../../design-system/ConfirmDialog";
import { ArtworkThumbnail } from "../catalog/ArtworkThumbnail";
import {
  PLAYLIST_TEMPLATES,
  RESULT_ORDERS,
  definitionFilename,
  policyLabel,
  usesCommunityScope,
} from "./dynamicPlaylist";
import { CommunityRatingSharingDialog } from "./CommunityRatingSharingDialog";
import { PlaylistExportDialog } from "./PlaylistExportDialog";

type TabKey = "catalog" | "mine" | "shared";

const TABS: ReadonlyArray<{ key: TabKey; label: string }> = [
  { key: "catalog", label: "Catalog templates" },
  { key: "mine", label: "My playlists" },
  { key: "shared", label: "Shared with me" },
];

const STATE_OPTIONS = [
  { value: "all", label: "All states" },
  { value: "active", label: "Active" },
  { value: "inactive", label: "Inactive" },
];

const VISIBILITY_OPTIONS = [
  { value: "", label: "Any visibility" },
  { value: "private", label: "Private" },
  { value: "public", label: "Public" },
];

const ORDER_OPTIONS = [
  { value: "", label: "Any saved order" },
  ...RESULT_ORDERS.map((order) => ({ value: order.value, label: order.label })),
];

const LIST_SORT_OPTIONS = [
  { value: "title_asc", label: "Title A–Z" },
  { value: "updated_desc", label: "Recently updated" },
];

type FilterState = {
  q?: string;
  state?: "active" | "inactive" | "all";
  visibility?: "private" | "public";
  order?: DynamicPlaylistResultPolicy["order"];
  listSort?: "title_asc" | "updated_desc";
};

function parseFilters(params: URLSearchParams): FilterState {
  const read = (name: string) => {
    const value = params.get(name);
    return value === null || value === "" ? undefined : value;
  };
  const state = read("state");
  const visibility = read("visibility");
  const order = read("order");
  const listSort = read("listSort") ?? read("sort");
  return {
    ...(read("q") ? { q: read("q") } : {}),
    ...(state === "active" || state === "inactive" || state === "all" ? { state } : {}),
    ...(visibility === "private" || visibility === "public" ? { visibility } : {}),
    ...(order && RESULT_ORDERS.some((candidate) => candidate.value === order)
      ? { order: order as DynamicPlaylistResultPolicy["order"] }
      : {}),
    ...(listSort === "title_asc" || listSort === "updated_desc" ? { listSort } : {}),
  };
}

function tabFrom(value: string | null): TabKey {
  return value === "mine" || value === "shared" ? value : "catalog";
}

function scopeForTab(tab: TabKey): "catalog" | "personal" {
  return tab === "catalog" ? "catalog" : "personal";
}

function scopeLabel(definition: DynamicPlaylistDefinition): string {
  return definition.managementScope === "catalog"
    ? "Catalog template"
    : "Personal definition";
}

function PlaylistBadges({ definition }: { definition: DynamicPlaylistDefinition }) {
  return (
    <div className="chips">
      <StatusPill
        tone={definition.isActive ? "success" : "neutral"}
        label={definition.isActive ? "Active" : "Inactive"}
      />
      <StatusPill
        tone={definition.visibility === "public" ? "info" : "neutral"}
        label={definition.visibility === "public" ? "Public" : "Private"}
      />
      <span className="chip">{scopeLabel(definition)}</span>
      <span className="chip">
        {definition.managementScope === "catalog"
          ? "Evaluated per listener"
          : "Current account"}
      </span>
      {usesCommunityScope(definition.mqlQuery) ? (
        <span className="chip">Community fields</span>
      ) : null}
      {definition.resultPolicy === null ? (
        <span className="chip">Legacy result policy</span>
      ) : null}
    </div>
  );
}

export function DynamicPlaylistsPage() {
  usePageTitle("Dynamic Playlists");
  const nav = useListNavigation();
  const mobile = useMediaQuery("(max-width: 720px)");
  const tab = tabFrom(nav.params.get("tab"));
  const filters = useMemo(() => parseFilters(nav.params), [nav.params]);
  const paramsRef = useRef(nav.params);
  const setFilterRef = useRef(nav.setFilter);

  useEffect(() => {
    paramsRef.current = nav.params;
    setFilterRef.current = nav.setFilter;
  }, [nav.params, nav.setFilter]);

  const initialQuery = nav.params.get("q") ?? "";
  const [searchText, setSearchText] = useState(initialQuery);
  const [sharingOpen, setSharingOpen] = useState(false);
  const [stateTarget, setStateTarget] = useState<{
    definition: DynamicPlaylistDefinition;
    desired: boolean;
  } | null>(null);
  const [deleteTarget, setDeleteTarget] = useState<DynamicPlaylistDefinition | null>(
    null,
  );
  const [exportTarget, setExportTarget] = useState<DynamicPlaylistDefinition | null>(
    null,
  );
  const [downloadError, setDownloadError] = useState<ApiError | null>(null);
  const [downloadingId, setDownloadingId] = useState<string | null>(null);

  useEffect(() => {
    const timer = window.setTimeout(() => {
      const current = paramsRef.current.get("q") ?? "";
      const next = searchText.trim();
      if (current === next) return;
      setFilterRef.current("q", next.length > 0 ? next : null);
    }, 300);
    return () => window.clearTimeout(timer);
  }, [searchText]);

  const queryFilters = useMemo(
    () => ({
      ...filters,
      limit: nav.limit,
      cursor: nav.cursor,
    }),
    [filters, nav.limit, nav.cursor],
  );

  const resource = useApiResource<DynamicPlaylistPage>(
    (signal) => {
      if (tab === "catalog") return listAdminDynamicPlaylists(queryFilters, signal);
      return listDynamicPlaylistDefinitions(
        {
          view: tab,
          q: queryFilters.q,
          ...(tab === "mine" ? { state: queryFilters.state } : {}),
          ...(tab === "mine" ? { visibility: queryFilters.visibility } : {}),
          order: queryFilters.order,
          listSort: queryFilters.listSort,
          limit: queryFilters.limit,
          cursor: queryFilters.cursor,
        },
        signal,
      );
    },
    `dynamic-playlists:${tab}:${JSON.stringify(queryFilters)}`,
    { keepPreviousData: true },
  );

  const stateMutation = useMutation(
    async (definition: DynamicPlaylistDefinition, desired: boolean) =>
      definition.managementScope === "catalog"
        ? adminSetDynamicPlaylistActive(definition.id, {
            revision: definition.revision,
            isActive: desired,
          })
        : setDynamicPlaylistActive(definition.id, {
            revision: definition.revision,
            isActive: desired,
          }),
  );
  const deleteMutation = useMutation((definition: DynamicPlaylistDefinition) =>
    definition.managementScope === "catalog"
      ? adminDeleteDynamicPlaylist(definition.id, definition.revision)
      : retireDynamicPlaylistDefinition(definition.id, definition.revision),
  );

  const applyState = async () => {
    if (!stateTarget) return;
    const result = await stateMutation.run(stateTarget.definition, stateTarget.desired);
    if (result) {
      setStateTarget(null);
      resource.reload();
    }
  };

  const applyDelete = async () => {
    if (!deleteTarget) return;
    const result = await deleteMutation.run(deleteTarget);
    if (result !== null) {
      setDeleteTarget(null);
      resource.reload();
    }
  };

  const downloadDefinition = async (definition: DynamicPlaylistDefinition) => {
    setDownloadError(null);
    setDownloadingId(definition.id);
    try {
      const document =
        definition.managementScope === "catalog"
          ? await adminExportDynamicPlaylistDefinition(
              definition.id,
              definition.revision,
            )
          : await exportDynamicPlaylistDefinition(definition.id, definition.revision);
      downloadJson(definitionFilename(definition.title), document);
    } catch (caught) {
      if (isAborted(caught)) return;
      setDownloadError(
        caught instanceof ApiError
          ? caught
          : new ApiError({ kind: "contract", status: 0, code: "unexpected_error" }),
      );
    } finally {
      setDownloadingId(null);
    }
  };

  const filtersActive =
    Boolean(filters.q) ||
    Boolean(filters.order) ||
    (tab !== "shared" &&
      ((filters.state !== undefined && filters.state !== "all") ||
        Boolean(filters.visibility)));

  const clearFilters = () => {
    setSearchText("");
    nav.reset(["q", "state", "visibility", "order"]);
  };

  const changeTab = (next: TabKey) => {
    setSearchText("");
    nav.setFilters(
      { tab: next },
      next === "shared" || tab === "shared"
        ? ["state", "visibility", "q", "order"]
        : [],
    );
  };

  const actions = (definition: DynamicPlaylistDefinition) => (
    <div className="row-actions">
      <LinkButton to={`/library/playlists/${definition.id}`}>View</LinkButton>
      {definition.permissions.canEdit ? (
        <LinkButton to={`/library/playlists/${definition.id}/edit`}>Edit</LinkButton>
      ) : null}
      {definition.permissions.canCopy ? (
        <LinkButton
          to={`/library/playlists/new?scope=${scopeForTab(tab)}&copyFrom=${definition.id}`}
        >
          Duplicate
        </LinkButton>
      ) : null}
      {definition.permissions.canActivate ? (
        <Button
          compact
          icon={definition.isActive ? <IconMinus size={13} /> : <IconStar size={13} />}
          onClick={() => setStateTarget({ definition, desired: !definition.isActive })}
        >
          {definition.isActive ? "Deactivate" : "Activate"}
        </Button>
      ) : null}
      {definition.permissions.canExportDefinition ? (
        <Button
          compact
          icon={<IconDownload size={13} />}
          pending={downloadingId === definition.id}
          onClick={() => void downloadDefinition(definition)}
        >
          Definition
        </Button>
      ) : null}
      {definition.permissions.canExportSnapshot ? (
        <Button
          compact
          icon={<IconDownload size={13} />}
          onClick={() => setExportTarget(definition)}
        >
          Snapshot
        </Button>
      ) : null}
      {definition.permissions.canManageArtwork ? (
        <LinkButton to={`/library/artwork/playlist/${definition.id}`}>Cover</LinkButton>
      ) : null}
      {definition.permissions.canDelete ? (
        <Button
          compact
          variant="danger"
          icon={<IconTrash size={13} />}
          onClick={() => setDeleteTarget(definition)}
        >
          Delete
        </Button>
      ) : null}
    </div>
  );

  const columns: ReadonlyArray<Column<DynamicPlaylistDefinition>> = [
    {
      key: "title",
      header: "Title",
      render: (definition) => (
        <div className="coverrow">
          <ArtworkThumbnail ownerKind="playlist" ownerId={definition.id} />
          <div style={{ minWidth: 0 }}>
            <Link className="row-strong" to={`/library/playlists/${definition.id}`}>
              {definition.title}
            </Link>
            <span className="row-sub">
              {definition.description || "No description"}
            </span>
          </div>
        </div>
      ),
    },
    {
      key: "scope",
      header: "Management",
      render: (definition) => (
        <div>
          <span>{scopeLabel(definition)}</span>
          <span className="row-sub mono">
            {definition.managementScope === "personal"
              ? `Owner ${definition.ownerId}`
              : "Any catalog administrator"}
          </span>
        </div>
      ),
    },
    {
      key: "state",
      header: "State",
      render: (definition) => (
        <div className="chips">
          <StatusPill
            tone={definition.isActive ? "success" : "neutral"}
            label={definition.isActive ? "Active" : "Inactive"}
          />
          <StatusPill
            tone={definition.visibility === "public" ? "info" : "neutral"}
            label={definition.visibility === "public" ? "Public" : "Private"}
          />
        </div>
      ),
    },
    {
      key: "policy",
      header: "Order / maximum",
      render: (definition) => (
        <div>
          <span>{policyLabel(definition.resultPolicy)}</span>
          {definition.resultPolicy === null ? (
            <span className="row-sub">Explicit upgrade required</span>
          ) : null}
        </div>
      ),
    },
    {
      key: "updated",
      header: "Updated",
      render: (definition) => (
        <div>
          <span>{formatDateTime(definition.updatedAtMillis)}</span>
          <span className="row-sub">Revision {definition.revision}</span>
        </div>
      ),
    },
    {
      key: "actions",
      header: <span className="visually-hidden">Actions</span>,
      srOnlyHeader: true,
      render: (definition) => actions(definition),
    },
  ];

  const cards = (rows: ReadonlyArray<DynamicPlaylistDefinition>) => (
    <ul className="playlist-cards" aria-label="Dynamic playlist definitions">
      {rows.map((definition) => (
        <li key={definition.id} className="panel playlist-card">
          <div className="panel-body">
            <div className="coverrow">
              <ArtworkThumbnail ownerKind="playlist" ownerId={definition.id} />
              <div style={{ minWidth: 0 }}>
                <Link className="row-strong" to={`/library/playlists/${definition.id}`}>
                  {definition.title}
                </Link>
                <span className="row-sub">
                  {definition.description || "No description"}
                </span>
              </div>
            </div>
            <PlaylistBadges definition={definition} />
            <dl className="kv playlist-card-meta">
              <dt>Policy</dt>
              <dd>{policyLabel(definition.resultPolicy)}</dd>
              <dt>Updated</dt>
              <dd>
                {formatDateTime(definition.updatedAtMillis)} · revision{" "}
                {definition.revision}
              </dd>
              <dt>Management</dt>
              <dd>{scopeLabel(definition)}</dd>
            </dl>
            {actions(definition)}
          </div>
        </li>
      ))}
    </ul>
  );

  const emptyActions =
    tab === "catalog" ? (
      <div className="button-row">
        <LinkButton
          variant="primary"
          to="/library/playlists/new?scope=catalog"
          icon={<IconPlus size={14} />}
        >
          New playlist
        </LinkButton>
        <LinkButton
          to="/library/playlists/import?scope=catalog"
          icon={<IconFileImport size={14} />}
        >
          Import JSON
        </LinkButton>
      </div>
    ) : tab === "mine" ? (
      <LinkButton
        variant="primary"
        to="/library/playlists/new?scope=personal"
        icon={<IconPlus size={14} />}
      >
        New personal playlist
      </LinkButton>
    ) : null;

  const onlyInactiveFilter =
    tab !== "shared" &&
    filters.state === "inactive" &&
    !filters.q &&
    !filters.visibility &&
    !filters.order;
  const emptyView = onlyInactiveFilter ? (
    <EmptyState title="No inactive definitions">
      <p>
        No definition in this scope is currently inactive. Inactive definitions stay
        editable and exportable while hidden from listener discovery.
      </p>
    </EmptyState>
  ) : filtersActive ? (
    <EmptyState
      title="No definitions match these filters"
      actions={<Button onClick={clearFilters}>Clear filters</Button>}
    >
      <p>
        The server returned no definitions for this search and filter combination. This
        is not an empty catalog; clear the filters to see the full scope.
        {tab === "shared"
          ? " Shared definitions are always active and public, so inactive/private filters do not apply."
          : ""}
      </p>
    </EmptyState>
  ) : tab === "shared" ? (
    <EmptyState title="No public personal definitions are shared with you">
      <p>
        Another account&apos;s active public personal definitions appear here read-only.
        Private definitions are never exposed, and this view cannot activate, edit or
        delete them. Use Duplicate to create your own copy.
      </p>
    </EmptyState>
  ) : tab === "mine" ? (
    <EmptyState title="You have no personal dynamic playlists" actions={emptyActions}>
      <p>
        Create a personal definition or copy a public one. Personal definitions default
        to private, inactive, random order and 100 Tracks.
      </p>
    </EmptyState>
  ) : (
    <EmptyState title="No catalog Dynamic Playlists" actions={emptyActions}>
      <p>
        No catalog template exists yet. Create a definition or import a JSON definition
        to begin. Imported definitions are never activated automatically.
      </p>
    </EmptyState>
  );

  return (
    <div className="stack">
      <PageHeader
        title="Dynamic Playlists"
        description="MQL-backed definitions with an explicit result policy. Definition metadata, evaluated previews and snapshot downloads are separate actions."
        actions={
          <div className="button-row">
            <LinkButton
              variant="primary"
              to={`/library/playlists/new?scope=${scopeForTab(tab)}`}
              icon={<IconPlus size={14} />}
            >
              New playlist
            </LinkButton>
            <LinkButton
              to={`/library/playlists/import?scope=${scopeForTab(tab)}`}
              icon={<IconFileImport size={14} />}
            >
              Import JSON
            </LinkButton>
            <Button icon={<IconShare size={14} />} onClick={() => setSharingOpen(true)}>
              My rating sharing
            </Button>
          </div>
        }
      />

      <Panel flush>
        <div className="tabs" role="tablist" aria-label="Dynamic playlist scopes">
          {TABS.map((item, index) => (
            <button
              key={item.key}
              type="button"
              role="tab"
              id={`playlists-tab-${item.key}`}
              aria-selected={tab === item.key}
              aria-controls="playlists-panel"
              tabIndex={tab === item.key ? 0 : -1}
              className={`tab${tab === item.key ? " active" : ""}`}
              onClick={() => changeTab(item.key)}
              onKeyDown={(event) => {
                if (event.key !== "ArrowRight" && event.key !== "ArrowLeft") return;
                event.preventDefault();
                const offset = event.key === "ArrowRight" ? 1 : -1;
                const next = TABS[(index + offset + TABS.length) % TABS.length];
                if (next) changeTab(next.key);
              }}
            >
              {item.label}
            </button>
          ))}
        </div>
        <div
          className="panel-body"
          role="tabpanel"
          id="playlists-panel"
          aria-labelledby={`playlists-tab-${tab}`}
        >
          {downloadError ? (
            <MutationError error={downloadError} onReRead={resource.reload} />
          ) : null}

          <div className="toolbar" role="search" aria-label="Filter dynamic playlists">
            <label className="search">
              <span className="visually-hidden">Search title or description</span>
              <input
                value={searchText}
                placeholder="Search title or description"
                onChange={(event) => setSearchText(event.currentTarget.value)}
                aria-label="Search title or description"
              />
            </label>
            {tab !== "shared" ? (
              <>
                <label className="field-inline">
                  <span>State</span>
                  <select
                    aria-label="Active state filter"
                    value={filters.state ?? "all"}
                    onChange={(event) => {
                      const value = event.currentTarget.value;
                      nav.setFilter("state", value === "all" ? null : value);
                    }}
                  >
                    {STATE_OPTIONS.map((option) => (
                      <option key={option.value} value={option.value}>
                        {option.label}
                      </option>
                    ))}
                  </select>
                </label>
                <label className="field-inline">
                  <span>Visibility</span>
                  <select
                    aria-label="Visibility filter"
                    value={filters.visibility ?? ""}
                    onChange={(event) =>
                      nav.setFilter("visibility", event.currentTarget.value || null)
                    }
                  >
                    {VISIBILITY_OPTIONS.map((option) => (
                      <option key={option.value} value={option.value}>
                        {option.label}
                      </option>
                    ))}
                  </select>
                </label>
              </>
            ) : null}
            <label className="field-inline">
              <span>Saved order</span>
              <select
                aria-label="Saved result order filter"
                value={filters.order ?? ""}
                onChange={(event) =>
                  nav.setFilter("order", event.currentTarget.value || null)
                }
              >
                {ORDER_OPTIONS.map((option) => (
                  <option key={option.value} value={option.value}>
                    {option.label}
                  </option>
                ))}
              </select>
            </label>
            <label className="field-inline">
              <span>Sort</span>
              <select
                aria-label="List sort"
                value={filters.listSort ?? "title_asc"}
                onChange={(event) =>
                  nav.setFilter(
                    "listSort",
                    event.currentTarget.value === "title_asc"
                      ? null
                      : event.currentTarget.value,
                  )
                }
              >
                {LIST_SORT_OPTIONS.map((option) => (
                  <option key={option.value} value={option.value}>
                    {option.label}
                  </option>
                ))}
              </select>
            </label>
            <Button compact icon={<IconRefresh size={13} />} onClick={resource.reload}>
              Refresh
            </Button>
          </div>

          {tab === "shared" ? (
            <p className="muted-block">
              Shared definitions are other accounts&apos; active public personal
              playlists. They are read-only; inactive/private filters and lifecycle
              actions are not offered here.
            </p>
          ) : null}
          {tab === "catalog" ? (
            <p className="muted-block">
              Catalog templates are evaluated with the viewing listener&apos;s own
              preferences and history. A public template never publishes an
              author&apos;s private facts.
            </p>
          ) : null}

          <AsyncBoundary
            status={resource.status}
            error={resource.error}
            data={resource.data}
            onRetry={resource.reload}
            stale={resource.stale}
            updatedAt={resource.updatedAt}
          >
            {resource.data ? (
              <>
                {resource.data.items.length === 0 ? (
                  emptyView
                ) : mobile ? (
                  cards(resource.data.items)
                ) : (
                  <DataTable
                    rows={resource.data.items}
                    columns={columns}
                    rowKey={(definition) => definition.id}
                    caption={`Dynamic playlist definitions · ${tab}`}
                    minWidth={980}
                  />
                )}
                <CursorFooter
                  pageSize={nav.limit}
                  onPageSize={nav.setLimit}
                  hasPrevious={nav.hasPrevious}
                  hasNext={Boolean(resource.data.nextCursor)}
                  onPrevious={nav.previous}
                  onNext={() => {
                    if (resource.data?.nextCursor) nav.next(resource.data.nextCursor);
                  }}
                  busy={resource.refreshing}
                  shown={resource.data.items.length}
                  totalKnown={null}
                  coverage="Cursor pagination · no catalog-wide total is inferred"
                />
                <p className="muted-block">
                  Showing {resource.data.items.length} definitions on this page. Row
                  actions are derived from the server permissions for each definition;
                  hiding a control is not authorization.
                </p>
              </>
            ) : null}
          </AsyncBoundary>
        </div>
      </Panel>

      <ConfirmDialog
        opened={stateTarget !== null}
        title={
          stateTarget?.desired
            ? "Activate this definition?"
            : "Deactivate this definition?"
        }
        intro={
          stateTarget
            ? `${stateTarget.definition.title} will be explicitly ${
                stateTarget.desired ? "activated" : "deactivated"
              } at revision ${stateTarget.definition.revision}.`
            : undefined
        }
        entity={
          stateTarget
            ? {
                label: stateTarget.definition.title,
                value: stateTarget.definition.id,
                detail: `${scopeLabel(stateTarget.definition)} · ${policyLabel(
                  stateTarget.definition.resultPolicy,
                )}`,
              }
            : undefined
        }
        consequence={
          stateTarget?.desired
            ? "An active definition is discoverable by listeners and saved evaluations may start. It is evaluated with each listener's own context."
            : "A deactivated definition stays editable and keeps its artwork, but disappears from listener discovery. Existing saved evaluations fail their next read; this does not delete Track files or listener state."
        }
        confirmLabel={stateTarget?.desired ? "Activate now" : "Deactivate now"}
        pending={stateMutation.pending}
        error={stateMutation.error}
        onCancel={() => setStateTarget(null)}
        onConfirm={() => void applyState()}
      />

      <ConfirmDialog
        opened={deleteTarget !== null}
        title="Retire this definition?"
        intro={
          deleteTarget
            ? `${deleteTarget.title} will be retired at revision ${deleteTarget.revision}.`
            : undefined
        }
        entity={
          deleteTarget
            ? {
                label: deleteTarget.title,
                value: deleteTarget.id,
                detail: `${scopeLabel(deleteTarget)} · ${policyLabel(
                  deleteTarget.resultPolicy,
                )}`,
              }
            : undefined
        }
        consequence="Retirement is not the same as deactivation. A retired definition cannot be reactivated; the identity, metadata and saved evaluations are removed from ordinary management. No Track file or listener state is deleted."
        confirmLabel="Retire definition"
        destructive
        pending={deleteMutation.pending}
        error={deleteMutation.error}
        onCancel={() => setDeleteTarget(null)}
        onConfirm={() => void applyDelete()}
        onResolveConflict={resource.reload}
      >
        <p className="muted-block">
          Prefer keeping the definition? Close this dialog and choose{" "}
          <strong>Deactivate</strong> instead; deactivation keeps the definition
          editable and reactivatable.
        </p>
        {deleteTarget?.permissions.canActivate ? (
          <Button
            onClick={() => {
              setStateTarget({ definition: deleteTarget, desired: false });
              setDeleteTarget(null);
            }}
          >
            Deactivate instead
          </Button>
        ) : null}
      </ConfirmDialog>

      <CommunityRatingSharingDialog
        opened={sharingOpen}
        onClose={() => setSharingOpen(false)}
      />

      {exportTarget ? (
        <PlaylistExportDialog
          opened={exportTarget !== null}
          definition={exportTarget}
          onClose={() => setExportTarget(null)}
        />
      ) : null}

      <p className="muted-block">
        {PLAYLIST_TEMPLATES.length} built-in MQL template{" "}
        {PLAYLIST_TEMPLATES.length === 1 ? "predicate is" : "predicates are"} available
        in the editor. Templates never activate or publish a definition automatically.
      </p>
    </div>
  );
}
