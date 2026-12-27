import { useCallback, useEffect, useRef, useState } from "react";
import {
  ApiError,
  isAborted,
  isForbidden,
  isNotFound,
  isRateLimited,
  isUnauthorized,
} from "../api/errors";
import { emitSessionExpired } from "./session-events";

export type ResourceStatus =
  "loading" | "ready" | "error" | "forbidden" | "notFound" | "unauthenticated";

export type ApiResource<T> = {
  status: ResourceStatus;
  data: T | null;
  error: ApiError | null;
  updatedAt: number | null;
  refreshing: boolean;
  /** True when an error is displayed alongside previously successful data. */
  stale: boolean;
  reload: () => void;
};

/**
 * Read one API resource with abort-on-change, an explicit retry and last-good
 * data retained for stale display. A reload never clears the current view, so
 * background refreshes do not flicker. No automatic retry is performed.
 */
export function useApiResource<T>(
  fetcher: (signal: AbortSignal) => Promise<T>,
  key: string,
  options: { enabled?: boolean; keepPreviousData?: boolean | string } = {},
): ApiResource<T> {
  const enabled = options.enabled ?? true;
  const keepIdentity =
    typeof options.keepPreviousData === "string"
      ? options.keepPreviousData
      : options.keepPreviousData
        ? "__keep__"
        : null;
  const fetcherRef = useRef(fetcher);
  const [status, setStatus] = useState<ResourceStatus>("loading");
  const [data, setData] = useState<T | null>(null);
  const [error, setError] = useState<ApiError | null>(null);
  const [updatedAt, setUpdatedAt] = useState<number | null>(null);
  const [refreshing, setRefreshing] = useState(false);
  const [reloadToken, setReloadToken] = useState(0);
  const [activeKey, setActiveKey] = useState(key);
  const [activeIdentity, setActiveIdentity] = useState<string | null>(keepIdentity);
  const [previousEnabled, setPreviousEnabled] = useState(enabled);
  const dataRef = useRef(data);

  useEffect(() => {
    fetcherRef.current = fetcher;
  }, [fetcher]);

  useEffect(() => {
    dataRef.current = data;
  }, [data]);

  if (previousEnabled !== enabled) {
    setPreviousEnabled(enabled);
    if (enabled) {
      setError(null);
      if (data !== null) setRefreshing(true);
      else setStatus("loading");
    } else {
      setRefreshing(false);
    }
  }

  // Reset synchronously when the identity key changes so a stale record cannot
  // be displayed under a new route parameter. When `keepPreviousData` opts
  // into retaining the prior view under the same identity, keep `data` visible
  // and mark `refreshing` so filter/tab/page clicks do not flash skeletons.
  if (activeKey !== key || activeIdentity !== keepIdentity) {
    const canKeep =
      keepIdentity !== null && activeIdentity === keepIdentity && data !== null;
    setActiveKey(key);
    setActiveIdentity(keepIdentity);
    setError(null);
    if (canKeep) {
      setRefreshing(enabled);
      if (status !== "ready") setStatus("loading");
    } else {
      setStatus("loading");
      setData(null);
      setUpdatedAt(null);
      setRefreshing(false);
    }
  }

  useEffect(() => {
    if (!enabled) return;
    const controller = new AbortController();
    let disposed = false;

    fetcherRef
      .current(controller.signal)
      .then((value) => {
        if (disposed) return;
        setData(value);
        setStatus("ready");
        setUpdatedAt(Date.now());
        setRefreshing(false);
      })
      .catch((caught: unknown) => {
        if (disposed || isAborted(caught)) return;
        const apiError =
          caught instanceof ApiError
            ? caught
            : new ApiError({
                kind: "contract",
                status: 0,
                code: "unexpected_error",
                cause: caught,
              });
        setError(apiError);
        setRefreshing(false);
        if (isUnauthorized(apiError)) {
          setStatus("unauthenticated");
          emitSessionExpired();
        } else if (isForbidden(apiError)) {
          setStatus("forbidden");
        } else if (isNotFound(apiError)) {
          setStatus("notFound");
        } else {
          setStatus("error");
        }
      });

    return () => {
      disposed = true;
      controller.abort();
    };
    // `data` is intentionally not a dependency: it would loop on every load.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [key, reloadToken, enabled]);

  const reload = useCallback(() => {
    if (dataRef.current !== null) setRefreshing(true);
    else setStatus("loading");
    setError(null);
    setReloadToken((token) => token + 1);
  }, []);

  return {
    status,
    data,
    error,
    updatedAt,
    refreshing,
    stale: error !== null && data !== null,
    reload,
  };
}

export function isRetryableStatus(status: ResourceStatus): boolean {
  return status === "error";
}

export function rateLimitRetryAfter(error: ApiError | null): number | null {
  if (!error || !isRateLimited(error)) return null;
  return null;
}
