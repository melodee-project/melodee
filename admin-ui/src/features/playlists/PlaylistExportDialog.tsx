import { useEffect, useRef, useState } from "react";
import { Modal } from "@mantine/core";
import { IconAlertTriangle, IconDownload } from "@tabler/icons-react";
import { ApiError, isAborted } from "../../api/errors";
import {
  createPlaylistEvaluation,
  deletePlaylistEvaluation,
  exportPlaylistEvaluationSnapshot,
  getPlaylistEvaluation,
} from "../../api/endpoints";
import type {
  DynamicPlaylistDefinition,
  PlaylistEvaluationItem,
} from "../../api/types";
import { downloadJson } from "../../shared/download";
import { Button } from "../../design-system/Button";
import { Notice } from "../../design-system/layout";
import { MutationError } from "../../design-system/AsyncBoundary";
import { policyLabel, snapshotFilename } from "./dynamicPlaylist";
import type { EvaluationMode } from "./usePlaylistEvaluation";

const PAGE_SIZE = 100;
const MAX_PAGES = 20;

type CollectedEvaluation = {
  items: PlaylistEvaluationItem[];
  resultCount: number;
};

async function collectPages(
  evaluationId: string,
  signal: AbortSignal,
): Promise<CollectedEvaluation> {
  const items: PlaylistEvaluationItem[] = [];
  let resultCount = 0;
  let cursor: string | null = null;
  for (let page = 0; page < MAX_PAGES; page += 1) {
    const value = await getPlaylistEvaluation(evaluationId, PAGE_SIZE, cursor, signal);
    if (page === 0) resultCount = value.resultCount;
    items.push(...value.items);
    if (!value.nextCursor) return { items, resultCount };
    cursor = value.nextCursor;
  }
  throw new ApiError({
    kind: "contract",
    status: 0,
    code: "snapshot_too_large",
  });
}

/**
 * Distinct snapshot export. It evaluates (or reuses) one bounded evaluation,
 * pages the complete ordered result, then downloads the server's static
 * snapshot document. The definition export is a separate action entirely.
 */
export function PlaylistExportDialog({
  opened,
  definition,
  currentEvaluationId,
  onClose,
}: {
  opened: boolean;
  definition: DynamicPlaylistDefinition;
  currentEvaluationId?: string | null;
  onClose: () => void;
}) {
  const [mode, setMode] = useState<EvaluationMode>("explicit");
  const [pending, setPending] = useState(false);
  const [error, setError] = useState<ApiError | null>(null);
  const [message, setMessage] = useState<string | null>(null);
  const ownedEvaluation = useRef<string | null>(null);
  const controllerRef = useRef<AbortController | null>(null);

  useEffect(() => {
    return () => {
      controllerRef.current?.abort();
      const owned = ownedEvaluation.current;
      ownedEvaluation.current = null;
      if (owned) void deletePlaylistEvaluation(owned).catch(() => undefined);
    };
  }, []);

  const close = () => {
    if (pending) return;
    controllerRef.current?.abort();
    const owned = ownedEvaluation.current;
    ownedEvaluation.current = null;
    if (owned) void deletePlaylistEvaluation(owned).catch(() => undefined);
    setError(null);
    setMessage(null);
    onClose();
  };

  const blockedReason =
    definition.resultPolicy === null
      ? "This legacy definition has no explicit result policy. Save a bounded policy before exporting a snapshot."
      : !definition.isActive
        ? "A snapshot is exported from an active saved evaluation. This definition is inactive; activate it explicitly or preview the draft in the editor instead."
        : null;

  const run = async () => {
    if (pending || blockedReason) return;
    setPending(true);
    setError(null);
    setMessage(null);
    const controller = new AbortController();
    controllerRef.current?.abort();
    controllerRef.current = controller;
    try {
      let evaluationId = currentEvaluationId ?? ownedEvaluation.current;
      if (!evaluationId) {
        const started = await createPlaylistEvaluation(definition.id, {
          revision: definition.revision,
          mode,
          pageSize: PAGE_SIZE,
        });
        evaluationId = started.evaluationId;
        ownedEvaluation.current = evaluationId;
        const initial = started.resultCount;
        setMessage(
          `Evaluation started: ${initial} of ${started.appliedPolicy.maxTracks} cap.`,
        );
      }
      if (controller.signal.aborted) return;
      const complete = await collectPages(evaluationId, controller.signal);
      if (controller.signal.aborted) return;
      const snapshot = await exportPlaylistEvaluationSnapshot(
        evaluationId,
        controller.signal,
      );
      if (controller.signal.aborted) return;
      if (
        snapshot.entries.length !== complete.resultCount ||
        complete.items.length !== complete.resultCount
      ) {
        throw new ApiError({
          kind: "contract",
          status: 0,
          code: "incomplete_snapshot",
        });
      }
      downloadJson(snapshotFilename(definition.title), snapshot);
      setMessage(
        `Static snapshot of ${snapshot.entries.length} evaluated Tracks downloaded. This did not create a static playlist.`,
      );
    } catch (caught) {
      if (isAborted(caught)) return;
      setError(
        caught instanceof ApiError
          ? caught
          : new ApiError({
              kind: "contract",
              status: 0,
              code: "unexpected_error",
              cause: caught,
            }),
      );
    } finally {
      if (!controller.signal.aborted) setPending(false);
    }
  };

  return (
    <Modal
      opened={opened}
      onClose={close}
      title={<span className="dialog-title">Export evaluated snapshot</span>}
      size="lg"
      closeOnClickOutside={!pending}
      closeOnEscape={!pending}
      withCloseButton={!pending}
      closeButtonProps={{ "aria-label": "Close snapshot export" }}
    >
      <div className="stack-sm">
        <div className="dialog-entity">
          <strong>{definition.title}</strong>
          <span className="mono-block">{definition.id}</span>
          <div className="muted-block">
            Revision {definition.revision} · {policyLabel(definition.resultPolicy)}
          </div>
        </div>

        <Notice tone="info" title="Static snapshot, not a definition export">
          <p>
            A snapshot captures the complete ordered Tracks of one current-account
            evaluation at one instant. It is not the definition JSON and it never
            creates a static playlist; use the documented CLI snapshot import for that.
          </p>
        </Notice>

        {blockedReason ? (
          <Notice tone="warning" title="Snapshot unavailable">
            <p>{blockedReason}</p>
          </Notice>
        ) : (
          <>
            <fieldset className="field">
              <legend>Evaluation mode</legend>
              <label>
                <input
                  type="radio"
                  name="snapshot-mode"
                  checked={mode === "explicit"}
                  onChange={() => setMode("explicit")}
                />
                Explicit selection
              </label>
              <label>
                <input
                  type="radio"
                  name="snapshot-mode"
                  checked={mode === "automatic"}
                  onChange={() => setMode("automatic")}
                />
                Apply my automatic playback exclusions
              </label>
              <small>
                {currentEvaluationId
                  ? "The current evaluation for this page is reused; otherwise a new evaluation starts."
                  : "No evaluation is open, so export begins one bounded evaluation."}
              </small>
            </fieldset>
            <p className="muted-block">
              The complete ordered result is paged in batches of {PAGE_SIZE} before the
              server snapshot is written. Importing this file later restores a static
              playlist with those Tracks; it does not restore the MQL query.
            </p>
          </>
        )}

        {message ? (
          <Notice tone="success" title="Snapshot export">
            <p>{message}</p>
          </Notice>
        ) : null}
        {error ? (
          <MutationError
            error={error}
            title={
              error.code === "incomplete_snapshot"
                ? "The snapshot was incomplete"
                : undefined
            }
          />
        ) : null}

        <div className="dialog-actions">
          <Button onClick={close} disabled={pending} data-autofocus>
            Close
          </Button>
          <Button
            variant="primary"
            icon={<IconDownload size={15} />}
            pending={pending}
            disabled={Boolean(blockedReason)}
            onClick={() => void run()}
          >
            Evaluate and download snapshot
          </Button>
        </div>
        <p className="muted-block">
          <IconAlertTriangle size={13} aria-hidden="true" /> Filename ends with{" "}
          <code>.playlist-snapshot.json</code>; the definition download ends with{" "}
          <code>.dynamic-playlist.json</code>.
        </p>
      </div>
    </Modal>
  );
}
