import { useState } from "react";
import { NavLink, useNavigate } from "react-router";
import { useDebouncedValue } from "@mantine/hooks";
import { IconMusic, IconRefresh, IconSearch } from "@tabler/icons-react";
import { getTrack, listTracks } from "../../api/endpoints";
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
    key: "genre",
    header: "Genres",
    render: () => (
      <span className="subtle" title="Not returned by the Track list endpoint">
        — (detail)
      </span>
    ),
  },
  {
    key: "id",
    header: "Track ID",
    render: (track) => <span className="id-cell">{track.id}</span>,
  },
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
                {
                  term: "Asset id",
                  value: detail.preferredAsset ? (
                    <span className="mono-block">{detail.preferredAsset.id}</span>
                  ) : (
                    "—"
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
  const [localFilter, setLocalFilter] = useState("");
  const [debouncedFilter] = useDebouncedValue(localFilter, 300);
  const [selectedId, setSelectedId] = useState<string | null>(null);

  const tracks = useApiResource(
    (signal) => listTracks(navigation.limit, navigation.cursor, signal),
    `tracks:${navigation.limit}:${navigation.cursor ?? ""}`,
  );

  const rows = tracks.data?.items ?? [];
  const filtered = debouncedFilter
    ? rows.filter((track) =>
        track.title.toLowerCase().includes(debouncedFilter.toLowerCase()),
      )
    : rows;
  const selected = rows.find((track) => track.id === selectedId) ?? null;
  const detail = useApiResource(
    (signal) => getTrack(selectedId ?? "", signal),
    `track-detail:${selectedId ?? "none"}`,
    { enabled: Boolean(selectedId) },
  );

  return (
    <>
      <PageHeader
        title="Library · Tracks"
        description="Canonical Tracks are the primary catalog records. Release membership is context, not a competing copy of the recording."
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
      <div className="toolbar">
        <label className="local-filter">
          <IconSearch size={15} aria-hidden="true" />
          <span className="visually-hidden">Filter Tracks on this page</span>
          <input
            value={localFilter}
            onChange={(event) => setLocalFilter(event.target.value)}
            placeholder="Filter this page by title"
            aria-label="Filter Tracks on this page by title"
          />
        </label>
        <span className="filter-count">
          {filtered.length} of {rows.length} loaded rows
        </span>
        <span className="chip">
          Current-page filter · server list has no title filter
        </span>
      </div>

      <div className="split">
        <Panel
          title="Tracks"
          icon={<IconMusic size={17} />}
          actions={
            <span className="muted small">
              Cursor page · {navigation.limit} per page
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
            emptyTitle="No Tracks"
            emptyBody="The API returned no canonical Track identities. Genuine zero is shown only when the server reports it."
            loadingLabel="Loading Tracks"
            forbiddenCapability="catalog read"
            stale={tracks.stale}
            updatedAt={tracks.updatedAt}
          >
            <DataTable
              rows={filtered}
              columns={COLUMNS}
              rowKey={(track) => track.id}
              caption="Canonical Tracks returned by the cursor page"
              selectedKey={selectedId}
              onSelect={(track) => setSelectedId(track.id)}
              onOpen={(track) => navigate(`/library/tracks/${track.id}`)}
              minWidth={820}
              empty={
                <EmptyState
                  title="No Track matches the current-page filter"
                  actions={
                    <Button onClick={() => setLocalFilter("")}>Clear filter</Button>
                  }
                >
                  The filter applies only to the {rows.length} rows loaded from the API,
                  not the whole catalog. Use global search for a server query.
                </EmptyState>
              }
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
                  coverage="Cursor page; no total is returned"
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
      <p className="subtle tiny">
        The native Track list supports only <span className="mono">limit</span> and{" "}
        <span className="mono">cursor</span>. Title, Artist and Release filtering must
        use global search; this page does not invent unsupported server filters or sort.
      </p>
    </>
  );
}
