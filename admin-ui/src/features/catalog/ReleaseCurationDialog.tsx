import { useState } from "react";
import { Modal, Select, TextInput } from "@mantine/core";
import { IconCheck, IconExternalLink } from "@tabler/icons-react";
import { updateRelease } from "../../api/endpoints";
import { useMutation } from "../../shared/useMutation";
import { useToast } from "../../design-system/Toast";
import { Notice } from "../../design-system/layout";
import { MutationError } from "../../design-system/AsyncBoundary";
import { Button } from "../../design-system/Button";
import { RELEASE_CLASSIFICATIONS } from "../../shared/status";
import { musicbrainzSearchUrl, parseMusicBrainzId } from "./providerIds";

const RELEASE_KINDS = [
  { value: "real", label: "Real" },
  { value: "virtual", label: "Virtual" },
] as const;

export type CurationRelease = {
  id: string;
  revision: number;
  title: string;
  kind: string;
  originalYear: number;
  classification: string;
  mainArtist: { id: string; name: string };
  musicbrainzReleaseId?: string | null;
  musicbrainzReleaseGroupId?: string | null;
};

/** Edit every scalar Release field in one revision-checked operation. */
export function ReleaseCurationDialog({
  opened,
  release,
  disabledReason,
  onClose,
  onSaved,
}: {
  opened: boolean;
  release: CurationRelease;
  disabledReason?: string;
  onClose: () => void;
  onSaved: () => void;
}) {
  const [title, setTitle] = useState(release.title);
  const [year, setYear] = useState(String(release.originalYear));
  const [mainArtistId, setMainArtistId] = useState(release.mainArtist.id);
  const [classification, setClassification] = useState(release.classification);
  const [kind, setKind] = useState(release.kind);
  const [mbReleaseInput, setMbReleaseInput] = useState(
    release.musicbrainzReleaseId ?? "",
  );
  const [mbGroupInput, setMbGroupInput] = useState(
    release.musicbrainzReleaseGroupId ?? "",
  );
  const [attempted, setAttempted] = useState(false);

  const parsedMbRelease = parseMusicBrainzId(mbReleaseInput);
  const parsedMbGroup = parseMusicBrainzId(mbGroupInput);
  const mbReleaseInvalid = parsedMbRelease === null;
  const mbGroupInvalid = parsedMbGroup === null;

  const mutation = useMutation(() =>
    updateRelease(release.id, {
      revision: release.revision,
      title: title.trim(),
      originalYear: Number(year),
      mainArtistId: mainArtistId.trim(),
      classification,
      kind,
      musicbrainzReleaseId: parsedMbRelease ?? "",
      musicbrainzReleaseGroupId: parsedMbGroup ?? "",
    }),
  );
  const { notify } = useToast();

  const reset = () => {
    setTitle(release.title);
    setYear(String(release.originalYear));
    setMainArtistId(release.mainArtist.id);
    setClassification(release.classification);
    setKind(release.kind);
    setMbReleaseInput(release.musicbrainzReleaseId ?? "");
    setMbGroupInput(release.musicbrainzReleaseGroupId ?? "");
    setAttempted(false);
    mutation.reset();
  };

  return (
    <Modal
      opened={opened}
      onClose={() => {
        if (!mutation.pending) onClose();
      }}
      title="Edit Release metadata"
      size="lg"
      closeOnClickOutside={!mutation.pending}
      closeOnEscape={!mutation.pending}
      closeButtonProps={{ "aria-label": "Close Release editor" }}
    >
      <div className="stack-sm">
        {disabledReason ? (
          <Notice tone="warning" title="Editing is not available">
            {disabledReason}
          </Notice>
        ) : null}
        <div className="form-grid">
          <div className="field">
            <label htmlFor="release-curation-title">
              Title <span className="field-required">*</span>
            </label>
            <TextInput
              id="release-curation-title"
              value={title}
              maxLength={1000}
              onChange={(event) => setTitle(event.currentTarget.value)}
              disabled={Boolean(disabledReason) || mutation.pending}
            />
          </div>
          <div className="field">
            <label htmlFor="release-curation-year">Original year</label>
            <TextInput
              id="release-curation-year"
              value={year}
              inputMode="numeric"
              onChange={(event) => setYear(event.currentTarget.value)}
              disabled={Boolean(disabledReason) || mutation.pending}
            />
          </div>
          <div className="field">
            <label htmlFor="release-curation-kind">Kind</label>
            <Select
              id="release-curation-kind"
              data={RELEASE_KINDS}
              value={kind}
              onChange={(value) => setKind(value ?? kind)}
              allowDeselect={false}
              disabled={Boolean(disabledReason) || mutation.pending}
            />
            <small>
              Changing Kind rechecks canonical Release identity. A collision is refused,
              not merged automatically.
            </small>
          </div>
          <div className="field">
            <label htmlFor="release-curation-artist">Main Artist</label>
            <TextInput
              id="release-curation-artist"
              value={mainArtistId}
              onChange={(event) => setMainArtistId(event.currentTarget.value)}
              disabled={Boolean(disabledReason) || mutation.pending}
            />
            <small>Current: {release.mainArtist.name}</small>
          </div>
          <div className="field">
            <label htmlFor="release-curation-classification">Classification</label>
            <Select
              id="release-curation-classification"
              data={RELEASE_CLASSIFICATIONS.map((value) => ({
                value,
                label: value,
              }))}
              value={classification}
              onChange={(value) => setClassification(value ?? classification)}
              allowDeselect={false}
              disabled={Boolean(disabledReason) || mutation.pending}
            />
          </div>
          <div className="field" style={{ gridColumn: "1 / -1" }}>
            <label htmlFor="release-curation-mb-release">MusicBrainz Release ID</label>
            <TextInput
              id="release-curation-mb-release"
              value={mbReleaseInput}
              placeholder="UUID or https://musicbrainz.org/release/…"
              aria-invalid={attempted && mbReleaseInvalid ? true : undefined}
              error={
                attempted && mbReleaseInvalid
                  ? "Enter a valid MusicBrainz UUID or paste a MusicBrainz release URL."
                  : undefined
              }
              onChange={(event) => setMbReleaseInput(event.currentTarget.value)}
              disabled={Boolean(disabledReason) || mutation.pending}
            />
            <small>
              Used by Cover Art Archive, fanart.tv and TheAudioDB for exact release
              covers.{" "}
              <a
                href={musicbrainzSearchUrl(
                  "release",
                  `${release.title} ${release.mainArtist.name}`,
                )}
                target="_blank"
                rel="noreferrer"
              >
                Search MusicBrainz <IconExternalLink size={12} aria-hidden />
              </a>
            </small>
          </div>
          <div className="field" style={{ gridColumn: "1 / -1" }}>
            <label htmlFor="release-curation-mb-group">
              MusicBrainz Release Group ID
            </label>
            <TextInput
              id="release-curation-mb-group"
              value={mbGroupInput}
              placeholder="UUID or https://musicbrainz.org/release-group/…"
              aria-invalid={attempted && mbGroupInvalid ? true : undefined}
              error={
                attempted && mbGroupInvalid
                  ? "Enter a valid MusicBrainz UUID or paste a MusicBrainz release-group URL."
                  : undefined
              }
              onChange={(event) => setMbGroupInput(event.currentTarget.value)}
              disabled={Boolean(disabledReason) || mutation.pending}
            />
            <small>
              Used by Cover Art Archive Release Group fallback, fanart.tv and
              TheAudioDB. Leave empty to clear.
            </small>
          </div>
        </div>
        <p className="form-note">
          Conditional on revision {release.revision}. Memberships, listener state and
          Track identities are not rewritten by a metadata correction.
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
              if (mbReleaseInvalid || mbGroupInvalid) return;
              const result = await mutation.run();
              if (result) {
                notify({
                  tone: "success",
                  title: "Release corrected",
                  message: `Server revision ${result.revision}.`,
                });
                onSaved();
                onClose();
              }
            }}
          >
            Save Release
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
