import { useNavigate, useSearchParams, NavLink } from "react-router";
import { IconSearch } from "@tabler/icons-react";
import { searchCatalog } from "../../api/endpoints";
import { useApiResource } from "../../shared/useApiResource";
import { PageHeader, Panel, StatusPill } from "../../design-system/layout";
import { AsyncBoundary, EmptyState } from "../../design-system/AsyncBoundary";
import { DataTable, type Column } from "../../design-system/DataTable";
import type { Artist, Release, Track } from "../../api/types";
import { formatDuration, humanizeToken } from "../../shared/format";
import { usePageTitle } from "../../shared/usePageTitle";

const artistColumns: ReadonlyArray<Column<Artist>> = [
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
];

const releaseColumns: ReadonlyArray<Column<Release>> = [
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
  { key: "kind", header: "Kind", render: (release) => humanizeToken(release.kind) },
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
];

const trackColumns: ReadonlyArray<Column<Track>> = [
  {
    key: "title",
    header: "Track",
    render: (track) => (
      <NavLink to={`/library/tracks/${track.id}`} className="row-strong">
        {track.title}
      </NavLink>
    ),
  },
  {
    key: "duration",
    header: "Duration",
    numeric: true,
    render: (track) => formatDuration(track.durationMs),
  },
  {
    key: "favorite",
    header: "Favorite",
    render: (track) =>
      track.favorite ? (
        <StatusPill tone="primary" label="Favorite" />
      ) : (
        <span className="subtle">No</span>
      ),
  },
  {
    key: "id",
    header: "Track ID",
    render: (track) => <span className="id-cell">{track.id}</span>,
  },
];

export function SearchPage() {
  const navigate = useNavigate();
  const [params] = useSearchParams();
  const query = (params.get("q") ?? "").trim();
  usePageTitle(query ? `Search · ${query}` : "Search");

  const result = useApiResource(
    (signal) => searchCatalog(query, 50, signal),
    `search:${query}`,
    { enabled: query.length > 0 },
  );

  const counts = result.data
    ? `${result.data.artists.length} artists · ${result.data.releases.length} releases · ${result.data.tracks.length} tracks`
    : null;
  const isEmpty =
    result.data !== null &&
    result.data.artists.length === 0 &&
    result.data.releases.length === 0 &&
    result.data.tracks.length === 0;

  return (
    <>
      <PageHeader
        title="Search"
        description="Search canonical Tracks, Artists and Releases. Global search is not the filter of the current library list."
      />
      <form
        className="toolbar"
        role="search"
        onSubmit={(event) => {
          event.preventDefault();
          const value = new FormData(event.currentTarget).get("q");
          const next = String(value ?? "").trim();
          if (!next) return;
          navigate(`/search?q=${encodeURIComponent(next)}`);
        }}
      >
        <label className="search" style={{ maxWidth: 560 }}>
          <IconSearch size={16} aria-hidden="true" />
          <span className="visually-hidden">Search query</span>
          <input
            name="q"
            defaultValue={query}
            placeholder="Search Tracks, Artists and Releases…"
            maxLength={200}
            aria-label="Search query"
          />
        </label>
        <button className="btn primary" type="submit">
          Search
        </button>
        {query ? (
          <span className="filter-count">
            Query <span className="mono">{query}</span>
            {counts ? ` · ${counts}` : ""}
          </span>
        ) : null}
      </form>

      {!query ? (
        <EmptyState
          title="Enter a search query"
          actions={
            <NavLink className="btn" to="/library/tracks">
              Browse Tracks instead
            </NavLink>
          }
        >
          Search reads a bounded result page from the API. Facets and unrestricted
          full-catalog filtering are not offered because the contract does not support
          them.
        </EmptyState>
      ) : (
        <AsyncBoundary
          status={result.status}
          error={result.error}
          data={result.data}
          onRetry={result.reload}
          isEmpty={isEmpty}
          emptyTitle="No matches"
          emptyBody={`No canonical Artist, Release or Track matched “${query}”. Try a different term.`}
          loadingLabel="Searching the catalog"
          stale={result.stale}
          updatedAt={result.updatedAt}
        >
          <div className="stack">
            <Panel title={`Artists (${result.data?.artists.length ?? 0})`} flush>
              <DataTable
                rows={result.data?.artists ?? []}
                columns={artistColumns}
                rowKey={(artist) => artist.id}
                caption="Artists matching the search query"
                minWidth={520}
                empty={<EmptyState title="No matching Artists" />}
              />
            </Panel>
            <Panel title={`Releases (${result.data?.releases.length ?? 0})`} flush>
              <DataTable
                rows={result.data?.releases ?? []}
                columns={releaseColumns}
                rowKey={(release) => release.id}
                caption="Releases matching the search query"
                minWidth={780}
                empty={<EmptyState title="No matching Releases" />}
              />
            </Panel>
            <Panel title={`Tracks (${result.data?.tracks.length ?? 0})`} flush>
              <DataTable
                rows={result.data?.tracks ?? []}
                columns={trackColumns}
                rowKey={(track) => track.id}
                caption="Tracks matching the search query"
                minWidth={780}
                empty={<EmptyState title="No matching Tracks" />}
              />
            </Panel>
            <p className="subtle tiny">
              Result counts describe the returned page only. The API does not return a
              total or support server-side faceting for search.
            </p>
          </div>
        </AsyncBoundary>
      )}
    </>
  );
}
