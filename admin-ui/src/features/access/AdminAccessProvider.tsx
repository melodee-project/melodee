import {
  useCallback,
  useEffect,
  useMemo,
  useRef,
  useState,
  type ReactNode,
} from "react";
import type { AccountCapability, Principal } from "../../api/types";
import { ApiError, isForbidden, isUnauthorized } from "../../api/errors";
import { getAuthPrincipal } from "../../api/endpoints";
import { CAPABILITY_NAMES } from "../../shared/status";
import { sessionProtocol } from "../../shared/session-protocol";
import { useSession } from "../session/SessionProvider";
import {
  AdminAccessContext,
  type AdminAccessState,
  type AdminAccessContextValue,
  type CapabilityMap,
} from "./access-context";

const INITIAL: CapabilityMap = Object.fromEntries(
  CAPABILITY_NAMES.map((name) => [name, "unknown"]),
) as CapabilityMap;

function deniedMap(): CapabilityMap {
  return Object.fromEntries(
    CAPABILITY_NAMES.map((name) => [name, "denied"]),
  ) as CapabilityMap;
}

/**
 * Turn the principal's effective capabilities into the presentation map.
 * Unknown capability names are ignored; every known capability is explicitly
 * `granted` or `denied`, so presentation never treats a missing entry as a
 * grant.
 */
export function capabilityMapFrom(principal: Principal | null): {
  map: CapabilityMap;
  granted: number;
} {
  const map = deniedMap();
  if (!principal) return { map, granted: 0 };
  const held = new Set(principal.capabilities);
  let granted = 0;
  for (const name of CAPABILITY_NAMES) {
    if (held.has(name)) {
      map[name] = "granted";
      granted += 1;
    }
  }
  return { map, granted };
}

type Phase = "checking" | "authorized" | "unauthorized" | "unavailable" | "anonymous";

interface Settled {
  /** Session context value the result belongs to; a new session is pending. */
  session: unknown;
  attempt: number;
  phase: Phase;
  principal: Principal | null;
  capabilities: CapabilityMap;
  checkedAt: number | null;
  error: ApiError | null;
}

const UNSETTLED: Settled = {
  session: null,
  attempt: -1,
  phase: "checking",
  principal: null,
  capabilities: INITIAL,
  checkedAt: null,
  error: null,
};

/**
 * Establishes administrative authority with exactly one authenticated call to
 * `GET /api/v1/auth/principal`. The earlier implementation probed five
 * administrative resource endpoints and inferred authority from their HTTP
 * status; that was both unnecessary (the server already knows the effective
 * grants) and incomplete (server-feature capabilities are not principal
 * authority).
 *
 * Outcomes fail closed:
 * - 401 (after the transport's single bounded cookie refresh): anonymous, and
 *   the session boundary replaces the document with the Auth UI;
 * - 403: authenticated but not permitted -> standalone access denial;
 * - disabled account or any automation-scope credential: no interactive
 *   administration authority;
 * - network failure or any other status: unavailable, never authorized.
 * The server remains authoritative for every request the shell does make.
 */
export function AdminAccessProvider({ children }: { children: ReactNode }) {
  const session = useSession();
  const [settled, setSettled] = useState<Settled>(UNSETTLED);
  const [attempt, setAttempt] = useState(0);
  const knownEpoch = useRef(sessionProtocol.invalidatedAt());

  const pending =
    session.state === "authenticated" &&
    (settled.session !== session || settled.attempt !== attempt);
  // Keep the authorized shell mounted while focus/visibility revalidation runs
  // in the background; initial sign-in, session changes and recovery from
  // non-authorized states still block until GET /api/v1/auth/principal settles.
  const revalidatingAuthorized =
    pending && settled.session === session && settled.phase === "authorized";
  const blockingCheck = pending && !revalidatingAuthorized;

  useEffect(() => {
    if (session.state !== "authenticated") return;
    const controller = new AbortController();
    let disposed = false;

    getAuthPrincipal(controller.signal)
      .then((value) => {
        if (disposed || controller.signal.aborted) return;
        knownEpoch.current = sessionProtocol.invalidatedAt();
        if (value.status !== "active") {
          // A disabled account keeps no interactive administration authority.
          setSettled({
            session,
            attempt,
            phase: "anonymous",
            principal: value,
            capabilities: deniedMap(),
            checkedAt: Date.now(),
            error: null,
          });
          session.expire();
          return;
        }
        const { map, granted } = capabilityMapFrom(value);
        setSettled({
          session,
          attempt,
          phase:
            value.automationScopes !== null
              ? "unauthorized"
              : granted > 0
                ? "authorized"
                : "unauthorized",
          principal: value,
          capabilities: map,
          checkedAt: Date.now(),
          error: null,
        });
      })
      .catch((caught: unknown) => {
        if (disposed || controller.signal.aborted) return;
        if (isUnauthorized(caught)) {
          setSettled({
            session,
            attempt,
            phase: "anonymous",
            principal: null,
            capabilities: INITIAL,
            checkedAt: Date.now(),
            error: null,
          });
          session.expire();
          return;
        }
        if (isForbidden(caught)) {
          setSettled({
            session,
            attempt,
            phase: "unauthorized",
            principal: null,
            capabilities: deniedMap(),
            checkedAt: Date.now(),
            error: null,
          });
          return;
        }
        setSettled({
          session,
          attempt,
          phase: "unavailable",
          principal: null,
          capabilities: INITIAL,
          checkedAt: Date.now(),
          error:
            caught instanceof ApiError
              ? caught
              : new ApiError({
                  kind: "network",
                  status: 0,
                  code: "authorization_check_failed",
                  cause: caught,
                }),
        });
      });

    return () => {
      disposed = true;
      controller.abort();
    };
  }, [session, attempt]);

  const state: AdminAccessState =
    session.state === "unavailable"
      ? "unavailable"
      : session.state === "anonymous"
        ? "anonymous"
        : session.state === "checking" || blockingCheck
          ? "checking"
          : settled.phase;

  const capabilities = blockingCheck ? INITIAL : settled.capabilities;
  const principal = blockingCheck ? null : settled.principal;
  const checkedAt = blockingCheck ? null : settled.checkedAt;
  const error =
    session.state === "unavailable"
      ? session.error
      : blockingCheck
        ? null
        : settled.error;

  // A grant removed while the tab stayed open must update presentation without
  // a reload. Revalidation is bounded and never treats an outage as authority.
  useEffect(() => {
    if (session.state !== "authenticated") return;
    let lastCheck = Date.now();
    const revalidate = () => {
      if (document.visibilityState === "hidden") return;
      if (Date.now() - lastCheck < 30_000) return;
      lastCheck = Date.now();
      setAttempt((value) => value + 1);
    };
    window.addEventListener("focus", revalidate);
    document.addEventListener("visibilitychange", revalidate);
    return () => {
      window.removeEventListener("focus", revalidate);
      document.removeEventListener("visibilitychange", revalidate);
    };
  }, [session.state]);

  const retry = useCallback(() => {
    if (session.state === "authenticated") {
      setAttempt((value) => value + 1);
    } else {
      session.retry();
    }
  }, [session]);

  const markGranted = useCallback((capability: AccountCapability) => {
    setSettled((current) =>
      current.capabilities[capability] === "granted"
        ? current
        : {
            ...current,
            capabilities: { ...current.capabilities, [capability]: "granted" },
          },
    );
  }, []);

  const markDenied = useCallback((capability: AccountCapability) => {
    setSettled((current) =>
      current.capabilities[capability] === "denied"
        ? current
        : {
            ...current,
            capabilities: { ...current.capabilities, [capability]: "denied" },
          },
    );
  }, []);

  const value = useMemo<AdminAccessContextValue>(
    () => ({
      state,
      principal,
      capabilities,
      checkedAt,
      error,
      retry,
      markGranted,
      markDenied,
    }),
    [state, principal, capabilities, checkedAt, error, retry, markGranted, markDenied],
  );

  return (
    <AdminAccessContext.Provider value={value}>{children}</AdminAccessContext.Provider>
  );
}
