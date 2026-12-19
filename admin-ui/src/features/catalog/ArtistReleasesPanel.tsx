import { useState } from "react";
import { Link } from "react-router";
import { IconDisc, IconLayoutGrid, IconPhotoOff, IconTable } from "@tabler/icons-react";
import type { Release } from "../../api/types";
import { humanizeToken } from "../../shared/format";
import { Button } from "../../design-system/Button";
import { EmptyState } from "../../design-system/AsyncBoundary";
import { DataTable, type Column } from "../../design-system/DataTable";
import { Panel } from "../../design-system/layout";
import { ArtworkThumbnail } from "./ArtworkThumbnail";

type ReleaseView = "grid" | "table";
type ArtworkFilter = "all" | "missing";

/** A Release is missing artwork only when the API explicitly reports that no
 * current primary artwork exists. An older response without the field is not
 * treated as missing. */
function isMissingArtwork(release: Release): boolean {
  return release.hasPrimaryArtwork === false;
}

function missingArtworkLabel(release: Release): string {
  return `${release.title} has no artwork`;
}

function ReleaseCover({ release }: { release: Release }) {
  if (!isMissingArtwork(release)) {
    return (
      <div className="release-cover">
        <ArtworkThumbnail ownerKind="release" ownerId={release.id} />
      </div>
    );
  }
  return (
    <div
      className="release-cover missing-cover"
      role="img"
      aria-label={missingArtworkLabel(release)}
    >
      <IconPhotoOff size={28} aria-hidden="true" />
      <span>No artwork</span>
      <span className="missing-flag">Missing</span>
    </div>
  );
}

function ReleaseCard({ release }: { release: Release }) {
  return (
    <Link
      className={`release-card${isMissingArtwork(release) ? " missing" : ""}`}
      to={`/library/releases/${release.id}`}
    >
      <ReleaseCover release={release} />
      <span className="release-body">
        <span className="release-title">{release.title}</span>
        <span className="release-meta">
          {release.originalYear} · {humanizeToken(release.classification)}
        </span>
      </span>
    </Link>
  );
}

const TABLE_COLUMNS: ReadonlyArray<Column<Release>> = [
  {
    key: "artwork",
    header: "Artwork",
    srOnlyHeader: true,
    width: "48px",
    render: (release) =>
      isMissingArtwork(release) ? (
        <span className="cover-missing" title="No artwork">
          <IconPhotoOff size={16} aria-hidden="true" />
          <span className="visually-hidden">No artwork</span>
        </span>
      ) : (
        <ArtworkThumbnail ownerKind="release" ownerId={release.id} />
      ),
  },
  {
    key: "title",
    header: "Release",
    render: (release) => (
      <span className="release-title-cell">
        <Link to={`/library/releases/${release.id}`} className="row-strong">
          {release.title}
        </Link>
        {isMissingArtwork(release) ? (
          <span className="art-missing-label">
            <IconPhotoOff size={12} aria-hidden="true" />
            Missing artwork
          </span>
        ) : null}
      </span>
    ),
  },
  {
    key: "year",
    header: "Year",
    numeric: true,
    render: (release) => release.originalYear,
  },
  {
    key: "classification",
    header: "Classification",
    render: (release) => humanizeToken(release.classification),
  },
];

function emptyMessage(filter: ArtworkFilter, pageHasReleases: boolean) {
  if (filter === "missing") {
    return "No Releases on this page are missing artwork.";
  }
  return pageHasReleases
    ? "No Releases match the current filter."
    : "No Releases were returned for this Artist page.";
}

export function ArtistReleasesPanel({
  releases,
  releaseCount,
  cursor,
  nextCursor,
  onCursorChange,
}: {
  releases: Release[];
  releaseCount: number;
  cursor: string | null;
  nextCursor: string | null;
  onCursorChange: (cursor: string | null) => void;
}) {
  const [view, setView] = useState<ReleaseView>("grid");
  const [filter, setFilter] = useState<ArtworkFilter>("all");
  const missing = releases.filter(isMissingArtwork);
  const visible = filter === "missing" ? missing : releases;
  const completeDiscography =
    cursor === null && nextCursor === null && releases.length === releaseCount;
  const artworkStatusKnown =
    releases.length > 0 &&
    releases.every((release) => typeof release.hasPrimaryArtwork === "boolean");
  const missingSummary =
    releases.length === 0
      ? "No Releases"
      : !artworkStatusKnown
        ? "Artwork status unavailable"
        : missing.length === 0
          ? completeDiscography
            ? "All Releases have artwork"
            : "No missing artwork on this page"
          : completeDiscography
            ? `${missing.length} of ${releaseCount} without artwork`
            : `${missing.length} without artwork on this page`;

  const emptyActions =
    filter === "missing" ? (
      <Button compact onClick={() => setFilter("all")}>
        Show all Releases
      </Button>
    ) : undefined;

  return (
    <Panel
      className="release-panel"
      title="Releases"
      icon={<IconDisc size={17} aria-hidden="true" />}
      sub={missingSummary}
      actions={
        <div className="release-controls">
          <div
            className="segmented"
            role="group"
            aria-label="Filter Releases by artwork"
          >
            <button
              type="button"
              className={filter === "all" ? "active" : undefined}
              aria-pressed={filter === "all"}
              onClick={() => setFilter("all")}
            >
              All <span className="count">{releases.length}</span>
            </button>
            <button
              type="button"
              className={filter === "missing" ? "active" : undefined}
              aria-pressed={filter === "missing"}
              disabled={!artworkStatusKnown}
              onClick={() => setFilter("missing")}
            >
              <span className="warn-dot" aria-hidden="true" />
              Missing artwork <span className="count">{missing.length}</span>
            </button>
          </div>
          <div className="segmented" role="group" aria-label="Release view">
            <button
              type="button"
              className={view === "grid" ? "active" : undefined}
              aria-pressed={view === "grid"}
              onClick={() => setView("grid")}
            >
              <IconLayoutGrid size={15} aria-hidden="true" />
              Grid
            </button>
            <button
              type="button"
              className={view === "table" ? "active" : undefined}
              aria-pressed={view === "table"}
              onClick={() => setView("table")}
            >
              <IconTable size={15} aria-hidden="true" />
              Table
            </button>
          </div>
        </div>
      }
      flush
    >
      {view === "grid" ? (
        visible.length === 0 ? (
          <div className="release-empty">
            <EmptyState title="No Releases to show" actions={emptyActions}>
              {emptyMessage(filter, releases.length > 0)}
            </EmptyState>
          </div>
        ) : (
          <div className="release-grid">
            {visible.map((release) => (
              <ReleaseCard key={release.id} release={release} />
            ))}
          </div>
        )
      ) : (
        <DataTable
          rows={visible}
          columns={TABLE_COLUMNS}
          rowKey={(release) => release.id}
          caption="Releases where this Artist is main or credited"
          minWidth={680}
          empty={
            <EmptyState title="No Releases to show" actions={emptyActions}>
              {emptyMessage(filter, releases.length > 0)}
            </EmptyState>
          }
        />
      )}

      <div className="release-foot">
        <span>Releases where this Artist is main or credited</span>
        <span className="release-foot-actions">
          <span>
            {completeDiscography
              ? `${releases.length} Releases · all on this page`
              : `Showing ${releases.length} of ${releaseCount} Releases`}
          </span>
          {cursor !== null ? (
            <Button compact onClick={() => onCursorChange(null)}>
              First page
            </Button>
          ) : null}
          {nextCursor !== null ? (
            <Button compact onClick={() => onCursorChange(nextCursor)}>
              Next Releases page
            </Button>
          ) : null}
        </span>
      </div>
    </Panel>
  );
}
