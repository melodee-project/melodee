import { useCallback, useEffect, useRef, useState } from "react";
import { ApiError, isReauthenticationRequired, isUnauthorized } from "../../api/client";
import { useSession } from "./useSession";

export type ResourceStatus = "loading" | "ready" | "needsSignIn" | "error";

export interface SessionResource<T> {
  status: ResourceStatus;
  data: T | null;
  error: ApiError | null;
  reauthRequired: boolean;
  reload: () => void;
}

/**
 * Load a protected resource with one cookie refresh on `401`. The hook never
 * stores credentials; it only holds the validated response in React state.
 */
export function useSessionResource<T>(
  loader: (signal: AbortSignal) => Promise<T>,
): SessionResource<T> {
  const { authorized } = useSession();
  const loaderRef = useRef(loader);
  const [generation, setGeneration] = useState(0);
  const [status, setStatus] = useState<ResourceStatus>("loading");
  const [data, setData] = useState<T | null>(null);
  const [error, setError] = useState<ApiError | null>(null);
  const [reauthRequired, setReauthRequired] = useState(false);

  const reload = useCallback(() => {
    setError(null);
    setReauthRequired(false);
    setStatus((current) => (current === "error" ? "loading" : current));
    setGeneration((value) => value + 1);
  }, []);

  useEffect(() => {
    loaderRef.current = loader;
  }, [loader]);

  useEffect(() => {
    const controller = new AbortController();
    void authorized(() => loaderRef.current(controller.signal))
      .then((result) => {
        if (controller.signal.aborted) return;
        setData(result);
        setStatus("ready");
      })
      .catch((failure: unknown) => {
        if (controller.signal.aborted) return;
        if (isUnauthorized(failure)) {
          setStatus("needsSignIn");
          return;
        }
        if (isReauthenticationRequired(failure)) {
          setReauthRequired(true);
          setStatus("ready");
          return;
        }
        setError(
          failure instanceof ApiError
            ? failure
            : new ApiError({
                kind: "network",
                status: 0,
                code: "network_error",
                cause: failure,
              }),
        );
        setStatus("error");
      });
    return () => controller.abort();
  }, [authorized, generation]);

  return { status, data, error, reauthRequired, reload };
}
