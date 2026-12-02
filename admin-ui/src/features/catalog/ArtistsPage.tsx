import { useState } from "react";
import { NavLink, useNavigate } from "react-router";
import { useDebouncedValue } from "@mantine/hooks";
import { IconRefresh, IconSearch, IconUsers } from "@tabler/icons-react";
import { listArtists } from "../../api/endpoints";
import type { Artist } from "../../api/types";
import { useApiResource } from "../../shared/useApiResource";
import { useListNavigation } from "../../shared/useListNavigation";
import { usePageTitle } from "../../shared/usePageTitle";
import { PageHeader, Panel } from "../../design-system/layout";
import { AsyncBoundary, EmptyState } from "../../design-system/AsyncBoundary";
import { DataTable, type Column } from "../../design-system/DataTable";
import { CursorFooter } from "../../design-system/Pagination";
import { Button, LinkButton } from "../../design-system/Button";

const COLUMNS: ReadonlyArray<Column<Artist>> = [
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
    key: "id",
    header: "Artist ID",
    render: (artist) => <span className="id-cell">{artist.id}</span>,
  },
  {
    key: "counts",
    header: "Release counts",
    render: () => (
      <span
        className="subtle"
        title="The pinned API does not publish an Artist release-count endpoint"
      >
        — (not returned)
      </span>
    ),
  },
];

export function ArtistsPage() {
  usePageTitle("Library · Artists");
  const navigate = useNavigate();
  const navigation = useListNavigation(50);
  const [localFilter, setLocalFilter] = useState("");
  const [debouncedFilter] = useDebouncedValue(localFilter, 300);
  const [selectedId, setSelectedId] = useState<string | null>(null);

  const artists = useApiResource(
    (signal) => listArtists(navigation.limit, navigation.cursor, signal),
    `artists:${navigation.limit}:${navigation.cursor ?? ""}`,
  );
  const rows = artists.data?.items ?? [];
  const filtered = debouncedFilter
    ? rows.filter((artist) =>
        artist.name.toLowerCase().includes(debouncedFilter.toLowerCase()),
      )
    : rows;
  const selected = rows.find((artist) => artist.id === selectedId) ?? null;

  return (
    <>
      <PageHeader
        title="Library · Artists"
        description="Browse canonical Artist identities. Artist detail is carried from a selected list or search result because the pinned API publishes no dedicated Artist GET operation."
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
        <span className="filter-count">
          {filtered.length} of {rows.length} loaded rows
        </span>
        <span className="chip">Current-page filter</span>
      </div>

      <div className="split">
        <Panel title="Artists" icon={<IconUsers size={17} />} flush>
          <AsyncBoundary
            status={artists.status}
            error={artists.error}
            data={artists.data}
            onRetry={artists.reload}
            isEmpty={rows.length === 0 && artists.status === "ready"}
            emptyTitle="No Artists"
            emptyBody="The API returned no canonical Artists."
            loadingLabel="Loading Artists"
            stale={artists.stale}
            updatedAt={artists.updatedAt}
          >
            <DataTable
              rows={filtered}
              columns={COLUMNS}
              rowKey={(artist) => artist.id}
              caption="Canonical Artists returned by the cursor page"
              selectedKey={selectedId}
              onSelect={(artist) => setSelectedId(artist.id)}
              onOpen={(artist) =>
                navigate(`/library/artists/${artist.id}`, { state: { artist } })
              }
              minWidth={680}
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
                  coverage="Cursor page; no total is returned"
                />
              }
            />
          </AsyncBoundary>
        </Panel>

        <Panel title="Artist inspector" className="inspector">
          {selected ? (
            <>
              <div className="detail-hero">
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
                <dd className="subtle">Not returned by this endpoint</dd>
              </dl>
              <div className="inspector-actions">
                <LinkButton
                  to={`/library/artists/${selected.id}`}
                  state={{ artist: selected }}
                  variant="primary"
                >
                  Open Artist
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
