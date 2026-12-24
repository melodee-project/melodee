import type { ReactNode } from "react";
import { Link } from "react-router";
import type { Artist, Release } from "../../api/types";
import { formatCount, formatDuration } from "../../shared/format";
import { ArtworkThumbnail } from "./ArtworkThumbnail";

type CardShellProps = {
  to?: string;
  className: string;
  children: ReactNode;
  label?: string;
};

function CardShell({ to, className, children, label }: CardShellProps) {
  if (to) {
    return (
      <Link className={`${className} media-card-link`} to={to} aria-label={label}>
        {children}
      </Link>
    );
  }
  return <article className={className}>{children}</article>;
}

/** Reusable Artist identity card. The name is the accessible link text. */
export function ArtistCard({
  artist,
  to,
  eyebrow = "Artist",
}: {
  artist: Pick<Artist, "id" | "name">;
  to?: string;
  eyebrow?: string;
}) {
  return (
    <CardShell
      className="media-card artist-card"
      to={to}
      label={to ? `Open Artist ${artist.name}` : undefined}
    >
      <div className="media-card-art">
        <ArtworkThumbnail ownerKind="artist" ownerId={artist.id} />
      </div>
      <div className="media-card-body">
        <span className="media-card-eyebrow">{eyebrow}</span>
        <strong className="media-card-title">{artist.name}</strong>
      </div>
    </CardShell>
  );
}

type ReleaseCardRelease = Pick<Release, "id" | "title" | "originalYear" | "mainArtist">;

/** Reusable Release summary card. Runtime is shown only with its coverage. */
export function ReleaseCard({
  release,
  trackCount,
  runtimeMs,
  runtimeKnownTrackCount,
  to,
}: {
  release: ReleaseCardRelease;
  trackCount: number;
  runtimeMs?: number | null;
  runtimeKnownTrackCount?: number;
  to?: string;
}) {
  const known = runtimeKnownTrackCount ?? 0;
  const runtime =
    runtimeMs === null || runtimeMs === undefined
      ? "Runtime unavailable"
      : known < trackCount
        ? `${formatDuration(runtimeMs)} known · ${formatCount(known)} of ${formatCount(trackCount)} tracks`
        : formatDuration(runtimeMs);
  return (
    <CardShell
      className="media-card release-card"
      to={to}
      label={to ? `Open Release ${release.title}` : undefined}
    >
      <div className="media-card-art">
        <ArtworkThumbnail ownerKind="release" ownerId={release.id} />
      </div>
      <div className="media-card-body">
        <span className="media-card-eyebrow">Release</span>
        <strong className="media-card-title">{release.title}</strong>
        <span className="media-card-meta">{release.mainArtist.name}</span>
        <span className="media-card-meta">
          {formatCount(trackCount)} {trackCount === 1 ? "track" : "tracks"} ·{" "}
          {release.originalYear} · {runtime}
        </span>
      </div>
    </CardShell>
  );
}
