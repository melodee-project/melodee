import { useState } from "react";
import { Modal, Select, TextInput } from "@mantine/core";
import { IconCheck } from "@tabler/icons-react";
import { updateRelease } from "../../api/endpoints";
import { useMutation } from "../../shared/useMutation";
import { useToast } from "../../design-system/Toast";
import { Notice } from "../../design-system/layout";
import { MutationError } from "../../design-system/AsyncBoundary";
import { Button } from "../../design-system/Button";
import { RELEASE_CLASSIFICATIONS } from "../../shared/status";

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
  const mutation = useMutation(() =>
    updateRelease(release.id, {
      revision: release.revision,
      title: title.trim(),
      originalYear: Number(year),
      mainArtistId: mainArtistId.trim(),
      classification,
      kind,
    }),
  );
  const { notify } = useToast();

  const reset = () => {
    setTitle(release.title);
    setYear(String(release.originalYear));
    setMainArtistId(release.mainArtist.id);
    setClassification(release.classification);
    setKind(release.kind);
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
