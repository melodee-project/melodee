import { useState } from "react";
import { Checkbox } from "@mantine/core";
import {
  deleteAdminArtist,
  deleteAdminRelease,
  deleteAdminTrack,
} from "../../api/endpoints";
import { useMutation } from "../../shared/useMutation";
import { useToast } from "../../design-system/Toast";
import { ConfirmDialog } from "../../design-system/ConfirmDialog";

export type CatalogDeleteKind = "artist" | "release" | "track";

const NOUN: Record<CatalogDeleteKind, string> = {
  artist: "Artist",
  release: "Release",
  track: "Track",
};

/**
 * Explicit destructive deletion for one canonical entity.
 *
 * The optional cascade is a real server option, not a client-side loop: the
 * Artist request can delete its Releases and the Release request can delete its
 * exclusive Tracks. Shared Tracks are detached by the server, never deleted.
 */
export function CatalogDeleteDialog({
  kind,
  id,
  label,
  opened,
  onCancel,
  onDeleted,
}: {
  kind: CatalogDeleteKind;
  id: string;
  label: string;
  opened: boolean;
  onCancel: () => void;
  onDeleted: () => void;
}) {
  const [cascade, setCascade] = useState(kind === "artist");
  const mutation = useMutation(() => {
    if (kind === "artist") return deleteAdminArtist(id, cascade);
    if (kind === "release") return deleteAdminRelease(id, cascade);
    return deleteAdminTrack(id);
  });
  const { notify } = useToast();
  const noun = NOUN[kind];
  const cascadeLabel =
    kind === "artist"
      ? "Also delete every Release whose main Artist is this Artist"
      : kind === "release"
        ? "Also delete this Release's exclusive Tracks (shared Tracks are detached)"
        : null;

  return (
    <ConfirmDialog
      opened={opened}
      title={`Delete ${noun.toLowerCase()}`}
      intro={`This permanently removes the ${noun.toLowerCase()} and its dependent catalog rows. It cannot be undone.`}
      entity={{ label: noun, value: id, detail: label }}
      consequence={
        kind === "track"
          ? "The Track's memberships, media assets, artwork, playlist entries and listener history are deleted. There is no exception."
          : kind === "artist"
            ? "Deleting an Artist without its Releases is refused by the server while Releases still name it as main Artist."
            : "Memberships, credits and listener state for the Release are deleted. Tracks survive unless the cascade is selected."
      }
      confirmLabel={`Delete ${noun.toLowerCase()}`}
      destructive
      requirePhrase="DELETE"
      pending={mutation.pending}
      error={mutation.error}
      onCancel={onCancel}
      onConfirm={async () => {
        const result = await mutation.run();
        if (result) {
          notify({
            tone: "success",
            title: `${noun} deleted`,
            message: `Releases ${result.releasesDeleted} · Tracks ${result.tracksDeleted} · Detached ${result.tracksDetached} · Assets ${result.assetsDeleted}`,
          });
          onDeleted();
        }
      }}
      onResolveConflict={onCancel}
    >
      {cascadeLabel ? (
        <div className="field">
          <Checkbox
            checked={cascade}
            onChange={(event) => setCascade(event.currentTarget.checked)}
            label={cascadeLabel}
            disabled={mutation.pending}
          />
        </div>
      ) : null}
    </ConfirmDialog>
  );
}
