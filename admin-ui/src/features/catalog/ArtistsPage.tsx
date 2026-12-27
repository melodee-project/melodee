import { useState } from "react";
import { NavLink, useNavigate } from "react-router";
import { useDebouncedValue } from "@mantine/hooks";
import { IconRefresh, IconSearch, IconUsers } from "@tabler/icons-react";
import {
  getReportCatalog,
  listArtists,
  type ArtistSort,
  type SortDirection,
} from "../../api/endpoints";
import type { Artist } from "../../api/types";
import { useApiResource } from "../../shared/useApiResource";
import { useListNavigation } from "../../shared/useListNavigation";
import { usePageTitle } from "../../shared/usePageTitle";
import { formatCount, formatDateTime } from "../../shared/format";
import { PageHeader, Panel } from "../../design-system/layout";
import { MetricGrid, type Metric } from "../../design-system/MetricGrid";
import { CatalogTabs } from "./CatalogTabs";
import { ArtworkThumbnail } from "./ArtworkThumbnail";
import { AsyncBoundary, EmptyState } from "../../design-system/AsyncBoundary";
import { DataTable, type Column } from "../../design-system/DataTable";
import { CursorFooter } from "../../design-system/Pagination";
import { Button, LinkButton } from "../../design-system/Button";

const DEFAULT_ARTIST_SORT: ArtistSort = "created";
const DEFAULT_ARTIST_DIRECTION: SortDirection = "desc";
const ARTIST_SORTS: ReadonlyArray<{ value: ArtistSort; label: string }> = [
  { value: "created", label: "Created" },
  { value: "artist", label: "Artist" },
];
const DIRECTIONS: ReadonlyArray<{ value: SortDirection; label: string }> = [
  { value: "desc", label: "Descending" },
  { value: "asc", label: "Ascending" },
];

function parseArtistSort(value: string | null): ArtistSort {
  return ARTIST_SORTS.some((option) => option.value === value)
    ? (value as ArtistSort)
    : DEFAULT_ARTIST_SORT;
}

function parseDirection(value: string | null): SortDirection {
  return value === "asc" || value === "desc" ? value : DEFAULT_ARTIST_DIRECTION;
}

const COLUMNS: ReadonlyArray<Column<Artist>> = [
  {
    key: "artwork",
    header: "Artwork",
    srOnlyHeader: true,
    width: "48px",
    render: (artist) => <ArtworkThumbnail ownerKind="artist" ownerId={artist.id} />,
  },
  {
    key: "name",
    header: "Artist",
    render: (artist) => (
      <NavLink
        to={`/library/artists/${artist.id}`}
        state={{ artist }}
        className="row-strong"
      >
        {artist.name}
      </NavLink>
    ),
  },
  {
    key: "created",
    header: "Created",
    render: (artist) => formatDateTime(artist.createdAtMillis),
  },
  {
    key: "id",
    header: "Artist ID",
    render: (artist) => <span className="id-cell">{artist.id}</span>,
  },
  {
    key: "counts",
    header: "Release counts",
    render: () => (
      <span className="subtle" title="Release counts are not available from this view">
        — (not returned)
      </span>
    ),
  },
];

export function ArtistsPage() {
  usePageTitle("Library · Artists");
  const navigate = useNavigate();
  const navigation = useListNavigation();
  const [localFilter, setLocalFilter] = useState("");
  const [debouncedFilter] = useDebouncedValue(localFilter, 300);
  const [selectedId, setSelectedId] = useState<string | null>(null);

  const sort = parseArtistSort(navigation.params.get("sort"));
  const direction = parseDirection(navigation.params.get("direction"));
  const catalog = useApiResource(
    (signal) => getReportCatalog(signal),
    "artists-catalog-report",
  );
  const artists = useApiResource(
    (signal) =>
      listArtists(navigation.limit, navigation.cursor, signal, sort, direction),
    `artists:${navigation.limit}:${navigation.cursor ?? ""}:${sort}:${direction}`,
    { keepPreviousData: true },
  );
  const rows = artists.data?.items ?? [];
  const filtered = debouncedFilter
    ? rows.filter((artist) =>
        artist.name.toLowerCase().includes(debouncedFilter.toLowerCase()),
      )
    : rows;
  const effectiveSelectedId = selectedId ?? filtered[0]?.id ?? null;
  const selected = rows.find((artist) => artist.id === effectiveSelectedId) ?? null;

  const metrics: Metric[] = [
    {
      label: "Artists",
      value: catalog.data ? formatCount(catalog.data.artists) : "—",
      note: "Canonical identities",
      unknown: !catalog.data,
      icon: <IconUsers size={22} />,
    },
    {
      label: "System Artists",
      value: catalog.data ? formatCount(catalog.data.systemArtists) : "—",
      note: "Separate report count",
      unknown: !catalog.data,
      icon: <IconUsers size={22} />,
    },
    {
      label: "Releases",
      value: catalog.data ? formatCount(catalog.data.releases) : "—",
      note: "Catalog total",
      unknown: !catalog.data,
      icon: <IconUsers size={22} />,
    },
  ];

  return (
    <>
      <PageHeader
        title="Library · Artists"
        description="Browse canonical Artist identities and open one to review its Releases, aliases and editorial locks."
        actions={
          <>
            <Button
              icon={<IconRefresh size={15} />}
              onClick={artists.reload}
              pending={artists.refreshing}
            >
              Refresh
            </Button>
            <LinkButton to="/search" icon={<IconSearch size={15} />}>
              Global search
            </LinkButton>
          </>
        }
      />
      <div className="toolbar">
        <label className="local-filter">
          <IconSearch size={15} aria-hidden="true" />
          <span className="visually-hidden">Filter Artists on this page</span>
          <input
            value={localFilter}
            onChange={(event) => setLocalFilter(event.target.value)}
            placeholder="Filter this page by Artist name"
            aria-label="Filter Artists on this page by name"
          />
        </label>
        <label className="field-inline">
          <span>Sort</span>
          <select
            aria-label="Sort Artists"
            value={sort}
            onChange={(event) => {
              const next = parseArtistSort(event.currentTarget.value);
              navigation.setFilter("sort", next === DEFAULT_ARTIST_SORT ? null : next);
            }}
          >
            {ARTIST_SORTS.map((option) => (
              <option key={option.value} value={option.value}>
                {option.label}
              </option>
            ))}
          </select>
        </label>
        <label className="field-inline">
          <span>Direction</span>
          <select
            aria-label="Sort direction for Artists"
            value={direction}
            onChange={(event) => {
              const next = parseDirection(event.currentTarget.value);
              navigation.setFilter(
                "direction",
                next === DEFAULT_ARTIST_DIRECTION ? null : next,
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
        <Panel title="Artists" icon={<IconUsers size={17} />} flush>
          <AsyncBoundary
            status={artists.status}
            error={artists.error}
            data={artists.data}
            onRetry={artists.reload}
            isEmpty={rows.length === 0 && artists.status === "ready"}
            emptyTitle="No Artists"
            emptyBody="No Artists found."
            loadingLabel="Loading Artists"
            stale={artists.stale}
            updatedAt={artists.updatedAt}
          >
            <DataTable
              rows={filtered}
              columns={COLUMNS}
              rowKey={(artist) => artist.id}
              caption="Artists on this page"
              selectedKey={effectiveSelectedId}
              onSelect={(artist) => setSelectedId(artist.id)}
              onOpen={(artist) =>
                navigate(`/library/artists/${artist.id}`, { state: { artist } })
              }
              minWidth={850}
              empty={
                <EmptyState
                  title="No Artist matches the filter"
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
                  hasNext={Boolean(artists.data?.nextCursor)}
                  onPrevious={navigation.previous}
                  onNext={() => {
                    const next = artists.data?.nextCursor;
                    if (next) navigation.next(next);
                  }}
                  busy={artists.refreshing}
                  shown={rows.length}
                  coverage="Showing this page only"
                />
              }
            />
          </AsyncBoundary>
        </Panel>

        <Panel title="Artist inspector" className="inspector">
          {selected ? (
            <>
              <div className="detail-hero">
                <ArtworkThumbnail ownerKind="artist" ownerId={selected.id} large />
                <div>
                  <h2>{selected.name}</h2>
                  <div className="hero-meta">
                    <span className="mono">{selected.id}</span>
                  </div>
                </div>
              </div>
              <dl className="kv">
                <dt>Canonical name</dt>
                <dd>{selected.name}</dd>
                <dt>Artist id</dt>
                <dd className="mono-value">{selected.id}</dd>
                <dt>Release counts</dt>
                <dd className="subtle">Not available</dd>
              </dl>
              <div className="inspector-actions">
                <LinkButton
                  to={`/library/artists/${selected.id}`}
                  state={{ artist: selected }}
                  variant="primary"
                >
                  Open Artist
                </LinkButton>
                <LinkButton to={`/library/artwork/artist/${selected.id}`}>
                  Artwork
                </LinkButton>
                <LinkButton to={`/corrections/locks/artist/${selected.id}`}>
                  Locks
                </LinkButton>
              </div>
            </>
          ) : (
            <div className="inspector-empty">
              Select an Artist row to inspect and open its detail. Relationship counts
              are not fabricated because the API does not return them.
            </div>
          )}
        </Panel>
      </div>
    </>
  );
}
