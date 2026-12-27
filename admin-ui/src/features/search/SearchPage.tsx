import { useState } from "react";
import { useNavigate, useSearchParams, NavLink } from "react-router";
import { IconSearch } from "@tabler/icons-react";
import { searchCatalog, searchCatalogPage } from "../../api/endpoints";
import { useApiResource } from "../../shared/useApiResource";
import { usePaginationConfig } from "../../shared/pagination";
import { PageHeader, Panel, StatusPill } from "../../design-system/layout";
import { AsyncBoundary, EmptyState } from "../../design-system/AsyncBoundary";
import { DataTable, type Column } from "../../design-system/DataTable";
import type { Artist, Release, Track } from "../../api/types";
import { formatDuration, humanizeToken } from "../../shared/format";
import { usePageTitle } from "../../shared/usePageTitle";
import { Button } from "../../design-system/Button";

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
  const { defaultPageSize } = usePaginationConfig();
  const [params] = useSearchParams();
  const query = (params.get("q") ?? "").trim();
  usePageTitle(query ? `Search · ${query}` : "Search");

  const result = useApiResource(
    (signal) => searchCatalog(query, defaultPageSize, signal),
    `search:${query}:${defaultPageSize}`,
    { enabled: query.length > 0, keepPreviousData: true },
  );

  const [extraArtists, setExtraArtists] = useState<Artist[]>([]);
  const [extraReleases, setExtraReleases] = useState<Release[]>([]);
  const [extraTracks, setExtraTracks] = useState<Track[]>([]);
  const [cursors, setCursors] = useState<{
    artists?: string | null;
    releases?: string | null;
    tracks?: string | null;
  }>({});
  const [pending, setPending] = useState<string | null>(null);
  const [loadError, setLoadError] = useState<string | null>(null);

  const [previousResetKey, setPreviousResetKey] = useState<string | null>(null);

  const resetKey = `${query}|${result.updatedAt ?? "none"}`;
  if (previousResetKey !== resetKey) {
    setPreviousResetKey(resetKey);
    setExtraArtists([]);
    setExtraReleases([]);
    setExtraTracks([]);
    setCursors({});
    setPending(null);
    setLoadError(null);
  }

  const artists = [...(result.data?.artists ?? []), ...extraArtists];
  const releases = [...(result.data?.releases ?? []), ...extraReleases];
  const tracks = [...(result.data?.tracks ?? []), ...extraTracks];
  const nextArtists =
    "artists" in cursors ? cursors.artists : result.data?.nextCursors?.artists;
  const nextReleases =
    "releases" in cursors ? cursors.releases : result.data?.nextCursors?.releases;
  const nextTracks =
    "tracks" in cursors ? cursors.tracks : result.data?.nextCursors?.tracks;

  async function loadMore(kind: "artists" | "releases" | "tracks") {
    const cursor =
      kind === "artists"
        ? nextArtists
        : kind === "releases"
          ? nextReleases
          : nextTracks;
    if (!cursor) return;
    setPending(kind);
    setLoadError(null);
    try {
      const page = await searchCatalogPage(query, kind, defaultPageSize, cursor);
      if (kind === "artists") {
        setExtraArtists((current) => [...current, ...page.artists]);
      } else if (kind === "releases") {
        setExtraReleases((current) => [...current, ...page.releases]);
      } else {
        setExtraTracks((current) => [...current, ...page.tracks]);
      }
      setCursors((current) => ({
        ...current,
        [kind]: page.nextCursors?.[kind] ?? null,
      }));
    } catch (error) {
      setLoadError(error instanceof Error ? error.message : "Continuation failed");
    } finally {
      setPending(null);
    }
  }

  const totals = result.data?.counts;
  const counts = totals
    ? `${totals.artists} artists · ${totals.releases} releases · ${totals.tracks} tracks`
    : null;
  const isEmpty =
    result.data !== null &&
    totals !== undefined &&
    totals.artists === 0 &&
    totals.releases === 0 &&
    totals.tracks === 0;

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
          Search is bounded and server-side. Every result type exposes an opaque
          continuation cursor when more matches exist, so a query with more matches than
          one page can still be walked to the end.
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
            {loadError ? (
              <p className="form-note" role="alert">
                Continuation failed: {loadError}
              </p>
            ) : null}
            <Panel
              title={`Artists (${totals?.artists ?? 0})`}
              sub={`Showing ${artists.length} of ${totals?.artists ?? 0}`}
              flush
              actions={
                nextArtists ? (
                  <Button
                    onClick={() => void loadMore("artists")}
                    pending={pending === "artists"}
                  >
                    Load more Artists
                  </Button>
                ) : null
              }
            >
              <DataTable
                rows={artists}
                columns={artistColumns}
                rowKey={(artist) => artist.id}
                caption="Artists matching the search query"
                minWidth={520}
                empty={<EmptyState title="No matching Artists" />}
              />
            </Panel>
            <Panel
              title={`Releases (${totals?.releases ?? 0})`}
              sub={`Showing ${releases.length} of ${totals?.releases ?? 0}`}
              flush
              actions={
                nextReleases ? (
                  <Button
                    onClick={() => void loadMore("releases")}
                    pending={pending === "releases"}
                  >
                    Load more Releases
                  </Button>
                ) : null
              }
            >
              <DataTable
                rows={releases}
                columns={releaseColumns}
                rowKey={(release) => release.id}
                caption="Releases matching the search query"
                minWidth={780}
                empty={<EmptyState title="No matching Releases" />}
              />
            </Panel>
            <Panel
              title={`Tracks (${totals?.tracks ?? 0})`}
              sub={`Showing ${tracks.length} of ${totals?.tracks ?? 0}`}
              flush
              actions={
                nextTracks ? (
                  <Button
                    onClick={() => void loadMore("tracks")}
                    pending={pending === "tracks"}
                  >
                    Load more Tracks
                  </Button>
                ) : null
              }
            >
              <DataTable
                rows={tracks}
                columns={trackColumns}
                rowKey={(track) => track.id}
                caption="Tracks matching the search query"
                minWidth={780}
                empty={<EmptyState title="No matching Tracks" />}
              />
            </Panel>
            <p className="subtle tiny">
              Counts are the complete number of matching entities for this query, not
              the rows loaded so far. Continuation uses the server-issued opaque cursor
              for each result type.
            </p>
          </div>
        </AsyncBoundary>
      )}
    </>
  );
}
