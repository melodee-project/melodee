import {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useMemo,
  useRef,
  useState,
  type ReactNode,
} from "react";
import { flushSync } from "react-dom";
import { getAuthCapabilities, getCapabilities, logout } from "../../api/endpoints";
import type { AuthCapabilities, Capabilities } from "../../api/types";
import { ApiError, isUnauthorized } from "../../api/errors";
import { sessionProtocol } from "../../shared/session-protocol";
import { onSessionExpired } from "../../shared/session-events";

export type SessionState = "checking" | "authenticated" | "anonymous" | "unavailable";

export type SignOutOutcome = "revoked" | "already_signed_out" | "unconfirmed";

type SessionContextValue = {
  state: SessionState;
  capabilities: Capabilities | null;
  authCapabilities: AuthCapabilities | null;
  authCapabilitiesChecked: boolean;
  error: ApiError | null;
  retry: () => void;
  /** Invalidate local session state after a confirmed 401. The API session
   * remains the only credential; this only drives the redirect boundary. */
  expire: () => void;
  /** Revoke the server session and always clear local private state. The API
   * confirmation is reported truthfully: `unconfirmed` means the request failed
   * or its response was lost, so no server revocation is claimed. */
  signOut: () => Promise<SignOutOutcome>;
  signOutUnconfirmed: boolean;
  signOutError: ApiError | null;
};

const SessionContext = createContext<SessionContextValue | null>(null);

interface Settled {
  attempt: number;
  state: Exclude<SessionState, "checking">;
  capabilities: Capabilities | null;
  error: ApiError | null;
}

const UNSETTLED: Settled = {
  attempt: -1,
  state: "anonymous",
  capabilities: null,
  error: null,
};

interface AuthCapabilityResult {
  attempt: number;
  value: AuthCapabilities | null;
  checked: boolean;
}

/**
 * Establishes the same-origin cookie session by making one authenticated read.
 * The API owns the cookie and CSRF boundary; this provider never sees or stores a
 * bearer token. A confirmed 401 (after the transport's single bounded refresh)
 * means the operator must use the Melodee Auth UI.
 *
 * Cross-tab logout and invalidation use the shared session protocol so another
 * Admin or Auth tab clears protected content immediately, and a suspended or
 * bfcache-restored document revalidates before protected content is shown again.
 */
export function SessionProvider({ children }: { children: ReactNode }) {
  const [settled, setSettled] = useState<Settled>(UNSETTLED);
  const [anonymous, setAnonymous] = useState(false);
  const [authResult, setAuthResult] = useState<AuthCapabilityResult>({
    attempt: -1,
    value: null,
    checked: false,
  });
  const [attempt, setAttempt] = useState(0);
  const [signOutUnconfirmed, setSignOutUnconfirmed] = useState(false);
  const [signOutError, setSignOutError] = useState<ApiError | null>(null);
  const knownEpoch = useRef(sessionProtocol.invalidatedAt());
  const mounted = useRef(true);

  useEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
    };
  }, []);

  useEffect(() => {
    const controller = new AbortController();
    const attemptId = attempt;

    // Public discovery: used only to choose the correct entry (installation
    // bootstrap versus sign-in). It is not member data.
    getAuthCapabilities(controller.signal)
      .then((auth) => {
        if (controller.signal.aborted) return;
        setAuthResult({ attempt: attemptId, value: auth, checked: true });
      })
      .catch(() => {
        if (controller.signal.aborted) return;
        setAuthResult({ attempt: attemptId, value: null, checked: true });
      });

    getCapabilities(controller.signal)
      .then((value) => {
        if (!mounted.current || controller.signal.aborted) return;
        knownEpoch.current = sessionProtocol.invalidatedAt();
        setAnonymous(false);
        setSettled({
          attempt: attemptId,
          state: "authenticated",
          capabilities: value,
          error: null,
        });
      })
      .catch((caught: unknown) => {
        if (!mounted.current || controller.signal.aborted) return;
        if (isUnauthorized(caught)) {
          setAnonymous(true);
          setSettled({
            attempt: attemptId,
            state: "anonymous",
            capabilities: null,
            error: null,
          });
          return;
        }
        setSettled({
          attempt: attemptId,
          state: "unavailable",
          capabilities: null,
          error:
            caught instanceof ApiError
              ? caught
              : new ApiError({
                  kind: "network",
                  status: 0,
                  code: "session_check_failed",
                }),
        });
      });

    return () => controller.abort();
  }, [attempt]);

  const pending = settled.attempt !== attempt;
  const state: SessionState = anonymous
    ? "anonymous"
    : pending
      ? "checking"
      : settled.state;
  const capabilities = state === "authenticated" ? settled.capabilities : null;
  const error = state === "unavailable" ? settled.error : null;
  const authPending = authResult.attempt !== attempt;
  const authCapabilities = authPending ? null : authResult.value;
  const authCapabilitiesChecked = !authPending && authResult.checked;

  const clearLocal = useCallback(() => {
    setAnonymous(true);
  }, []);

  const expire = useCallback(() => {
    clearLocal();
    sessionProtocol.invalidate("unauthorized");
  }, [clearLocal]);

  useEffect(() => onSessionExpired(expire), [expire]);

  // Clear protected content the moment another same-origin tab signs out or
  // learns that the session was invalidated. Only a non-secret timestamp and
  // reason travel on the channel.
  useEffect(
    () =>
      sessionProtocol.subscribe((signal) => {
        if (signal.at <= knownEpoch.current) return;
        knownEpoch.current = signal.at;
        if (mounted.current) clearLocal();
      }),
    [clearLocal],
  );

  // A suspended or restored document invalidates before protected content is
  // shown again, and revalidates against the API rather than trusting the DOM
  // snapshot the browser restored.
  useEffect(() => {
    const invalidateIfChanged = () => {
      const epoch = sessionProtocol.invalidatedAt();
      if (epoch <= knownEpoch.current) return false;
      knownEpoch.current = epoch;
      flushSync(clearLocal);
      return true;
    };
    const onPageShow = (event: PageTransitionEvent) => {
      if (!event.persisted) return;
      if (invalidateIfChanged()) return;
      flushSync(() => {
        setAnonymous(false);
        setAttempt((value) => value + 1);
      });
    };
    const onVisibility = () => {
      if (document.visibilityState === "visible") invalidateIfChanged();
    };
    window.addEventListener("pageshow", onPageShow);
    document.addEventListener("visibilitychange", onVisibility);
    return () => {
      window.removeEventListener("pageshow", onPageShow);
      document.removeEventListener("visibilitychange", onVisibility);
    };
  }, [clearLocal]);

  const retry = useCallback(() => {
    setAnonymous(false);
    setAttempt((value) => value + 1);
  }, []);

  const signOut = useCallback(async (): Promise<SignOutOutcome> => {
    let outcome: SignOutOutcome;
    let failure: ApiError | null = null;
    try {
      await logout();
      outcome = "revoked";
    } catch (caught) {
      if (isUnauthorized(caught)) {
        // The server already considers this session ended; that is a truthful
        // signed-out outcome, not a failure. The transport only reports 401 after
        // its one bounded refresh was also rejected, which proves the session
        // cannot authenticate.
        outcome = "already_signed_out";
      } else {
        outcome = "unconfirmed";
        failure =
          caught instanceof ApiError
            ? caught
            : new ApiError({
                kind: "network",
                status: 0,
                code: "logout_unconfirmed",
                cause: caught,
              });
      }
    }
    // Local private state is always cleared, even when the server revocation is
    // unconfirmed. Other same-origin tabs are told to clear theirs too.
    clearLocal();
    sessionProtocol.invalidate("signed-out");
    if (mounted.current) {
      setSignOutUnconfirmed(outcome === "unconfirmed");
      setSignOutError(failure);
    }
    return outcome;
  }, [clearLocal]);

  const value = useMemo(
    () => ({
      state,
      capabilities,
      authCapabilities,
      authCapabilitiesChecked,
      error,
      retry,
      expire,
      signOut,
      signOutUnconfirmed,
      signOutError,
    }),
    [
      state,
      capabilities,
      authCapabilities,
      authCapabilitiesChecked,
      error,
      retry,
      expire,
      signOut,
      signOutUnconfirmed,
      signOutError,
    ],
  );

  return <SessionContext.Provider value={value}>{children}</SessionContext.Provider>;
}

export function useOptionalSession(): SessionContextValue | null {
  return useContext(SessionContext);
}

export function useSession(): SessionContextValue {
  const context = useContext(SessionContext);
  if (!context) throw new Error("useSession must be used inside SessionProvider");
  return context;
}
