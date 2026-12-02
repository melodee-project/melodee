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
import { getAuthCapabilities, getCapabilities, logout } from "../../api/endpoints";
import type { AuthCapabilities, Capabilities } from "../../api/types";
import { ApiError, isUnauthorized } from "../../api/errors";
import { onSessionExpired } from "../../shared/session-events";

export type SessionState = "checking" | "authenticated" | "anonymous" | "unavailable";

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
  signOut: () => Promise<void>;
};

const SessionContext = createContext<SessionContextValue | null>(null);

/**
 * Establishes the same-origin cookie session by making one authenticated read.
 * The API owns the cookie and CSRF boundary; this provider never sees or stores a
 * bearer token. A confirmed 401 (after the transport's single bounded refresh)
 * means the operator must use the Melodee Auth UI.
 */
export function SessionProvider({ children }: { children: ReactNode }) {
  const [state, setState] = useState<SessionState>("checking");
  const [capabilities, setCapabilities] = useState<Capabilities | null>(null);
  const [authCapabilities, setAuthCapabilities] = useState<AuthCapabilities | null>(
    null,
  );
  const [authCapabilitiesChecked, setAuthCapabilitiesChecked] = useState(false);
  const [error, setError] = useState<ApiError | null>(null);
  const [attempt, setAttempt] = useState(0);
  const mounted = useRef(true);

  useEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
    };
  }, []);

  useEffect(() => {
    const controller = new AbortController();
    setState("checking");
    setError(null);
    setAuthCapabilitiesChecked(false);

    // Public discovery: used only to choose the correct entry (installation
    // bootstrap versus sign-in). It is not member data.
    getAuthCapabilities(controller.signal)
      .then((auth) => {
        if (mounted.current) setAuthCapabilities(auth);
      })
      .catch(() => {
        if (mounted.current) setAuthCapabilities(null);
      })
      .finally(() => {
        if (mounted.current) setAuthCapabilitiesChecked(true);
      });

    getCapabilities(controller.signal)
      .then((value) => {
        if (!mounted.current) return;
        setCapabilities(value);
        setState("authenticated");
      })
      .catch((caught: unknown) => {
        if (!mounted.current || controller.signal.aborted) return;
        if (isUnauthorized(caught)) {
          setCapabilities(null);
          setState("anonymous");
          return;
        }
        const apiError =
          caught instanceof ApiError
            ? caught
            : new ApiError({
                kind: "network",
                status: 0,
                code: "session_check_failed",
              });
        setError(apiError);
        setState("unavailable");
      });

    return () => controller.abort();
  }, [attempt]);

  const expire = useCallback(() => {
    setState("anonymous");
    setCapabilities(null);
  }, []);

  useEffect(() => onSessionExpired(expire), [expire]);

  const retry = useCallback(() => setAttempt((value) => value + 1), []);

  const signOut = useCallback(async () => {
    try {
      await logout();
    } catch {
      // The local session state is cleared regardless; the cookie is HttpOnly and
      // the Auth UI remains the authority if the logout call failed.
    } finally {
      expire();
    }
  }, [expire]);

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
    ],
  );

  return <SessionContext.Provider value={value}>{children}</SessionContext.Provider>;
}

export function useSession(): SessionContextValue {
  const context = useContext(SessionContext);
  if (!context) throw new Error("useSession must be used inside SessionProvider");
  return context;
}
