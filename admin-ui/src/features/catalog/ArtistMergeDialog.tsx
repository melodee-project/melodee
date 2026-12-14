import { useMemo, useState } from "react";
import { Modal, Select, TextInput } from "@mantine/core";
import { useDebouncedValue } from "@mantine/hooks";
import { IconArrowsExchange, IconCheck, IconSearch } from "@tabler/icons-react";
import {
  mergeArtist,
  previewArtistMerge,
  searchCatalogPage,
} from "../../api/endpoints";
import type {
  Artist,
  ArtistDetail,
  ArtistMergePreview,
  ArtistMergeReport,
} from "../../api/types";
import { useApiResource } from "../../shared/useApiResource";
import { useMutation } from "../../shared/useMutation";
import { useToast } from "../../design-system/Toast";
import { Notice, StatusPill } from "../../design-system/layout";
import { Button } from "../../design-system/Button";
import { MutationError } from "../../design-system/AsyncBoundary";
import { formatCount, humanizeToken } from "../../shared/format";
import { authReauthUrl } from "../../app/auth-ui";
import { adminContinuation } from "../../shared/return-to";

type MappingState = { targetId: string; values: Record<string, string> };

function defaultMappings(preview: ArtistMergePreview): Record<string, string> {
  const suggestions = new Map(
    preview.suggestions.map((item) => [
      item.sourceReleaseId,
      item.targetReleaseId ?? "",
    ]),
  );
  return Object.fromEntries(
    preview.sourceReleases.map((release) => [
      release.id,
      suggestions.get(release.id) ?? "",
    ]),
  );
}

/**
 * ADR-0074 Artist merge: choose a target, then review the exact merge in a second
 * dialog. Only Confirm writes. The reason is optional.
 */
export function ArtistMergeDialog({
  opened,
  source,
  onClose,
  onMerged,
}: {
  opened: boolean;
  source: ArtistDetail;
  onClose: () => void;
  onMerged: (report: ArtistMergeReport) => void;
}) {
  const { notify } = useToast();
  const [query, setQuery] = useState("");
  const [debounced] = useDebouncedValue(query.trim(), 250);
  const [target, setTarget] = useState<Artist | null>(null);
  const [mappingState, setMappingState] = useState<MappingState | null>(null);
  const [reason, setReason] = useState("");
  const [attempted, setAttempted] = useState(false);
  const [report, setReport] = useState<ArtistMergeReport | null>(null);

  const search = useApiResource(
    (signal) => searchCatalogPage(debounced, "artists", 10, null, signal),
    `artist-merge-search:${debounced}`,
    { enabled: opened && debounced.length >= 2 },
  );
  const preview = useApiResource(
    (signal) => previewArtistMerge(source.id, target?.id ?? "", signal),
    `artist-merge-preview:${source.id}:${target?.id ?? "none"}`,
    { enabled: opened && Boolean(target) },
  );
  const mutation = useMutation(
    (input: {
      targetArtistId: string;
      reason?: string;
      mappings: { sourceReleaseId: string; targetReleaseId: string | null }[];
    }) => mergeArtist(source.id, input),
  );

  const previewData = preview.data;
  const targetReleases = previewData?.targetReleases ?? [];
  const sourceReleases = previewData?.sourceReleases ?? [];
  const defaults = useMemo(
    () => (previewData ? defaultMappings(previewData) : {}),
    [previewData],
  );
  const values =
    mappingState && mappingState.targetId === previewData?.target.id
      ? mappingState.values
      : defaults;
  const updateMapping = (releaseId: string, targetReleaseId: string) => {
    if (!previewData) return;
    setMappingState({
      targetId: previewData.target.id,
      values: { ...values, [releaseId]: targetReleaseId },
    });
  };

  const mappedCount = sourceReleases.filter((release) => values[release.id]).length;
  const reasonInvalid = reason.trim().length > 0 && reason.trim().length < 3;
  const invalid = !previewData || reasonInvalid;
  const reset = () => {
    setQuery("");
    setTarget(null);
    setMappingState(null);
    setReason("");
    setAttempted(false);
    setReport(null);
  };
  const close = () => {
    if (mutation.pending) return;
    reset();
    onClose();
  };
  const back = () => {
    if (mutation.pending) return;
    setTarget(null);
    setMappingState(null);
    setAttempted(false);
  };

  const submit = async () => {
    setAttempted(true);
    if (invalid || !target) return;
    const result = await mutation.run({
      targetArtistId: target.id,
      ...(reason.trim().length > 0 ? { reason: reason.trim() } : {}),
      mappings: sourceReleases.map((release) => ({
        sourceReleaseId: release.id,
        targetReleaseId: values[release.id] || null,
      })),
    });
    if (!result) return;
    setReport(result);
    notify({
      tone: "success",
      title: "Artist merged",
      message: `${result.sourceArtistName} → ${result.targetArtistName}`,
    });
  };

  const searching = opened && target === null && report === null;
  const reviewing = opened && target !== null && report === null;
  return (
    <>
      <Modal
        opened={searching}
        onClose={close}
        size="lg"
        title={
          <span className="dialog-title">Merge {source.name} into another Artist</span>
        }
        closeOnClickOutside={!mutation.pending}
        closeOnEscape={!mutation.pending}
        withCloseButton={!mutation.pending}
        closeButtonProps={{ "aria-label": "Close merge dialog" }}
      >
        <div className="stack-sm">
          <Notice tone="warning" title="This merge cannot be undone">
            You will review the exact affected Releases and Tracks before anything is
            merged. The source Artist and mapped source Releases are deleted only when
            you confirm the second dialog.
          </Notice>
          <div className="field">
            <label htmlFor="merge-target-search">Target Artist</label>
            <TextInput
              id="merge-target-search"
              value={query}
              onChange={(event) => setQuery(event.currentTarget.value)}
              placeholder="Search by Artist name"
              leftSection={<IconSearch size={15} />}
              disabled={mutation.pending}
            />
            <small>
              Search for the Artist that will survive. The source Artist is not shown
              and reserved system Artists are excluded by the server.
            </small>
          </div>
          {debounced.length >= 2 ? (
            <div className="table-scroll">
              <table>
                <caption>Artist search results</caption>
                <thead>
                  <tr>
                    <th scope="col">Artist</th>
                    <th scope="col">Artist id</th>
                    <th scope="col">Select</th>
                  </tr>
                </thead>
                <tbody>
                  {(search.data?.artists ?? [])
                    .filter((artist) => artist.id !== source.id)
                    .map((artist) => (
                      <tr key={artist.id}>
                        <th scope="row">{artist.name}</th>
                        <td className="mono">{artist.id}</td>
                        <td>
                          <Button
                            onClick={() => {
                              setTarget(artist);
                              setQuery(artist.name);
                              setMappingState(null);
                              setAttempted(false);
                            }}
                          >
                            Select
                          </Button>
                        </td>
                      </tr>
                    ))}
                  {(search.data?.artists ?? []).filter(
                    (artist) => artist.id !== source.id,
                  ).length === 0 ? (
                    <tr>
                      <td colSpan={3}>
                        {search.status === "loading"
                          ? "Searching…"
                          : "No matching Artists. Refine the search."}
                      </td>
                    </tr>
                  ) : null}
                </tbody>
              </table>
            </div>
          ) : null}
          <div className="dialog-actions">
            <Button onClick={close} disabled={mutation.pending}>
              Cancel
            </Button>
          </div>
        </div>
      </Modal>

      <Modal
        opened={reviewing || report !== null}
        onClose={report ? () => onMerged(report) : close}
        size="xl"
        title={
          <span className="dialog-title">
            Review merging {source.name} into {target?.name ?? "the target Artist"}
          </span>
        }
        closeOnClickOutside={!mutation.pending && !report}
        closeOnEscape={!mutation.pending && !report}
        withCloseButton={!mutation.pending && !report}
        closeButtonProps={{ "aria-label": "Close merge review" }}
      >
        {report ? (
          <MergeReportPanel report={report} onOpenTarget={() => onMerged(report)} />
        ) : (
          <div className="stack-sm">
            <Notice tone="warning" title="Nothing has changed yet">
              Confirm below to move the listed data. Cancel changes nothing. Track
              consolidation follows the established quality rules.
            </Notice>
            {target && preview.error ? (
              <Notice tone="danger" title="Preview unavailable">
                {preview.error.message}
              </Notice>
            ) : null}
            {target && preview.status === "loading" ? (
              <p className="muted-block">Loading Release mapping…</p>
            ) : null}
            {target && previewData ? (
              <>
                <div className="grid2">
                  <div>
                    <h3>Source: {previewData.source.name}</h3>
                    <p className="muted-block">
                      {formatCount(previewData.source.releaseCount)} Releases ·{" "}
                      {formatCount(previewData.source.trackCreditCount)} Track credits
                    </p>
                  </div>
                  <div>
                    <h3>Target: {previewData.target.name}</h3>
                    <p className="muted-block">
                      {formatCount(previewData.target.releaseCount)} Releases ·{" "}
                      {formatCount(previewData.target.trackCreditCount)} Track credits
                    </p>
                  </div>
                </div>
                {sourceReleases.length === 0 ? (
                  <Notice tone="info" title="No Releases to map">
                    The source Artist has no live Releases. Its credits, aliases,
                    external IDs, artwork, listener state and relationships still move
                    to the target.
                  </Notice>
                ) : (
                  <div className="table-scroll">
                    <table>
                      <caption>
                        Map every source Release to a target Release or a plain Artist
                        move
                      </caption>
                      <thead>
                        <tr>
                          <th scope="col">Source Release</th>
                          <th scope="col" className="numeric">
                            Tracks
                          </th>
                          <th scope="col">Merge into</th>
                        </tr>
                      </thead>
                      <tbody>
                        {sourceReleases.map((release) => {
                          const suggested = previewData.suggestions.find(
                            (item) => item.sourceReleaseId === release.id,
                          )?.targetReleaseId;
                          return (
                            <tr key={release.id}>
                              <th scope="row">
                                {release.title}
                                <span className="row-sub">
                                  {release.year} ·{" "}
                                  {humanizeToken(release.classification)}
                                </span>
                              </th>
                              <td className="numeric">{release.trackCount}</td>
                              <td>
                                <Select
                                  aria-label={`Target Release for ${release.title}`}
                                  value={values[release.id] ?? ""}
                                  onChange={(value) =>
                                    updateMapping(release.id, value ?? "")
                                  }
                                  data={[
                                    { value: "", label: "Move under target Artist" },
                                    ...targetReleases.map((candidate) => ({
                                      value: candidate.id,
                                      label: `${candidate.title} (${candidate.year}) · ${candidate.trackCount} tracks`,
                                    })),
                                  ]}
                                  searchable={targetReleases.length > 8}
                                  disabled={mutation.pending}
                                />
                                {suggested && values[release.id] === suggested ? (
                                  <span className="row-sub">
                                    Suggested by title and year
                                  </span>
                                ) : null}
                              </td>
                            </tr>
                          );
                        })}
                      </tbody>
                    </table>
                  </div>
                )}
                <div className="chip">
                  <IconArrowsExchange size={14} />
                  {formatCount(mappedCount)} of {formatCount(sourceReleases.length)}{" "}
                  source Releases merge into a target Release; the rest move under{" "}
                  {previewData.target.name}.
                </div>
              </>
            ) : null}

            <div className="field">
              <label htmlFor="merge-reason">Reason (optional)</label>
              <textarea
                id="merge-reason"
                value={reason}
                onChange={(event) => setReason(event.currentTarget.value)}
                placeholder="Optional note for the audit report"
                disabled={mutation.pending}
              />
              <small>Leave blank when there is no useful explanation to record.</small>
            </div>
            {attempted && invalid ? (
              <Notice tone="warning" title="Merge is not ready">
                Wait for the preview to load. A reason, when supplied, must contain at
                least 3 characters.
              </Notice>
            ) : null}
            {mutation.error ? (
              <MutationError
                error={mutation.error}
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
              <Button onClick={back} disabled={mutation.pending}>
                Choose another Artist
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
        )}
      </Modal>
    </>
  );
}

function MergeReportPanel({
  report,
  onOpenTarget,
}: {
  report: ArtistMergeReport;
  onOpenTarget: () => void;
}) {
  const counts = report.counts;
  return (
    <div className="stack-sm">
      <Notice tone="success" title="Artist merge complete">
        {report.sourceArtistName} was merged into {report.targetArtistName}. The source
        Artist and absorbed Releases are deleted.
      </Notice>
      <dl className="kv">
        <dt>Releases merged</dt>
        <dd>{formatCount(counts.releasesMerged)}</dd>
        <dt>Releases moved</dt>
        <dd>{formatCount(counts.releasesMoved)}</dd>
        <dt>Tracks merged</dt>
        <dd>{formatCount(counts.tracksMerged)}</dd>
        <dt>Tracks appended</dt>
        <dd>{formatCount(counts.tracksAppended)}</dd>
        <dt>Track credits rewritten</dt>
        <dd>{formatCount(counts.trackCreditsRewritten)}</dd>
        <dt>Aliases / external IDs moved</dt>
        <dd>
          {formatCount(counts.aliasesMoved)} / {formatCount(counts.externalIdsMoved)}
        </dd>
        <dt>Listener state moved</dt>
        <dd>
          {formatCount(counts.favoritesMoved)} favorites ·{" "}
          {formatCount(counts.ratingsMoved)} ratings ·{" "}
          {formatCount(counts.dislikesMoved)} dislikes · {formatCount(counts.pinsMoved)}{" "}
          pins
        </dd>
        <dt>Relationships moved / deduplicated</dt>
        <dd>
          {formatCount(counts.relationshipsMoved)} /{" "}
          {formatCount(counts.relationshipsDeduplicated)}
        </dd>
        <dt>Artwork moved</dt>
        <dd>{formatCount(counts.artworkMoved)}</dd>
      </dl>
      <h3>Release mapping</h3>
      <div className="table-scroll">
        <table>
          <caption>Saved Release mapping for this merge</caption>
          <thead>
            <tr>
              <th scope="col">Source Release</th>
              <th scope="col">Mode</th>
              <th scope="col">Target Release</th>
              <th scope="col" className="numeric">
                Tracks moved
              </th>
              <th scope="col" className="numeric">
                Merged
              </th>
              <th scope="col" className="numeric">
                Added
              </th>
            </tr>
          </thead>
          <tbody>
            {report.releaseMappings.map((mapping) => (
              <tr key={mapping.sourceReleaseId}>
                <th scope="row">{mapping.sourceTitle}</th>
                <td>
                  <StatusPill
                    tone={mapping.mode === "merge" ? "info" : "neutral"}
                    label={mapping.mode === "merge" ? "Merged" : "Moved"}
                  />
                </td>
                <td>{mapping.targetTitle ?? "—"}</td>
                <td className="numeric">{mapping.tracksMoved}</td>
                <td className="numeric">{mapping.tracksMerged}</td>
                <td className="numeric">{mapping.tracksAppended}</td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
      <div className="dialog-actions">
        <Button variant="primary" onClick={onOpenTarget}>
          Open target Artist
        </Button>
      </div>
    </div>
  );
}
