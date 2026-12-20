import { useEffect, useState } from "react";
import { NavLink } from "react-router";
import { IconPhoto } from "@tabler/icons-react";
import {
  artworkVariantBase,
  getArtworkVariant,
  getOwnerArtwork,
  listOwnerArtworks,
  ownerArtworkUrl,
} from "../../api/endpoints";
import { ApiError } from "../../api/errors";
import { useApiResource } from "../../shared/useApiResource";
import { toInlineImage } from "../../shared/inlineImage";
import { MutationError } from "../../design-system/AsyncBoundary";

export type ArtworkOwnerKind = "artist" | "release" | "track";

/**
 * The owner's current artwork image, or an explicit no-artwork placeholder.
 * The owner-scoped list/detail reads are the authoritative source; the panel
 * never synthesizes or guesses an image. Rendered as a `data:` URI because the
 * Admin UI CSP `img-src 'self' data:` refuses `blob:` sources.
 */
export function OwnerArtworkPanel({
  ownerKind,
  ownerId,
}: {
  ownerKind: ArtworkOwnerKind;
  ownerId: string;
}) {
  const inventory = useApiResource(
    (signal) => listOwnerArtworks({ ownerKind, ownerId }, 25, null, signal),
    `owner-artwork-panel:${ownerKind}:${ownerId}`,
  );
  // The role model (ADR-0054) and the API owner route both treat the primary
  // artwork as the owner's current artwork; an additional legacy image must not
  // displace it. Fall back to any current item defensively.
  const items = inventory.data?.items ?? [];
  const current =
    items.find((item) => item.current && item.role === "primary") ??
    items.find((item) => item.current);
  const detail = useApiResource(
    (signal) => getOwnerArtwork(current?.id ?? "", signal),
    `owner-artwork-panel-detail:${current?.id ?? "none"}`,
    { enabled: Boolean(current) },
  );
  const [image, setImage] = useState<{ key: string; src: string } | null>(null);
  const [errorKey, setErrorKey] = useState<string | null>(null);

  const resolved = detail.data;
  const renderable = resolved && resolved.current && resolved.derivativeCount > 0;
  const key = resolved ? `${resolved.id}:${resolved.revision}` : null;

  useEffect(() => {
    if (!resolved || !renderable || !key) return;
    const size = resolved.derivatives.reduce(
      (best, derivative) => (derivative.width > best ? derivative.width : best),
      250,
    );
    let cancelled = false;
    getArtworkVariant(artworkVariantBase(resolved.id, resolved.revision), size)
      .then((blob) => toInlineImage(blob))
      .then((src) => {
        if (!cancelled) setImage({ key, src });
      })
      .catch((caught) => {
        if (cancelled || (caught instanceof ApiError && caught.kind === "aborted"))
          return;
        setErrorKey(key);
      });
    return () => {
      cancelled = true;
    };
  }, [resolved, renderable, key]);

  if (inventory.status === "error") {
    return <MutationError error={inventory.error} onReRead={inventory.reload} />;
  }
  if (!inventory.data) {
    return <div className="skeleton" style={{ width: "100%", aspectRatio: "1 / 1" }} />;
  }
  if (detail.status === "error") {
    return <MutationError error={detail.error} onReRead={detail.reload} />;
  }
  if (renderable && image && image.key === key) {
    return (
      <figure style={{ margin: 0 }}>
        <img
          src={image.src}
          alt={`Current artwork for ${ownerKind} ${ownerId}`}
          width={250}
          height={250}
          style={{
            width: "100%",
            maxWidth: 250,
            height: "auto",
            border: "1px solid var(--border)",
            borderRadius: 8,
          }}
        />
        <figcaption className="tiny subtle" style={{ marginTop: 4 }}>
          Revision {detail.data?.revision} · {detail.data?.sourceKind} ·{" "}
          {detail.data?.width}×{detail.data?.height}
        </figcaption>
      </figure>
    );
  }
  if (renderable && key && errorKey === key) {
    return (
      <div className="empty">
        The current artwork derivative could not be loaded. Use{" "}
        <NavLink to={`/library/artwork/${ownerKind}/${ownerId}`}>Artwork</NavLink> to
        re-upload.
      </div>
    );
  }
  return (
    <figure style={{ margin: 0 }} role="status">
      <img
        src={ownerArtworkUrl(ownerKind, ownerId)}
        alt=""
        aria-hidden="true"
        width={250}
        height={250}
        style={{
          width: "100%",
          maxWidth: 250,
          height: "auto",
          border: "1px solid var(--border)",
          borderRadius: 8,
        }}
      />
      <figcaption className="tiny subtle" style={{ marginTop: 4 }}>
        <IconPhoto size={14} aria-hidden /> No artwork is registered for this{" "}
        {ownerKind === "artist"
          ? "artist"
          : ownerKind === "release"
            ? "Release"
            : "Track"}
        . The default placeholder is shown. Upload one or let ingestion attach a
        detected cover.
      </figcaption>
    </figure>
  );
}
