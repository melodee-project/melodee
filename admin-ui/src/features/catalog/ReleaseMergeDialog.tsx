import { useState } from "react";
import { Modal, TextInput } from "@mantine/core";
import { useDebouncedValue } from "@mantine/hooks";
import { IconArrowsExchange, IconCheck, IconSearch } from "@tabler/icons-react";
import {
  mergeRelease,
  previewReleaseMerge,
  searchCatalogPage,
} from "../../api/endpoints";
import type { Release, ReleaseMergeResult } from "../../api/types";
import { useApiResource } from "../../shared/useApiResource";
import { useMutation } from "../../shared/useMutation";
import { useToast } from "../../design-system/Toast";
import { Notice, StatusPill } from "../../design-system/layout";
import { Button } from "../../design-system/Button";
import { MutationError } from "../../design-system/AsyncBoundary";
import { formatCount, humanizeToken } from "../../shared/format";
import { authReauthUrl } from "../../app/auth-ui";
import { adminContinuation } from "../../shared/return-to";

/** Merge a source Release into another Release, including a different main Artist. */
export function ReleaseMergeDialog({
  opened,
  source,
  initialTarget = null,
  onClose,
  onMerged,
}: {
  opened: boolean;
  source: Release;
  initialTarget?: Release | null;
  onClose: () => void;
  onMerged: (result: ReleaseMergeResult) => void;
}) {
  const { notify } = useToast();
  const [query, setQuery] = useState("");
  const [debounced] = useDebouncedValue(query.trim(), 250);
  const [target, setTarget] = useState<Release | null>(initialTarget);
  const [reason, setReason] = useState("");
  const [attempted, setAttempted] = useState(false);
  const [result, setResult] = useState<ReleaseMergeResult | null>(null);
  const search = useApiResource(
    (signal) => searchCatalogPage(debounced, "releases", 10, null, signal),
    `release-merge-search:${debounced}`,
    { enabled: opened && debounced.length >= 2 },
  );
  const preview = useApiResource(
    (signal) => previewReleaseMerge(source.id, target?.id ?? "", signal),
    `release-merge-preview:${source.id}:${target?.id ?? "none"}`,
    { enabled: opened && Boolean(target) },
  );
  const mutation = useMutation(
    (input: { targetReleaseId: string; previewFingerprint: string; reason?: string }) =>
      mergeRelease(
        source.id,
        input.targetReleaseId,
        input.previewFingerprint,
        input.reason,
      ),
  );
  const invalidReason = reason.trim().length > 0 && reason.trim().length < 3;
  const invalid = !preview.data || invalidReason;
  const reset = () => {
    setQuery("");
    setTarget(initialTarget);
    setReason("");
    setAttempted(false);
    setResult(null);
  };
  const close = () => {
    if (mutation.pending) return;
    reset();
    onClose();
  };

  const submit = async () => {
    setAttempted(true);
    if (invalid || !target || !preview.data) return;
    const outcome = await mutation.run({
      targetReleaseId: target.id,
      previewFingerprint: preview.data.previewFingerprint,
      ...(reason.trim().length > 0 ? { reason: reason.trim() } : {}),
    });
    if (!outcome) return;
    setResult(outcome);
    notify({
      tone: "success",
      title: "Release merged",
      message: `${outcome.sourceTitle} → ${outcome.targetTitle}`,
    });
  };

  return (
    <>
      <Modal
        opened={opened && target === null && result === null}
        onClose={close}
        title={`Merge Release “${source.title}” into another Release`}
        size="lg"
      >
        <div className="stack-sm">
          <Notice tone="warning" title="Nothing has changed yet">
            The next dialog previews every Track membership that will move. Confirm only
            there. The target Release keeps its metadata and main Artist.
          </Notice>
          <div className="field">
            <label htmlFor="release-merge-search">Target Release</label>
            <TextInput
              id="release-merge-search"
              value={query}
              onChange={(event) => setQuery(event.currentTarget.value)}
              placeholder="Search Release title"
              leftSection={<IconSearch size={15} />}
            />
          </div>
          {debounced.length >= 2 ? (
            <div className="table-scroll">
              <table>
                <caption>Release search results</caption>
                <thead>
                  <tr>
                    <th scope="col">Release</th>
                    <th scope="col">Artist</th>
                    <th scope="col">Year</th>
                    <th scope="col">Select</th>
                  </tr>
                </thead>
                <tbody>
                  {(search.data?.releases ?? [])
                    .filter((release) => release.id !== source.id)
                    .map((release) => (
                      <tr key={release.id}>
                        <th scope="row">{release.title}</th>
                        <td>{release.mainArtist.name}</td>
                        <td>{release.originalYear}</td>
                        <td>
                          <Button
                            onClick={() => {
                              setTarget(release);
                              setQuery(release.title);
                              setAttempted(false);
                            }}
                          >
                            Select
                          </Button>
                        </td>
                      </tr>
                    ))}
                </tbody>
              </table>
            </div>
          ) : null}
          <div className="dialog-actions">
            <Button onClick={close}>Cancel</Button>
          </div>
        </div>
      </Modal>

      <Modal
        opened={opened && target !== null && result === null}
        onClose={close}
        title={`Review merging “${source.title}” into “${target?.title ?? ""}”`}
        size="xl"
      >
        <div className="stack-sm">
          <Notice tone="warning" title="Nothing has changed yet">
            Confirm moves the source memberships into the target and removes the source
            Release. Track artist credits are not reassigned to the target's main
            Artist.
          </Notice>
          {preview.error ? (
            <Notice tone="danger" title="Preview unavailable">
              {preview.error.message}
            </Notice>
          ) : null}
          {preview.status === "loading" ? (
            <p className="muted-block">Loading memberships…</p>
          ) : null}
          {preview.data ? (
            <>
              <div className="grid2">
                <div>
                  <h3>Source: {preview.data.source.title}</h3>
                  <p>{preview.data.source.mainArtistName}</p>
                  <p className="muted-block">
                    {formatCount(preview.data.source.trackCount)} tracks ·{" "}
                    {preview.data.source.originalYear} ·{" "}
                    {humanizeToken(preview.data.source.kind)}
                  </p>
                </div>
                <div>
                  <h3>Target: {preview.data.target.title}</h3>
                  <p>{preview.data.target.mainArtistName}</p>
                  <p className="muted-block">
                    {formatCount(preview.data.target.trackCount)} tracks ·{" "}
                    {preview.data.target.originalYear} ·{" "}
                    {humanizeToken(preview.data.target.kind)}
                  </p>
                </div>
              </div>
              <div className="table-scroll">
                <table>
                  <caption>Track memberships that will move</caption>
                  <thead>
                    <tr>
                      <th scope="col">Disc</th>
                      <th scope="col">Position</th>
                      <th scope="col">Track</th>
                    </tr>
                  </thead>
                  <tbody>
                    {preview.data.source.tracks.map((track) => (
                      <tr key={track.id}>
                        <td>{track.discNumber}</td>
                        <td>{track.position}</td>
                        <th scope="row">
                          {track.displayTitle ?? track.trackTitle}
                          {track.isAddition ? (
                            <StatusPill tone="info" label="Addition" />
                          ) : null}
                        </th>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
              <div className="chip">
                <IconArrowsExchange size={14} />
                Tracks already on the target follow the established merge rules;
                different titles are appended.
              </div>
            </>
          ) : null}
          <div className="field">
            <label htmlFor="release-merge-reason">Reason (optional)</label>
            <textarea
              id="release-merge-reason"
              value={reason}
              onChange={(event) => setReason(event.currentTarget.value)}
              placeholder="Optional note for the audit report"
              disabled={mutation.pending}
            />
          </div>
          {attempted && invalid ? (
            <Notice tone="warning" title="Merge is not ready">
              Wait for the preview. A reason, when supplied, must contain at least 3
              characters.
            </Notice>
          ) : null}
          {mutation.error ? (
            <MutationError
              error={mutation.error}
              onReRead={() => {
                mutation.reset();
                preview.reload();
              }}
              onReauthenticate={() =>
                window.location.assign(
                  authReauthUrl(
                    adminContinuation(
                      `${window.location.pathname}${window.location.search}`,
                    ),
                  ),
                )
              }
            />
          ) : null}
          <div className="dialog-actions">
            <Button onClick={close} disabled={mutation.pending}>
              Cancel
            </Button>
            <Button
              variant="primary"
              icon={<IconCheck size={15} />}
              pending={mutation.pending}
              disabled={invalid}
              onClick={() => void submit()}
            >
              Confirm merge
            </Button>
          </div>
        </div>
      </Modal>

      <Modal
        opened={result !== null}
        onClose={() => result && onMerged(result)}
        title="Release merge complete"
        size="md"
      >
        {result ? (
          <div className="stack-sm">
            <Notice tone="success" title="The source Release was merged">
              {result.sourceTitle} was merged into {result.targetTitle}. The target now
              has revision {result.targetRevision}.
            </Notice>
            <dl className="kv">
              <dt>Moved</dt>
              <dd>{result.tracksMoved}</dd>
              <dt>Consolidated</dt>
              <dd>{result.tracksMerged}</dd>
              <dt>Appended</dt>
              <dd>{result.tracksAppended}</dd>
              <dt>Deduplicated</dt>
              <dd>{result.tracksDeduplicated}</dd>
            </dl>
            <div className="dialog-actions">
              <Button variant="primary" onClick={() => onMerged(result)}>
                Open target Release
              </Button>
            </div>
          </div>
        ) : null}
      </Modal>
    </>
  );
}
