import { useState } from "react";
import { NavLink } from "react-router";
import { IconDisc, IconSearch } from "@tabler/icons-react";
import { listReleases } from "../../api/endpoints";
import type { Release } from "../../api/types";
import { useApiResource } from "../../shared/useApiResource";
import { useListNavigation } from "../../shared/useListNavigation";
import { usePageTitle } from "../../shared/usePageTitle";
import { humanizeToken } from "../../shared/format";
import { PageHeader, Panel, Notice } from "../../design-system/layout";
import { CatalogTabs } from "./CatalogTabs";
import { AsyncBoundary, EmptyState } from "../../design-system/AsyncBoundary";
import { DataTable, type Column } from "../../design-system/DataTable";
import { CursorFooter } from "../../design-system/Pagination";
import { Button, LinkButton } from "../../design-system/Button";

const COLUMNS: ReadonlyArray<Column<Release>> = [
  {
    key: "title",
    header: "Virtual Release",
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
    key: "id",
    header: "Release ID",
    render: (release) => <span className="id-cell">{release.id}</span>,
  },
];

export function VirtualReleasesPage() {
  usePageTitle("Library · Virtual Releases");
  const navigation = useListNavigation();
  const [localFilter, setLocalFilter] = useState("");
  const releases = useApiResource(
    (signal) => listReleases(navigation.limit, navigation.cursor, signal),
    `virtual-releases:${navigation.limit}:${navigation.cursor ?? ""}`,
    { keepPreviousData: true },
  );
  const rows = (releases.data?.items ?? []).filter(
    (release) =>
      release.kind === "virtual" &&
      (localFilter === "" ||
        `${release.title} ${release.mainArtist.name}`
          .toLowerCase()
          .includes(localFilter.toLowerCase())),
  );

  return (
    <>
      <PageHeader
        title="Library · Virtual Releases"
        description="Inspect Release references assembled from existing canonical Tracks. A Virtual Release does not duplicate audio files or create new Track identities."
        actions={
          <>
            <Button
              icon={<IconSearch size={15} />}
              onClick={releases.reload}
              pending={releases.refreshing}
            >
              Refresh
            </Button>
            <LinkButton to="/library/releases">All Releases</LinkButton>
          </>
        }
      />
      <CatalogTabs />
      <Notice tone="info" title="Bounded local view">
        The pinned API publishes no separate Virtual Release endpoint or filter. This
        page reads one bounded Release page (up to 100) and filters{" "}
        <span className="mono">kind = virtual</span> locally. It is not a complete
        catalog filter and no total is claimed. Use pagination to load the next bounded
        page.
      </Notice>
      <div className="toolbar">
        <label className="local-filter">
          <IconSearch size={15} aria-hidden="true" />
          <span className="visually-hidden">Filter loaded Virtual Releases</span>
          <input
            value={localFilter}
            onChange={(event) => setLocalFilter(event.target.value)}
            placeholder="Filter loaded Virtual Releases"
            aria-label="Filter loaded Virtual Releases"
          />
        </label>
        <span className="filter-count">
          {rows.length} virtual in {releases.data?.items.length ?? 0} loaded Releases
        </span>
        <span className="chip">Loaded-page filter only</span>
      </div>
      <Panel title="Virtual Releases" icon={<IconDisc size={17} />} flush>
        <AsyncBoundary
          status={releases.status}
          error={releases.error}
          data={releases.data}
          onRetry={releases.reload}
          isEmpty={rows.length === 0 && releases.status === "ready"}
          emptyTitle="No Virtual Releases on this page"
          emptyBody="No loaded Release has kind virtual. This does not prove that the whole catalog has none; move to another bounded page."
          loadingLabel="Loading Releases"
          stale={releases.stale}
          updatedAt={releases.updatedAt}
        >
          <DataTable
            rows={rows}
            columns={COLUMNS}
            rowKey={(release) => release.id}
            caption="Virtual Releases on this page"
            minWidth={760}
            empty={<EmptyState title="No Virtual Releases on this page" />}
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
                shown={releases.data?.items.length ?? 0}
                coverage="Loaded page only; no total is returned"
              />
            }
          />
        </AsyncBoundary>
      </Panel>
      <p className="subtle tiny">
        Virtual Releases reference shared Tracks. Their exclusive Tracks are valid even
        when no original studio Release is present. Classification and membership remain
        read from the canonical Release.
      </p>
    </>
  );
}
