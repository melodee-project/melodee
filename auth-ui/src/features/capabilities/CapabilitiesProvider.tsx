import { useCallback, useEffect, useMemo, useState } from "react";
import type { ReactNode } from "react";
import { ApiError } from "../../api/client";
import { loadServerCapabilities } from "../../api/capabilities";
import type { ServerCapabilities } from "../../api/capabilities";
import { CapabilitiesContext } from "./capabilities-context";
import type {
  CapabilitiesContextValue,
  CapabilitiesStatus,
} from "./capabilities-context";

export function CapabilitiesProvider({ children }: { children: ReactNode }) {
  const [status, setStatus] = useState<CapabilitiesStatus>("loading");
  const [capabilities, setCapabilities] = useState<ServerCapabilities | null>(null);
  const [error, setError] = useState<ApiError | null>(null);
  const [generation, setGeneration] = useState(0);

  const reload = useCallback(() => {
    setStatus("loading");
    setError(null);
    setGeneration((value) => value + 1);
  }, []);

  useEffect(() => {
    const controller = new AbortController();
    void loadServerCapabilities(controller.signal)
      .then((loaded) => {
        if (controller.signal.aborted) return;
        setCapabilities(loaded);
        setStatus("ready");
      })
      .catch((failure: unknown) => {
        if (controller.signal.aborted) return;
        setCapabilities(null);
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
  }, [generation]);

  const value = useMemo<CapabilitiesContextValue>(
    () => ({ status, capabilities, error, reload }),
    [status, capabilities, error, reload],
  );

  return (
    <CapabilitiesContext.Provider value={value}>
      {children}
    </CapabilitiesContext.Provider>
  );
}
