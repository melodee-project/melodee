import { useState } from "react";
import { Modal, TextInput } from "@mantine/core";
import { useDebouncedValue } from "@mantine/hooks";
import { IconLink, IconSearch } from "@tabler/icons-react";
import { confirmAdminCurationCandidate, searchCatalogPage } from "../../api/endpoints";
import { useApiResource } from "../../shared/useApiResource";
import { useMutation } from "../../shared/useMutation";
import { useToast } from "../../design-system/Toast";
import { MutationError } from "../../design-system/AsyncBoundary";
import { Button } from "../../design-system/Button";
import { ArtworkThumbnail } from "../catalog/ArtworkThumbnail";

const UUID_RE = /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i;

export type LinkCurationReleaseDialogProps = {
  opened: boolean;
  referenceId: string | null;
  referenceArtist: string;
  referenceTitle: string;
  referenceYear?: number | null;
  currentReleaseId?: string | null;
  onClose: () => void;
  onLinked: () => void;
};

function LinkCurationReleaseDialogBody({
  referenceId,
  referenceArtist,
  referenceTitle,
  referenceYear,
  currentReleaseId,
  onClose,
  onLinked,
}: {
  referenceId: string;
  referenceArtist: string;
  referenceTitle: string;
  referenceYear?: number | null;
  currentReleaseId?: string | null;
  onClose: () => void;
  onLinked: () => void;
}) {
  const { notify } = useToast();
  const [query, setQuery] = useState(referenceTitle);
  const [debounced] = useDebouncedValue(query.trim(), 200);
  const search = useApiResource(
    (signal) => searchCatalogPage(debounced, "releases", 15, null, signal),
    `curation-release-link:${referenceId}:${debounced}`,
    { enabled: debounced.length >= 2, keepPreviousData: referenceId },
  );
  const mutation = useMutation((releaseId: string) =>
    confirmAdminCurationCandidate(referenceId, { candidateId: releaseId }),
  );

  const releases = search.data?.releases ?? [];
  const trimmedQuery = debounced.toLowerCase();
  const isUuidQuery = UUID_RE.test(debounced);
  const uuidInResults =
    isUuidQuery && releases.some((r) => r.id.toLowerCase() === trimmedQuery);

  const linkRelease = async (releaseId: string, label?: string) => {
    const result = await mutation.run(releaseId);
    if (!result) return;
    notify({
      tone: "success",
      title: "Release linked",
      message: label ? `${referenceTitle} → ${label}` : referenceTitle,
    });
    onLinked();
    onClose();
  };

  return (
    <div className="stack-sm">
      <p className="muted-block">
        Link{" "}
        <strong>
          {referenceArtist} — {referenceTitle}
        </strong>
        {referenceYear ? ` (${referenceYear})` : ""} to an existing catalog Release.
      </p>
      <TextInput
        id="curation-release-search"
        label="Catalog Release search or ID"
        value={query}
        onChange={(event) => setQuery(event.currentTarget.value)}
        placeholder="Search Release title or paste a Release UUID"
        leftSection={<IconSearch size={15} />}
      />
      <MutationError error={mutation.error} title="Release not linked" />
      {isUuidQuery && !uuidInResults ? (
        <div className="dialog-actions">
          <Button
            variant="primary"
            icon={<IconLink size={15} />}
            pending={mutation.pending}
            disabled={
              Boolean(currentReleaseId) &&
              currentReleaseId?.toLowerCase() === trimmedQuery
            }
            onClick={() => void linkRelease(debounced)}
          >
            {currentReleaseId?.toLowerCase() === trimmedQuery
              ? "Currently linked"
              : "Link by Release ID"}
          </Button>
        </div>
      ) : null}
      {debounced.length >= 2 ? (
        search.status === "loading" && !search.data ? (
          <p className="muted-block">Searching catalog Releases…</p>
        ) : releases.length === 0 ? (
          <p className="muted-block">No matching catalog Releases found.</p>
        ) : (
          <div className="table-scroll">
            <table>
              <caption>Catalog Releases matching search</caption>
              <thead>
                <tr>
                  <th scope="col">Release</th>
                  <th scope="col">Artist</th>
                  <th scope="col">Year</th>
                  <th scope="col">Action</th>
                </tr>
              </thead>
              <tbody>
                {releases.map((release) => {
                  const isLinked =
                    Boolean(currentReleaseId) &&
                    release.id.toLowerCase() === currentReleaseId?.toLowerCase();
                  return (
                    <tr key={release.id}>
                      <th scope="row">
                        <div className="curation-entry-title">
                          <ArtworkThumbnail ownerKind="release" ownerId={release.id} />
                          <span>{release.title}</span>
                        </div>
                      </th>
                      <td>{release.mainArtist.name}</td>
                      <td>{release.originalYear ?? "—"}</td>
                      <td>
                        <Button
                          compact
                          variant={isLinked ? "secondary" : "primary"}
                          icon={<IconLink size={14} />}
                          disabled={isLinked}
                          pending={mutation.pending}
                          onClick={() => void linkRelease(release.id, release.title)}
                        >
                          {isLinked ? "Linked" : "Link"}
                        </Button>
                      </td>
                    </tr>
                  );
                })}
              </tbody>
            </table>
          </div>
        )
      ) : (
        <p className="muted-block">
          Enter at least two characters to search catalog Releases, or paste a Release
          UUID.
        </p>
      )}
      <div className="dialog-actions">
        <Button onClick={onClose} disabled={mutation.pending}>
          Cancel
        </Button>
      </div>
    </div>
  );
}

/** Search and manually link a catalog Release to a Curation reference. */
export function LinkCurationReleaseDialog({
  opened,
  referenceId,
  referenceArtist,
  referenceTitle,
  referenceYear,
  currentReleaseId,
  onClose,
  onLinked,
}: LinkCurationReleaseDialogProps) {
  return (
    <Modal
      opened={opened && Boolean(referenceId)}
      onClose={onClose}
      title="Link to catalog Release"
      size="70%"
    >
      {opened && referenceId ? (
        <LinkCurationReleaseDialogBody
          key={`${referenceId}:${referenceTitle}`}
          referenceId={referenceId}
          referenceArtist={referenceArtist}
          referenceTitle={referenceTitle}
          referenceYear={referenceYear}
          currentReleaseId={currentReleaseId}
          onClose={onClose}
          onLinked={onLinked}
        />
      ) : null}
    </Modal>
  );
}
