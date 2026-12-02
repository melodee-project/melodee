import { useState } from "react";
import { NavLink, useNavigate } from "react-router";
import { Select } from "@mantine/core";
import { IconMusic, IconRefresh, IconSearch } from "@tabler/icons-react";
import { getTrack, listTracksFiltered } from "../../api/endpoints";
import type { Track, TrackDetail } from "../../api/types";
import { useApiResource, type ResourceStatus } from "../../shared/useApiResource";
import { useListNavigation } from "../../shared/useListNavigation";
import { usePageTitle } from "../../shared/usePageTitle";
import { formatDuration, humanizeToken } from "../../shared/format";
import {
  PageHeader,
  Panel,
  StatusPill,
  KeyValueList,
} from "../../design-system/layout";
import {
  AsyncBoundary,
  EmptyState,
  ForbiddenState,
} from "../../design-system/AsyncBoundary";
import { DataTable, type Column } from "../../design-system/DataTable";
import { CursorFooter } from "../../design-system/Pagination";
import { Button, LinkButton } from "../../design-system/Button";

const COLUMNS: ReadonlyArray<Column<Track>> = [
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

const SORTS = [
  { value: "title", label: "Title" },
  { value: "artist", label: "Artist" },
  { value: "release", label: "Release" },
  { value: "year", label: "Release year" },
];

function TrackInspector({
  track,
  detail,
  detailStatus,
  detailError,
  onRetry,
}: {
  track: Track | null;
  detail: TrackDetail | null;
  detailStatus: ResourceStatus;
  detailError: ReturnType<typeof useApiResource>["error"];
  onRetry: () => void;
}) {
  if (!track) {
    return (
      <Panel title="Track inspector" className="panel inspector">
        <div className="inspector-empty">
          Select a Track row to inspect its returned detail. Detail is read only for the
          selected row.
        </div>
      </Panel>
    );
  }
  return (
    <Panel
      title="Track inspector"
      className="panel inspector"
      actions={
        <LinkButton to={`/library/tracks/${track.id}`} variant="ghost">
          Open
        </LinkButton>
      }
    >
      <div className="detail-hero">
        <div>
          <h2>{track.title}</h2>
          <div className="hero-meta">
            <span className="mono">{track.id}</span>
            {track.favorite ? <StatusPill tone="primary" label="Favorite" /> : null}
          </div>
        </div>
      </div>
      {detailStatus === "forbidden" ? (
        <ForbiddenState capability="catalog read" retry={onRetry} />
      ) : (
        <AsyncBoundary
          status={detailStatus}
          error={detailError}
          data={detail}
          onRetry={onRetry}
        >
          {detail ? (
            <KeyValueList
              items={[
                { term: "Duration", value: formatDuration(detail.durationMs) },
                {
                  term: "Genres",
                  value:
                    detail.genres.length > 0
                      ? detail.genres.join(", ")
                      : "None returned",
                },
                {
                  term: "Credits",
                  value:
                    detail.credits.length > 0
                      ? detail.credits
                          .map((credit) => `${credit.artistName} (${credit.role})`)
                          .join(" · ")
                      : "No structured credits",
                },
                {
                  term: "Releases",
                  value:
                    detail.memberships.length > 0
                      ? detail.memberships
                          .map(
                            (membership) =>
                              `${membership.releaseTitle} · disc ${membership.discNumber} · ${membership.position}`,
                          )
                          .join(" · ")
                      : "No Release membership",
                },
                {
                  term: "Preferred media",
                  value: detail.preferredAsset ? (
                    <span>
                      {humanizeToken(detail.preferredAsset.format)} ·{" "}
                      {detail.preferredAsset.playable ? "Playable" : "Not playable"}
                    </span>
                  ) : (
                    "No preferred asset"
                  ),
                },
              ]}
            />
          ) : null}
        </AsyncBoundary>
      )}
      <div className="inspector-actions">
        <LinkButton to={`/library/tracks/${track.id}/quality`}>Quality</LinkButton>
        <LinkButton to={`/corrections/locks/track/${track.id}`}>Locks</LinkButton>
        <LinkButton to={`/corrections/merge?source=${track.id}`}>Merge</LinkButton>
        <LinkButton to={`/library/artwork/track/${track.id}`}>Artwork</LinkButton>
      </div>
    </Panel>
  );
}

export function TracksPage() {
  usePageTitle("Library · Tracks");
  const navigate = useNavigate();
  const navigation = useListNavigation(50);
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [draft, setDraft] = useState({
    q: navigation.params.get("q") ?? "",
    artist: navigation.params.get("artist") ?? "",
    release: navigation.params.get("release") ?? "",
    genre: navigation.params.get("genre") ?? "",
    year: navigation.params.get("year") ?? "",
    sort: navigation.params.get("sort") ?? "title",
    direction: navigation.params.get("direction") ?? "asc",
  });

  const filters = {
    q: navigation.params.get("q") ?? undefined,
    artist: navigation.params.get("artist") ?? undefined,
    release: navigation.params.get("release") ?? undefined,
    genre: navigation.params.get("genre") ?? undefined,
    year: navigation.params.get("year")
      ? Number(navigation.params.get("year"))
      : undefined,
    sort: (navigation.params.get("sort") ?? "title") as
      "title" | "artist" | "release" | "year",
    direction: (navigation.params.get("direction") ?? "asc") as "asc" | "desc",
  };
  const filterKey = JSON.stringify(filters);

  const tracks = useApiResource(
    (signal) =>
      listTracksFiltered(
        {
          limit: navigation.limit,
          cursor: navigation.cursor,
          ...filters,
        },
        signal,
      ),
    `tracks:${navigation.limit}:${navigation.cursor ?? ""}:${filterKey}`,
  );

  const rows = tracks.data?.items ?? [];
  const selected = rows.find((track) => track.id === selectedId) ?? null;
  const detail = useApiResource(
    (signal) => getTrack(selectedId ?? "", signal),
    `track-detail:${selectedId ?? "none"}`,
    { enabled: Boolean(selectedId) },
  );
  const hasFilters = Boolean(
    filters.q || filters.artist || filters.release || filters.genre || filters.year,
  );

  const applyFilters = () => {
    navigation.setFilter("q", draft.q.trim() || null);
    navigation.setFilter("artist", draft.artist.trim() || null);
    navigation.setFilter("release", draft.release.trim() || null);
    navigation.setFilter("genre", draft.genre.trim() || null);
    navigation.setFilter("year", draft.year.trim() || null);
    navigation.setFilter("sort", draft.sort === "title" ? null : draft.sort);
    navigation.setFilter(
      "direction",
      draft.direction === "asc" ? null : draft.direction,
    );
  };

  return (
    <>
      <PageHeader
        title="Library · Tracks"
        description="Filters and sorting are applied by the API to the whole catalog. Cursors are stable and deterministic; the browser never filters a loaded page."
        actions={
          <>
            <Button
              icon={<IconRefresh size={15} />}
              onClick={tracks.reload}
              pending={tracks.refreshing}
            >
              Refresh
            </Button>
            <LinkButton to="/search" icon={<IconSearch size={15} />}>
              Global search
            </LinkButton>
          </>
        }
      />
      <Panel title="Filters and sort" icon={<IconSearch size={17} />}>
        <form
          className="form-grid"
          onSubmit={(event) => {
            event.preventDefault();
            applyFilters();
          }}
        >
          <div className="field">
            <label htmlFor="track-q">Track title</label>
            <input
              id="track-q"
              value={draft.q}
              maxLength={200}
              onChange={(event) => setDraft({ ...draft, q: event.currentTarget.value })}
              placeholder="Substring of the canonical title"
            />
          </div>
          <div className="field">
            <label htmlFor="track-artist">Artist</label>
            <input
              id="track-artist"
              value={draft.artist}
              maxLength={200}
              onChange={(event) =>
                setDraft({ ...draft, artist: event.currentTarget.value })
              }
              placeholder="Credited Artist"
            />
          </div>
          <div className="field">
            <label htmlFor="track-release">Release</label>
            <input
              id="track-release"
              value={draft.release}
              maxLength={200}
              onChange={(event) =>
                setDraft({ ...draft, release: event.currentTarget.value })
              }
              placeholder="Release title"
            />
          </div>
          <div className="field">
            <label htmlFor="track-genre">Genre</label>
            <input
              id="track-genre"
              value={draft.genre}
              maxLength={200}
              onChange={(event) =>
                setDraft({ ...draft, genre: event.currentTarget.value })
              }
              placeholder="Canonical genre"
            />
          </div>
          <div className="field">
            <label htmlFor="track-year">Release year</label>
            <input
              id="track-year"
              value={draft.year}
              inputMode="numeric"
              onChange={(event) =>
                setDraft({ ...draft, year: event.currentTarget.value })
              }
              placeholder="1877–2200"
            />
          </div>
          <div className="field">
            <label htmlFor="track-sort">Sort</label>
            <Select
              id="track-sort"
              data={SORTS}
              value={draft.sort}
              onChange={(value) => setDraft({ ...draft, sort: value ?? "title" })}
              allowDeselect={false}
            />
          </div>
          <div className="field">
            <label htmlFor="track-direction">Direction</label>
            <Select
              id="track-direction"
              data={[
                { value: "asc", label: "Ascending" },
                { value: "desc", label: "Descending" },
              ]}
              value={draft.direction}
              onChange={(value) => setDraft({ ...draft, direction: value ?? "asc" })}
              allowDeselect={false}
            />
          </div>
          <div className="button-row" style={{ alignSelf: "end" }}>
            <Button variant="primary" type="submit">
              Apply
            </Button>
            <Button
              type="button"
              onClick={() => {
                setDraft({
                  q: "",
                  artist: "",
                  release: "",
                  genre: "",
                  year: "",
                  sort: "title",
                  direction: "asc",
                });
                navigation.reset([
                  "q",
                  "artist",
                  "release",
                  "genre",
                  "year",
                  "sort",
                  "direction",
                ]);
              }}
            >
              Reset
            </Button>
          </div>
        </form>
        <p className="form-note">
          Filters are sent to <span className="mono">GET /api/v1/tracks</span> and
          applied to the full catalog. Changing a filter resets the cursor.
        </p>
      </Panel>

      <div className="split">
        <Panel
          title="Tracks"
          icon={<IconMusic size={17} />}
          actions={
            <span className="muted small">
              {hasFilters ? "Server-filtered" : "All Tracks"} · {navigation.limit} per
              page
            </span>
          }
          flush
        >
          <AsyncBoundary
            status={tracks.status}
            error={tracks.error}
            data={tracks.data}
            onRetry={tracks.reload}
            isEmpty={rows.length === 0 && tracks.status === "ready"}
            emptyTitle={hasFilters ? "No Track matches the filters" : "No Tracks"}
            emptyBody={
              hasFilters
                ? "The API applied these filters to the full catalog and returned no match."
                : "The API returned no canonical Track identities."
            }
            loadingLabel="Loading Tracks"
            forbiddenCapability="catalog read"
            stale={tracks.stale}
            updatedAt={tracks.updatedAt}
          >
            <DataTable
              rows={rows}
              columns={COLUMNS}
              rowKey={(track) => track.id}
              caption="Server-filtered Tracks"
              selectedKey={selectedId}
              onSelect={(track) => setSelectedId(track.id)}
              onOpen={(track) => navigate(`/library/tracks/${track.id}`)}
              minWidth={820}
              empty={<EmptyState title="No Tracks" />}
              footer={
                <CursorFooter
                  pageSize={navigation.limit}
                  onPageSize={navigation.setLimit}
                  hasPrevious={navigation.hasPrevious}
                  hasNext={Boolean(tracks.data?.nextCursor)}
                  onPrevious={navigation.previous}
                  onNext={() => {
                    const next = tracks.data?.nextCursor;
                    if (next) navigation.next(next);
                  }}
                  busy={tracks.refreshing}
                  shown={rows.length}
                  coverage="Server-ordered results; the API applies the filters and cursor."
                />
              }
            />
          </AsyncBoundary>
        </Panel>
        <TrackInspector
          track={selected}
          detail={detail.data}
          detailStatus={detail.status}
          detailError={detail.error}
          onRetry={detail.reload}
        />
      </div>
    </>
  );
}
