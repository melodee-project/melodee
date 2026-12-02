import { useCallback, useEffect, useMemo, useState, type ReactNode } from "react";
import type { AccountCapability } from "../../api/types";
import { ApiError, isUnauthorized } from "../../api/errors";
import { probeStatus } from "../../api/transport";
import { CAPABILITY_NAMES } from "../../shared/status";
import { useSession } from "../session/SessionProvider";
import {
  AdminAccessContext,
  type AdminAccessState,
  type AdminAccessContextValue,
  type CapabilityMap,
  type CapabilityState,
} from "./access-context";

type ProbeResult = {
  capability: AccountCapability;
  result: CapabilityState | "unauthenticated" | "unavailable";
  error: ApiError | null;
};

const INITIAL: CapabilityMap = Object.fromEntries(
  CAPABILITY_NAMES.map((name) => [name, "unknown"]),
) as CapabilityMap;

/**
 * The pinned API has no endpoint that returns the signed-in account's
 * capabilities. Authorization is therefore established by the server with a
 * bounded set of administrative read probes before any administration page
 * mounts. Only the HTTP status is consumed: the response body is cancelled
 * without parsing, so no protected payload enters application state.
 *
 * `200` is a grant, `403` is a denial, and any other outcome is an unavailable
 * authorization check (never a grant and never a denial). `admin_providers` has
 * no enforcing operation in contract 1.0.1 and stays `unknown`.
 */
const PROBES: ReadonlyArray<{ capability: AccountCapability; url: string }> = [
  { capability: "admin_jobs", url: "/api/v1/admin/job-controls" },
  { capability: "admin_catalog", url: "/api/v1/admin/reviews?limit=1" },
  { capability: "admin_storage", url: "/api/v1/admin/storage/volumes" },
  { capability: "admin_reports", url: "/api/v1/admin/reports/snapshots" },
  { capability: "admin_accounts", url: "/api/v1/admin/accounts?limit=1" },
];

async function runProbe(
  probe: (typeof PROBES)[number],
  signal: AbortSignal,
): Promise<ProbeResult> {
  try {
    const { status, requestId } = await probeStatus(probe.url, signal);
    if (status === 200) {
      return { capability: probe.capability, result: "granted", error: null };
    }
    if (status === 403) {
      return { capability: probe.capability, result: "denied", error: null };
    }
    if (status === 401) {
      return {
        capability: probe.capability,
        result: "unauthenticated",
        error: new ApiError({
          kind: "http",
          status: 401,
          code: "unauthenticated",
          requestId,
        }),
      };
    }
    return {
      capability: probe.capability,
      result: "unavailable",
      error: new ApiError({
        kind: "http",
        status,
        code: "authorization_check_failed",
        requestId,
      }),
    };
  } catch (caught) {
    if (signal.aborted) {
      return { capability: probe.capability, result: "unavailable", error: null };
    }
    if (isUnauthorized(caught)) {
      return {
        capability: probe.capability,
        result: "unauthenticated",
        error: caught instanceof ApiError ? caught : null,
      };
    }
    return {
      capability: probe.capability,
      result: "unavailable",
      error:
        caught instanceof ApiError
          ? caught
          : new ApiError({
              kind: "network",
              status: 0,
              code: "authorization_check_failed",
              cause: caught,
            }),
    };
  }
}

export function AdminAccessProvider({ children }: { children: ReactNode }) {
  const session = useSession();
  const [state, setState] = useState<AdminAccessState>("checking");
  const [capabilities, setCapabilities] = useState<CapabilityMap>(INITIAL);
  const [checkedAt, setCheckedAt] = useState<number | null>(null);
  const [error, setError] = useState<ApiError | null>(null);
  const [attempt, setAttempt] = useState(0);

  useEffect(() => {
    if (session.state !== "authenticated") {
      setState("anonymous");
      setCapabilities(INITIAL);
      setCheckedAt(null);
      setError(null);
      return;
    }

    const controller = new AbortController();
    let disposed = false;
    setState("checking");
    setError(null);
    setCapabilities(INITIAL);

    void Promise.all(PROBES.map((probe) => runProbe(probe, controller.signal))).then(
      (results) => {
        if (disposed || controller.signal.aborted) return;

        const next: CapabilityMap = { ...INITIAL };
        let granted = 0;
        let denied = 0;
        let unavailable = 0;
        let unauthenticated = false;
        let firstError: ApiError | null = null;

        for (const item of results) {
          if (item.result === "granted") {
            next[item.capability] = "granted";
            granted += 1;
          } else if (item.result === "denied") {
            next[item.capability] = "denied";
            denied += 1;
          } else if (item.result === "unauthenticated") {
            unauthenticated = true;
          } else {
            unavailable += 1;
            firstError ??= item.error;
          }
        }

        setCapabilities(next);
        setCheckedAt(Date.now());

        if (unauthenticated) {
          setState("anonymous");
          setError(firstError);
          session.expire();
          return;
        }
        if (granted > 0) {
          setState("authorized");
          setError(firstError);
          return;
        }
        if (denied === PROBES.length) {
          setState("unauthorized");
          setError(null);
          return;
        }
        setState("unavailable");
        setError(firstError);
        if (unavailable === 0) {
          // Defensive: an unexpected combination must fail closed.
          setState("unavailable");
        }
      },
    );

    return () => {
      disposed = true;
      controller.abort();
    };
  }, [session, attempt]);

  const retry = useCallback(() => {
    if (session.state === "authenticated") {
      setAttempt((value) => value + 1);
    } else {
      session.retry();
    }
  }, [session]);

  const markGranted = useCallback((capability: AccountCapability) => {
    setCapabilities((current) =>
      current[capability] === "granted"
        ? current
        : { ...current, [capability]: "granted" },
    );
  }, []);

  const markDenied = useCallback((capability: AccountCapability) => {
    setCapabilities((current) =>
      current[capability] === "denied"
        ? current
        : { ...current, [capability]: "denied" },
    );
  }, []);

  const value = useMemo<AdminAccessContextValue>(
    () => ({
      state,
      capabilities,
      checkedAt,
      error,
      retry,
      markGranted,
      markDenied,
    }),
    [state, capabilities, checkedAt, error, retry, markGranted, markDenied],
  );

  return (
    <AdminAccessContext.Provider value={value}>{children}</AdminAccessContext.Provider>
  );
}
