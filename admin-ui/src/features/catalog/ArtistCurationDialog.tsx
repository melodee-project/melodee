import { useState } from "react";
import { Modal, Select, TextInput } from "@mantine/core";
import { IconCheck, IconExternalLink } from "@tabler/icons-react";
import { updateArtist } from "../../api/endpoints";
import { useMutation } from "../../shared/useMutation";
import { useToast } from "../../design-system/Toast";
import { Notice } from "../../design-system/layout";
import { MutationError } from "../../design-system/AsyncBoundary";
import { Button } from "../../design-system/Button";
import {
  musicbrainzSearchUrl,
  parseMusicBrainzId,
  parseWikidataId,
  wikidataSearchUrl,
} from "./providerIds";

const ARTIST_KINDS = [
  { value: "person", label: "Person" },
  { value: "group", label: "Group" },
  { value: "ensemble", label: "Ensemble" },
  { value: "orchestra", label: "Orchestra" },
  { value: "choir", label: "Choir" },
  { value: "organization", label: "Organization" },
] as const;

export type CurationArtist = {
  id: string;
  revision: number;
  name: string;
  sortName?: string | null;
  kind: string;
  musicbrainzId?: string | null;
  wikidataId?: string | null;
};

/** Edit every editable Artist field (canonical identity + artwork provider IDs)
 * in one revision-checked dialog. */
export function ArtistCurationDialog({
  opened,
  artist,
  disabledReason,
  onClose,
  onSaved,
}: {
  opened: boolean;
  artist: CurationArtist;
  disabledReason?: string;
  onClose: () => void;
  onSaved: () => void;
}) {
  const [displayName, setDisplayName] = useState(artist.name);
  const [sortName, setSortName] = useState(artist.sortName ?? "");
  const [kind, setKind] = useState(artist.kind);
  const [musicbrainzInput, setMusicbrainzInput] = useState(artist.musicbrainzId ?? "");
  const [wikidataInput, setWikidataInput] = useState(artist.wikidataId ?? "");
  const [attempted, setAttempted] = useState(false);

  const parsedMbid = parseMusicBrainzId(musicbrainzInput);
  const parsedQid = parseWikidataId(wikidataInput);
  const nameInvalid = displayName.trim().length === 0;
  const mbidInvalid = parsedMbid === null;
  const qidInvalid = parsedQid === null;

  const mutation = useMutation(() =>
    updateArtist(artist.id, {
      revision: artist.revision,
      displayName: displayName.trim(),
      sortName: sortName.trim(),
      kind,
      musicbrainzId: parsedMbid ?? "",
      wikidataId: parsedQid ?? "",
    }),
  );
  const { notify } = useToast();

  const reset = () => {
    setDisplayName(artist.name);
    setSortName(artist.sortName ?? "");
    setKind(artist.kind);
    setMusicbrainzInput(artist.musicbrainzId ?? "");
    setWikidataInput(artist.wikidataId ?? "");
    setAttempted(false);
    mutation.reset();
  };

  return (
    <Modal
      opened={opened}
      onClose={() => {
        if (!mutation.pending) onClose();
      }}
      title="Edit Artist details"
      size="lg"
      closeOnClickOutside={!mutation.pending}
      closeOnEscape={!mutation.pending}
      closeButtonProps={{ "aria-label": "Close Artist editor" }}
    >
      <div className="stack-sm">
        {disabledReason ? (
          <Notice tone="warning" title="Editing is not available">
            {disabledReason}
          </Notice>
        ) : null}
        <div className="form-grid">
          <div className="field">
            <label htmlFor="artist-curation-name">
              Display name <span className="field-required">*</span>
            </label>
            <TextInput
              id="artist-curation-name"
              value={displayName}
              maxLength={1000}
              aria-required="true"
              aria-invalid={attempted && nameInvalid ? true : undefined}
              error={attempted && nameInvalid ? "Display name is required." : undefined}
              onChange={(event) => setDisplayName(event.currentTarget.value)}
              disabled={Boolean(disabledReason) || mutation.pending}
            />
          </div>
          <div className="field">
            <label htmlFor="artist-curation-sort">Sort name</label>
            <TextInput
              id="artist-curation-sort"
              value={sortName}
              maxLength={1000}
              onChange={(event) => setSortName(event.currentTarget.value)}
              disabled={Boolean(disabledReason) || mutation.pending}
            />
            <small>Leave empty to clear the stored sort name.</small>
          </div>
          <div className="field">
            <label htmlFor="artist-curation-kind">Kind</label>
            <Select
              id="artist-curation-kind"
              data={ARTIST_KINDS}
              value={kind}
              onChange={(value) => setKind(value ?? kind)}
              allowDeselect={false}
              disabled={Boolean(disabledReason) || mutation.pending}
            />
          </div>
          <div className="field" style={{ gridColumn: "1 / -1" }}>
            <label htmlFor="artist-curation-mbid">MusicBrainz Artist ID</label>
            <TextInput
              id="artist-curation-mbid"
              value={musicbrainzInput}
              placeholder="UUID or https://musicbrainz.org/artist/…"
              aria-invalid={attempted && mbidInvalid ? true : undefined}
              error={
                attempted && mbidInvalid
                  ? "Enter a valid MusicBrainz UUID or paste a MusicBrainz artist URL."
                  : undefined
              }
              onChange={(event) => setMusicbrainzInput(event.currentTarget.value)}
              disabled={Boolean(disabledReason) || mutation.pending}
            />
            <small>
              Used by Cover Art Archive, MusicBrainz, fanart.tv, TheAudioDB and Wikidata
              artwork providers.{" "}
              <a
                href={musicbrainzSearchUrl("artist", artist.name)}
                target="_blank"
                rel="noreferrer"
              >
                Search MusicBrainz <IconExternalLink size={12} aria-hidden />
              </a>
            </small>
          </div>
          <div className="field" style={{ gridColumn: "1 / -1" }}>
            <label htmlFor="artist-curation-wikidata">Wikidata QID</label>
            <TextInput
              id="artist-curation-wikidata"
              value={wikidataInput}
              placeholder="e.g. Q187844 or https://www.wikidata.org/wiki/Q187844"
              aria-invalid={attempted && qidInvalid ? true : undefined}
              error={
                attempted && qidInvalid
                  ? "Enter a Wikidata QID (e.g. Q187844) or paste a Wikidata URL."
                  : undefined
              }
              onChange={(event) => setWikidataInput(event.currentTarget.value)}
              disabled={Boolean(disabledReason) || mutation.pending}
            />
            <small>
              Used by Wikimedia Commons for Artist portraits.{" "}
              <a href={wikidataSearchUrl(artist.name)} target="_blank" rel="noreferrer">
                Search Wikidata <IconExternalLink size={12} aria-hidden />
              </a>
            </small>
          </div>
        </div>
        <p className="form-note">
          Conditional on revision {artist.revision}. Leave a provider ID empty to clear
          it.
        </p>
        {mutation.error ? (
          <MutationError error={mutation.error} onReRead={onClose} />
        ) : null}
        <div className="button-row">
          <Button
            variant="primary"
            icon={<IconCheck size={15} />}
            pending={mutation.pending}
            disabled={Boolean(disabledReason)}
            onClick={async () => {
              setAttempted(true);
              if (nameInvalid || mbidInvalid || qidInvalid) return;
              const result = await mutation.run();
              if (result) {
                notify({
                  tone: "success",
                  title: "Artist updated",
                  message: `Server revision ${result.revision}.`,
                });
                onSaved();
                onClose();
              }
            }}
          >
            Save Artist
          </Button>
          <Button onClick={reset} disabled={mutation.pending}>
            Reset draft
          </Button>
          <Button onClick={onClose} disabled={mutation.pending}>
            Cancel
          </Button>
        </div>
      </div>
    </Modal>
  );
}
