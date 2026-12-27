import { useState } from "react";
import { ownerArtworkUrl } from "../../api/endpoints";

type ArtworkOwnerKind = "artist" | "release" | "track" | "playlist" | "curation";

export function ArtworkPlaceholder({ large = false }: { large?: boolean }) {
  return (
    <img
      className={large ? "cover cover-placeholder large" : "cover cover-placeholder"}
      src={`${import.meta.env.BASE_URL}artwork/release-placeholder.jpg`}
      alt=""
      aria-hidden="true"
    />
  );
}

/**
 * The current artwork for a catalog owner, or the API's built-in placeholder.
 *
 * The image is loaded by the browser from the stable owner route, so rows do not
 * need a separate artwork read. `loading="lazy"` keeps a long list from issuing
 * every request at once. The adjacent title supplies the accessible name, so the
 * picture itself is decorative.
 */
export function ArtworkThumbnail({
  ownerKind,
  ownerId,
  large = false,
}: {
  ownerKind: ArtworkOwnerKind;
  ownerId: string;
  large?: boolean;
}) {
  const [failed, setFailed] = useState(false);
  if (failed) {
    return <ArtworkPlaceholder large={large} />;
  }
  return (
    <img
      className={large ? "cover large" : "cover"}
      src={ownerArtworkUrl(ownerKind, ownerId)}
      alt=""
      aria-hidden="true"
      loading={large ? "eager" : "lazy"}
      decoding="async"
      onError={() => setFailed(true)}
    />
  );
}
