import { useCallback, useEffect, useRef, useState } from "react";
import { usePaginationConfig } from "../../shared/pagination";
import { ApiError, isAborted } from "../../api/errors";
import {
  adminPreviewDynamicPlaylist,
  createPlaylistEvaluation,
  deletePlaylistEvaluation,
  getPlaylistEvaluation,
  previewDynamicPlaylist,
} from "../../api/endpoints";
import type { PlaylistEvaluationPage, PlaylistPreviewRequest } from "../../api/types";
import type { PlaylistScope } from "./dynamicPlaylist";

export type EvaluationMode = "explicit" | "automatic";

export type EvaluationStatus =
  "idle" | "starting" | "ready" | "paging" | "invalidated" | "error";

export type EvaluationInvalidation = {
  code: string;
  title: string;
  detail: string;
};

type SavedSession = {
  kind: "saved";
  playlistId: string;
  revision: number;
  pageSize: number;
  idempotencyKey: string;
  evaluationId?: string;
};

type DraftSession = {
  kind: "draft";
  scope: PlaylistScope;
  draft: PlaylistPreviewRequest;
  pageSize: number;
  evaluationId?: string;
};

type Session = SavedSession | DraftSession;

function newIdempotencyKey(): string {
  const cryptoApi = globalThis.crypto;
  if (cryptoApi && typeof cryptoApi.randomUUID === "function") {
    return cryptoApi.randomUUID();
  }
  return `eval-${Date.now().toString(36)}-${Math.random().toString(36).slice(2)}`;
}

export function invalidationFor(error: ApiError): EvaluationInvalidation | null {
  const code = error.code;
  const invalidated =
    error.status === 410 ||
    error.status === 404 ||
    (error.status === 409 &&
      [
        "evaluation_expired",
        "evaluation_invalidated",
        "definition_changed",
        "privacy_changed",
        "revision_conflict",
        "result_policy_required",
        "community_consent_changed",
        "not_found",
        "playlist_not_found",
      ].includes(code));
  if (!invalidated) return null;
  if (code === "result_policy_required") {
    return {
      code,
      title: "Explicit result policy required",
      detail:
        "This definition has no explicit result policy, so no saved evaluation can start. Save a bounded order and maximum in the editor, then refresh.",
    };
  }
  if (code === "privacy_changed" || code === "community_consent_changed") {
    return {
      code,
      title: "Community population changed",
      detail:
        "A listener's rating-sharing consent changed, so this evaluation was invalidated. Refresh to evaluate the current opted-in population.",
    };
  }
  if (code === "revision_conflict" || code === "definition_changed") {
    return {
      code,
      title: "Definition changed",
      detail:
        "The definition changed after this evaluation began. These results no longer represent the saved definition; refresh to evaluate the current revision.",
    };
  }
  if (error.status === 404) {
    return {
      code,
      title: "Evaluation no longer accessible",
      detail:
        "The definition was retired or access was revoked. No cached result is displayed as current. Return to the list and re-check the definition.",
    };
  }
  return {
    code,
    title: "Evaluation expired",
    detail:
      "This evaluation reached its fixed expiry. It is not refreshed automatically; start a new evaluation explicitly.",
  };
}

function asApiError(caught: unknown): ApiError {
  return caught instanceof ApiError
    ? caught
    : new ApiError({
        kind: "contract",
        status: 0,
        code: "unexpected_error",
        cause: caught,
      });
}

/**
 * Owns one transient bounded evaluation. Reads are aborted when a newer read or
 * unmount supersedes them. Starting a new evaluation cancels the owned old
 * session. Expiry, privacy and revision invalidation are surfaced for an
 * explicit refresh; nothing is reshuffled behind the operator's back.
 */
export function usePlaylistEvaluation() {
  const { defaultPageSize } = usePaginationConfig();
  const [status, setStatus] = useState<EvaluationStatus>("idle");
  const [page, setPage] = useState<PlaylistEvaluationPage | null>(null);
  const [error, setError] = useState<ApiError | null>(null);
  const [invalidation, setInvalidation] = useState<EvaluationInvalidation | null>(null);
  const [mode, setMode] = useState<EvaluationMode>("explicit");
  const [previousCount, setPreviousCount] = useState(0);
  const [pageSize, setPageSizeState] = useState(defaultPageSize);

  const sessionRef = useRef<Session | null>(null);
  const controllerRef = useRef<AbortController | null>(null);
  const epochRef = useRef(0);
  const mountedRef = useRef(true);
  const previousStack = useRef<Array<string | null>>([]);
  const currentCursor = useRef<string | null>(null);

  useEffect(() => {
    mountedRef.current = true;
    return () => {
      mountedRef.current = false;
      epochRef.current += 1;
      controllerRef.current?.abort();
      const session = sessionRef.current;
      sessionRef.current = null;
      if (session?.evaluationId) {
        void deletePlaylistEvaluation(session.evaluationId).catch(() => undefined);
      }
    };
  }, []);

  const cancelSession = useCallback((session: Session | null) => {
    if (session?.evaluationId) {
      void deletePlaylistEvaluation(session.evaluationId).catch(() => undefined);
    }
  }, []);

  const begin = useCallback(
    async (
      source: Session,
      starter: (signal: AbortSignal) => Promise<PlaylistEvaluationPage>,
    ) => {
      epochRef.current += 1;
      const epoch = epochRef.current;
      controllerRef.current?.abort();
      const controller = new AbortController();
      controllerRef.current = controller;
      const previous = sessionRef.current;
      sessionRef.current = null;
      cancelSession(previous);
      previousStack.current = [];
      currentCursor.current = null;
      setPreviousCount(0);
      setPageSizeState(source.pageSize);
      setStatus("starting");
      setError(null);
      setInvalidation(null);
      setPage(null);
      try {
        const value = await starter(controller.signal);
        if (!mountedRef.current || epoch !== epochRef.current) {
          // A superseded start must not leave an untracked server session.
          void deletePlaylistEvaluation(value.evaluationId).catch(() => undefined);
          return;
        }
        source.evaluationId = value.evaluationId;
        sessionRef.current = source;
        setPage(value);
        setStatus("ready");
      } catch (caught) {
        if (!mountedRef.current || epoch !== epochRef.current) return;
        if (isAborted(caught)) return;
        const apiError = asApiError(caught);
        const invalid = invalidationFor(apiError);
        if (invalid) {
          setInvalidation(invalid);
          setStatus("invalidated");
        } else {
          setError(apiError);
          setStatus("error");
        }
      }
    },
    [cancelSession],
  );

  const startSaved = useCallback(
    async (args: {
      playlistId: string;
      revision: number;
      mode?: EvaluationMode;
      pageSize?: number;
      idempotencyKey?: string;
    }) => {
      const selected = args.mode ?? mode;
      const pageSize = args.pageSize ?? defaultPageSize;
      const source: SavedSession = {
        kind: "saved",
        playlistId: args.playlistId,
        revision: args.revision,
        pageSize,
        idempotencyKey: args.idempotencyKey ?? newIdempotencyKey(),
      };
      await begin(source, (signal) =>
        createPlaylistEvaluation(
          args.playlistId,
          { revision: args.revision, mode: selected, pageSize },
          source.idempotencyKey,
          signal,
        ),
      );
    },
    [begin, defaultPageSize, mode],
  );

  const startDraft = useCallback(
    async (args: {
      scope: PlaylistScope;
      draft: PlaylistPreviewRequest;
      mode?: EvaluationMode;
      pageSize?: number;
    }) => {
      const selected = args.mode ?? mode;
      const pageSize = args.pageSize ?? defaultPageSize;
      const body: PlaylistPreviewRequest = {
        ...args.draft,
        mode: selected,
        pageSize,
      };
      const source: DraftSession = {
        kind: "draft",
        scope: args.scope,
        draft: body,
        pageSize,
      };
      await begin(source, (signal) =>
        args.scope === "catalog"
          ? adminPreviewDynamicPlaylist(body, signal)
          : previewDynamicPlaylist(body, signal),
      );
    },
    [begin, defaultPageSize, mode],
  );

  const readPage = useCallback(async (cursor: string | null) => {
    const session = sessionRef.current;
    if (!session?.evaluationId) return;
    epochRef.current += 1;
    const epoch = epochRef.current;
    controllerRef.current?.abort();
    const controller = new AbortController();
    controllerRef.current = controller;
    setStatus("paging");
    setError(null);
    setInvalidation(null);
    try {
      const value = await getPlaylistEvaluation(
        session.evaluationId,
        session.pageSize,
        cursor,
        controller.signal,
      );
      if (!mountedRef.current || epoch !== epochRef.current) return;
      currentCursor.current = cursor;
      setPage(value);
      setStatus("ready");
    } catch (caught) {
      if (!mountedRef.current || epoch !== epochRef.current) return;
      if (isAborted(caught)) return;
      const apiError = asApiError(caught);
      const invalid = invalidationFor(apiError);
      if (invalid) {
        setInvalidation(invalid);
        setStatus("invalidated");
      } else {
        setError(apiError);
        setStatus("error");
      }
    }
  }, []);

  const next = useCallback(() => {
    if (!page?.nextCursor) return;
    previousStack.current.push(currentCursor.current);
    setPreviousCount(previousStack.current.length);
    void readPage(page.nextCursor);
  }, [page, readPage]);

  const previous = useCallback(() => {
    if (previousStack.current.length === 0) return;
    const target = previousStack.current.pop() ?? null;
    setPreviousCount(previousStack.current.length);
    void readPage(target);
  }, [readPage]);

  const reload = useCallback(() => {
    void readPage(currentCursor.current);
  }, [readPage]);

  const changePageSize = useCallback(
    (size: number) => {
      const session = sessionRef.current;
      if (!session) {
        setPageSizeState(size);
        return;
      }
      session.pageSize = size;
      setPageSizeState(size);
      previousStack.current = [];
      currentCursor.current = null;
      setPreviousCount(0);
      void readPage(null);
    },
    [readPage],
  );

  const refresh = useCallback(async () => {
    const session = sessionRef.current;
    if (!session) return;
    if (session.kind === "saved") {
      await startSaved({
        playlistId: session.playlistId,
        revision: page?.revision ?? session.revision,
        mode: page?.mode ?? mode,
        pageSize: session.pageSize,
      });
    } else {
      await startDraft({
        scope: session.scope,
        draft: session.draft,
        mode: mode,
        pageSize: session.pageSize,
      });
    }
  }, [mode, page, startDraft, startSaved]);

  const cancel = useCallback(() => {
    epochRef.current += 1;
    controllerRef.current?.abort();
    const session = sessionRef.current;
    sessionRef.current = null;
    cancelSession(session);
    previousStack.current = [];
    currentCursor.current = null;
    setPreviousCount(0);
    setPage(null);
    setError(null);
    setInvalidation(null);
    setStatus("idle");
  }, [cancelSession]);

  return {
    status,
    page,
    error,
    invalidation,
    mode,
    setMode,
    hasSession: page !== null,
    evaluationId: page?.evaluationId ?? null,
    pageSize,
    canPrevious: previousCount > 0,
    canNext: Boolean(page?.nextCursor),
    startSaved,
    startDraft,
    next,
    previous,
    refresh,
    reload,
    changePageSize,
    cancel,
  };
}

export type PlaylistEvaluationController = ReturnType<typeof usePlaylistEvaluation>;
