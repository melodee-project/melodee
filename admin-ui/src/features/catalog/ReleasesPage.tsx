import { useState } from "react";
import { NavLink, useNavigate } from "react-router";
import { useDebouncedValue } from "@mantine/hooks";
import { IconDisc, IconRefresh, IconSearch } from "@tabler/icons-react";
import {
  getRelease,
  getReportCatalog,
  listReleases,
  type ReleaseSort,
  type SortDirection,
} from "../../api/endpoints";
import type { Release, ReleaseDetail } from "../../api/types";
import { useApiResource } from "../../shared/useApiResource";
import { useListNavigation } from "../../shared/useListNavigation";
import { usePageTitle } from "../../shared/usePageTitle";
import { formatCount, formatDateTime, humanizeToken } from "../../shared/format";
import { PageHeader, Panel, StatusPill } from "../../design-system/layout";
import { MetricGrid, type Metric } from "../../design-system/MetricGrid";
import { CatalogTabs } from "./CatalogTabs";
import { ArtworkThumbnail } from "./ArtworkThumbnail";
import { AsyncBoundary, EmptyState } from "../../design-system/AsyncBoundary";
import { DataTable, type Column } from "../../design-system/DataTable";
import { CursorFooter } from "../../design-system/Pagination";
import { Button, LinkButton } from "../../design-system/Button";

const DEFAULT_RELEASE_SORT: ReleaseSort = "updated";
const DEFAULT_RELEASE_DIRECTION: SortDirection = "desc";
const RELEASE_SORTS: ReadonlyArray<{ value: ReleaseSort; label: string }> = [
  { value: "updated", label: "Updated" },
  { value: "created", label: "Created" },
  { value: "mainArtist", label: "Main Artist" },
  { value: "release", label: "Release" },
  { value: "originalYear", label: "Original Year" },
];
const DIRECTIONS: ReadonlyArray<{ value: SortDirection; label: string }> = [
  { value: "desc", label: "Descending" },
  { value: "asc", label: "Ascending" },
];

function parseReleaseSort(value: string | null): ReleaseSort {
  return RELEASE_SORTS.some((option) => option.value === value)
    ? (value as ReleaseSort)
    : DEFAULT_RELEASE_SORT;
}

function parseDirection(value: string | null): SortDirection {
  return value === "asc" || value === "desc" ? value : DEFAULT_RELEASE_DIRECTION;
}

const COLUMNS: ReadonlyArray<Column<Release>> = [
  {
    key: "artwork",
    header: "Artwork",
    srOnlyHeader: true,
    width: "48px",
    render: (release) => <ArtworkThumbnail ownerKind="release" ownerId={release.id} />,
  },
  {
    key: "title",
    header: "Release",
    render: (release) => (
      <NavLink to={`/library/releases/${release.id}`} className="row-strong">
        {release.title}
      </NavLink>
    ),
  },
  {
    key: "artist",
    header: "Main artist",
    render: (release) => release.mainArtist.name,
  },
  {
    key: "kind",
    header: "Kind",
    render: (release) => (
      <StatusPill
        tone={release.kind === "virtual" ? "primary" : "neutral"}
        label={humanizeToken(release.kind)}
      />
    ),
  },
  {
    key: "classification",
    header: "Classification",
    render: (release) => humanizeToken(release.classification),
  },
  {
    key: "year",
    header: "Original year",
    numeric: true,
    render: (release) => release.originalYear,
  },
  {
    key: "created",
    header: "Created",
    render: (release) => formatDateTime(release.createdAtMillis),
  },
  {
    key: "updated",
    header: "Updated",
    render: (release) => formatDateTime(release.updatedAtMillis),
  },
  {
    key: "revision",
    header: "Revision",
    numeric: true,
    render: (release) => release.revision,
  },
  {
    key: "id",
    header: "Release ID",
    render: (release) => <span className="id-cell">{release.id}</span>,
  },
];

export function ReleasesPage() {
  usePageTitle("Library · Releases");
  const navigate = useNavigate();
  const navigation = useListNavigation();
  const [localFilter, setLocalFilter] = useState("");
  const [debouncedFilter] = useDebouncedValue(localFilter, 300);
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const sort = parseReleaseSort(navigation.params.get("sort"));
  const direction = parseDirection(navigation.params.get("direction"));
  const catalog = useApiResource(
    (signal) => getReportCatalog(signal),
    "releases-catalog-report",
  );

  const releases = useApiResource(
    (signal) =>
      listReleases(navigation.limit, navigation.cursor, signal, sort, direction),
    `releases:${navigation.limit}:${navigation.cursor ?? ""}:${sort}:${direction}`,
    { keepPreviousData: true },
  );
  const rows = releases.data?.items ?? [];
  const filtered = debouncedFilter
    ? rows.filter((release) =>
        `${release.title} ${release.mainArtist.name}`
          .toLowerCase()
          .includes(debouncedFilter.toLowerCase()),
      )
    : rows;
  const effectiveSelectedId = selectedId ?? filtered[0]?.id ?? null;
  const selected = rows.find((release) => release.id === effectiveSelectedId) ?? null;
  const detail = useApiResource(
    (signal) => getRelease(selectedId ?? "", signal),
    `release-detail:${selectedId ?? "none"}`,
    { enabled: Boolean(selectedId) },
  );

  const metrics: Metric[] = [
    {
      label: "Releases",
      value: catalog.data ? formatCount(catalog.data.releases) : "—",
      note: "Physical + virtual",
      unknown: !catalog.data,
      icon: <IconDisc size={22} />,
    },
    {
      label: "Memberships",
      value: catalog.data ? formatCount(catalog.data.memberships) : "—",
      note: "Track membership records",
      unknown: !catalog.data,
      icon: <IconDisc size={22} />,
    },
    {
      label: "Tracks",
      value: catalog.data ? formatCount(catalog.data.tracks) : "—",
      note: "Canonical identities",
      unknown: !catalog.data,
      icon: <IconDisc size={22} />,
    },
  ];

  return (
    <>
      <PageHeader
        title="Library · Releases"
        description="Browse canonical Releases and inspect their Track memberships. Original year stays stable; codec is a media-asset property, not a Release field."
        actions={
          <>
            <Button
              icon={<IconRefresh size={15} />}
              onClick={releases.reload}
              pending={releases.refreshing}
            >
              Refresh
            </Button>
            <LinkButton to="/library/releases/virtual">Virtual Releases</LinkButton>
            <LinkButton to="/search" icon={<IconSearch size={15} />}>
              Global search
            </LinkButton>
          </>
        }
      />
      <div className="toolbar">
        <label className="local-filter">
          <IconSearch size={15} aria-hidden="true" />
          <span className="visually-hidden">Filter Releases on this page</span>
          <input
            value={localFilter}
            onChange={(event) => setLocalFilter(event.target.value)}
            placeholder="Filter this page by title or Artist"
            aria-label="Filter Releases on this page"
          />
        </label>
        <label className="field-inline">
          <span>Sort</span>
          <select
            aria-label="Sort Releases"
            value={sort}
            onChange={(event) => {
              const next = parseReleaseSort(event.currentTarget.value);
              navigation.setFilter("sort", next === DEFAULT_RELEASE_SORT ? null : next);
            }}
          >
            {RELEASE_SORTS.map((option) => (
              <option key={option.value} value={option.value}>
                {option.label}
              </option>
            ))}
          </select>
        </label>
        <label className="field-inline">
          <span>Direction</span>
          <select
            aria-label="Sort direction for Releases"
            value={direction}
            onChange={(event) => {
              const next = parseDirection(event.currentTarget.value);
              navigation.setFilter(
                "direction",
                next === DEFAULT_RELEASE_DIRECTION ? null : next,
              );
            }}
          >
            {DIRECTIONS.map((option) => (
              <option key={option.value} value={option.value}>
                {option.label}
              </option>
            ))}
          </select>
        </label>
        <span className="filter-count">
          {filtered.length} of {rows.length} loaded rows
        </span>
        <span className="chip">Current-page filter</span>
      </div>
      <MetricGrid metrics={metrics} />
      <CatalogTabs />

      <div className="split">
        <Panel title="Releases" icon={<IconDisc size={17} />} flush>
          <AsyncBoundary
            status={releases.status}
            error={releases.error}
            data={releases.data}
            onRetry={releases.reload}
            isEmpty={rows.length === 0 && releases.status === "ready"}
            emptyTitle="No Releases"
            emptyBody="No Releases found."
            loadingLabel="Loading Releases"
            stale={releases.stale}
            updatedAt={releases.updatedAt}
          >
            <DataTable
              rows={filtered}
              columns={COLUMNS}
              rowKey={(release) => release.id}
              caption="Releases on this page"
              selectedKey={effectiveSelectedId}
              onSelect={(release) => setSelectedId(release.id)}
              onOpen={(release) => navigate(`/library/releases/${release.id}`)}
              minWidth={1120}
              empty={
                <EmptyState
                  title="No Release matches the filter"
                  actions={
                    <Button onClick={() => setLocalFilter("")}>Clear filter</Button>
                  }
                >
                  The filter applies only to the {rows.length} loaded rows.
                </EmptyState>
              }
              footer={
                <CursorFooter
                  pageSize={navigation.limit}
                  onPageSize={navigation.setLimit}
                  hasPrevious={navigation.hasPrevious}
                  hasNext={Boolean(releases.data?.nextCursor)}
                  onPrevious={navigation.previous}
                  onNext={() => {
                    const next = releases.data?.nextCursor;
                    if (next) navigation.next(next);
                  }}
                  busy={releases.refreshing}
                  shown={rows.length}
                  coverage="Showing this page only"
                />
              }
            />
          </AsyncBoundary>
        </Panel>

        <Panel title="Release inspector" className="inspector">
          {selected ? (
            <>
              <div className="detail-hero">
                <ArtworkThumbnail ownerKind="release" ownerId={selected.id} large />
                <div>
                  <h2>{selected.title}</h2>
                  <div className="hero-meta">
                    <span>{selected.mainArtist.name}</span>
                    <span className="mono">{selected.id}</span>
                  </div>
                </div>
              </div>
              <AsyncBoundary
                status={detail.status}
                error={detail.error}
                data={detail.data}
                onRetry={detail.reload}
              >
                {detail.data ? <ReleaseInspectorDetail detail={detail.data} /> : null}
              </AsyncBoundary>
              <div className="inspector-actions">
                <LinkButton to={`/library/releases/${selected.id}`} variant="primary">
                  Open Release
                </LinkButton>
                <LinkButton to={`/library/artwork/release/${selected.id}`}>
                  Artwork
                </LinkButton>
              </div>
            </>
          ) : (
            <div className="inspector-empty">
              Select a Release row to inspect its returned Track memberships.
            </div>
          )}
        </Panel>
      </div>
    </>
  );
}

function ReleaseInspectorDetail({ detail }: { detail: ReleaseDetail }) {
  return (
    <dl className="kv">
      <dt>Kind</dt>
      <dd>{humanizeToken(detail.kind)}</dd>
      <dt>Classification</dt>
      <dd>{humanizeToken(detail.classification)}</dd>
      <dt>Original year</dt>
      <dd>{detail.originalYear}</dd>
      <dt>Revision</dt>
      <dd>{detail.revision}</dd>
      <dt>Memberships</dt>
      <dd>{formatCount(detail.tracks.length)} returned</dd>
    </dl>
  );
}
