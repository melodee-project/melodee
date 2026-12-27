import { useState } from "react";
import { NavLink, useNavigate } from "react-router";
import { Select } from "@mantine/core";
import { IconMusic, IconRefresh, IconSearch } from "@tabler/icons-react";
import { getReportCatalog, getTrack, listTracksFiltered } from "../../api/endpoints";
import type { Track, TrackDetail } from "../../api/types";
import { useApiResource, type ResourceStatus } from "../../shared/useApiResource";
import { useListNavigation } from "../../shared/useListNavigation";
import { usePageTitle } from "../../shared/usePageTitle";
import { formatCount, formatDuration, humanizeToken } from "../../shared/format";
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
import { MetricGrid, type Metric } from "../../design-system/MetricGrid";
import { TrackPreview } from "../../design-system/TrackPreview";
import { CatalogTabs } from "./CatalogTabs";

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
      <Panel title="Selected Track" className="panel inspector">
        <div className="inspector-empty">
          Select a Track row to inspect its returned detail. Detail is read only for the
          selected row.
        </div>
      </Panel>
    );
  }
  return (
    <Panel
      title="Selected Track"
      className="panel inspector"
      actions={
        <LinkButton to={`/library/tracks/${track.id}`} variant="ghost">
          Open
        </LinkButton>
      }
    >
      <div className="detail-hero">
        <div className="cover-placeholder" aria-hidden="true">
          <IconMusic size={22} />
        </div>
        <div className="grow">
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
            <div className="stack-sm">
              <TrackPreview
                key={detail.preferredAsset?.streamUrl ?? "none"}
                streamUrl={detail.preferredAsset?.streamUrl}
                title={detail.title}
                format={detail.preferredAsset?.format}
                playable={detail.preferredAsset?.playable !== false}
              />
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
                      (detail.credits ?? []).length > 0
                        ? (detail.credits ?? [])
                            .map((credit) => `${credit.artistName} (${credit.role})`)
                            .join(" · ")
                        : "No structured credits",
                  },
                  {
                    term: "Releases",
                    value:
                      (detail.memberships ?? []).length > 0
                        ? (detail.memberships ?? [])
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
            </div>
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
  const navigation = useListNavigation();
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [showFilters, setShowFilters] = useState(false);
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
    { keepPreviousData: true },
  );

  const catalog = useApiResource(
    (signal) => getReportCatalog(signal),
    "tracks-catalog-report",
  );

  const rows = tracks.data?.items ?? [];
  // Match the approved list/inspector layout: the first returned row is
  // selected until the operator chooses another one.
  // Once the operator picks a row, that choice sticks; the auto-selection of
  // the first row only applies until an explicit selection is made.
  const effectiveSelectedId = selectedId ?? rows[0]?.id ?? null;
  const selected = rows.find((track) => track.id === effectiveSelectedId) ?? null;
  // The inspector shows the Track whose detail response it has. While a new
  // detail request is in flight, the previous Track's complete record stays
  // displayed; a detail response is never rendered under a different Track.
  const [pinnedTrack, setPinnedTrack] = useState<Track | null>(null);
  const [pinnedFirstRowId, setPinnedFirstRowId] = useState<string | null>(null);
  if (pinnedTrack === null && selected) {
    // Render-time state initialization, guarded by a stable marker so it runs
    // once per empty pin. The first auto-selected row pins its record.
    setPinnedTrack(selected);
    setPinnedFirstRowId(selected.id);
  } else if (
    pinnedFirstRowId !== null &&
    effectiveSelectedId !== pinnedFirstRowId &&
    effectiveSelectedId !== null
  ) {
    setPinnedFirstRowId(null);
  }
  const inspectorTrack =
    selected && selected.id === pinnedTrack?.id
      ? selected
      : (rows.find((track) => track.id === pinnedTrack?.id) ?? pinnedTrack ?? selected);
  const detail = useApiResource(
    (signal) => getTrack(effectiveSelectedId ?? "", signal),
    `track-detail:${effectiveSelectedId ?? "none"}`,
    { enabled: Boolean(effectiveSelectedId) },
  );
  const hasFilters = Boolean(
    filters.q || filters.artist || filters.release || filters.genre || filters.year,
  );

  const metrics: Metric[] = [
    {
      label: "Canonical Tracks",
      value: catalog.data ? formatCount(catalog.data.tracks) : "—",
      note: "Unique identities",
      unknown: !catalog.data,
      tone: "success",
      icon: <IconMusic size={22} />,
    },
    {
      label: "Playable",
      value: catalog.data ? formatCount(catalog.data.playableTracks) : "—",
      note: "Catalog report",
      unknown: !catalog.data,
      icon: <IconMusic size={22} />,
    },
    {
      label: "Preferred asset · duration unknown",
      value: catalog.data ? formatCount(catalog.data.unknownDurationTracks) : "—",
      note: "Only Tracks with a preferred asset",
      unknown: !catalog.data,
      tone: "warning",
      icon: <IconMusic size={22} />,
    },
    {
      label: "No preferred asset",
      value: catalog.data ? formatCount(catalog.data.tracksWithoutPreferredAsset) : "—",
      note: "No preferred audio asset",
      unknown: !catalog.data,
      tone: "warning",
      icon: <IconMusic size={22} />,
    },
  ];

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
        description="Canonical Tracks are the primary catalog records. Release membership is context, not a second copy of the recording."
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
      <div className="toolbar catalog-toolbar">
        <form
          className="search"
          role="search"
          onSubmit={(event) => {
            event.preventDefault();
            navigation.setFilter("q", draft.q.trim() || null);
          }}
        >
          <IconSearch size={16} aria-hidden="true" />
          <span className="visually-hidden">Search Tracks by title</span>
          <input
            value={draft.q}
            maxLength={200}
            onChange={(event) => setDraft({ ...draft, q: event.currentTarget.value })}
            placeholder="Search Tracks by title…"
            aria-label="Search Tracks by title"
          />
          <Button type="submit">Search</Button>
        </form>
        <Button
          onClick={() => setShowFilters((value) => !value)}
          aria-expanded={showFilters}
          aria-controls="track-filters"
        >
          Filters and sort
        </Button>
        {hasFilters ? (
          <Button
            variant="ghost"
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
            Reset filters
          </Button>
        ) : null}
        <span className="filter-count">
          {hasFilters ? "Server-filtered catalog" : "Whole catalog"}
        </span>
      </div>

      <MetricGrid metrics={metrics} />
      <CatalogTabs />

      {showFilters || hasFilters ? (
        <Panel
          title="Filters and sort"
          icon={<IconSearch size={17} />}
          id="track-filters"
        >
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
                onChange={(event) =>
                  setDraft({ ...draft, q: event.currentTarget.value })
                }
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
            Filters apply to the whole catalog. Changing a filter starts again from the
            first page.
          </p>
        </Panel>
      ) : null}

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
              hasFilters ? "No Track matches these filters." : "No Tracks found."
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
              selectedKey={effectiveSelectedId}
              onSelect={(track) => {
                setPinnedTrack(track);
                setSelectedId(track.id);
              }}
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
                  coverage="Results are ordered by the server; filters apply to the whole catalog."
                />
              }
            />
          </AsyncBoundary>
        </Panel>
        <TrackInspector
          track={inspectorTrack}
          detail={detail.data}
          detailStatus={detail.status}
          detailError={detail.error}
          onRetry={detail.reload}
        />
      </div>
    </>
  );
}
