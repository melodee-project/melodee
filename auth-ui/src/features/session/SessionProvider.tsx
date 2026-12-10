import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import type { ReactNode } from "react";
import { flushSync } from "react-dom";
import {
  ApiError,
  isUnauthorized,
  postNoContent,
  refreshBrowserSession,
  setSessionRefreshListener,
} from "../../api/client";
import type { BrowserSession } from "../../api/schemas";
import { getAuthPrincipal } from "../../api/principal";
import { sessionProtocol } from "../../shared/session-protocol";
import { SessionContext } from "./session-context";
import type {
  SessionContextValue,
  SessionState,
  SignOutOutcome,
} from "./session-context";

const INITIAL: SessionState = { status: "unknown", session: null };
const ANONYMOUS: SessionState = { status: "anonymous", session: null };

function asApiError(error: unknown, code: string): ApiError {
  return error instanceof ApiError
    ? error
    : new ApiError({ kind: "network", status: 0, code, cause: error });
}

export function SessionProvider({ children }: { children: ReactNode }) {
  const [state, setState] = useState<SessionState>(INITIAL);
  const [checkError, setCheckError] = useState<ApiError | null>(null);
  const [signOutUnconfirmed, setSignOutUnconfirmed] = useState(false);
  const [signOutError, setSignOutError] = useState<ApiError | null>(null);
  const knownEpoch = useRef(sessionProtocol.invalidatedAt());
  const statusRef = useRef(state.status);
  const checkRef = useRef<Promise<void> | null>(null);
  const mounted = useRef(true);

  useEffect(() => {
    statusRef.current = state.status;
  }, [state.status]);

  useEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
    };
  }, []);

  const markAuthenticated = useCallback((session: BrowserSession | null) => {
    knownEpoch.current = sessionProtocol.invalidatedAt();
    setCheckError(null);
    setState({ status: "authenticated", session });
  }, []);

  const markAnonymous = useCallback(() => {
    setState(ANONYMOUS);
  }, []);

  /**
   * The single session check for account and device routes. It is one
   * authenticated request for the principal; it never reads account resources.
   */
  const ensureChecked = useCallback(async () => {
    if (statusRef.current !== "unknown") return;
    if (!checkRef.current) {
      checkRef.current = (async () => {
        try {
          const principal = await getAuthPrincipal();
          if (!mounted.current) return;
          if (principal.status !== "active") {
            setState(ANONYMOUS);
            return;
          }
          markAuthenticated(null);
        } catch (error) {
          if (!mounted.current) return;
          if (isUnauthorized(error)) {
            setState(ANONYMOUS);
            return;
          }
          setCheckError(asApiError(error, "session_check_failed"));
        } finally {
          checkRef.current = null;
        }
      })();
    }
    await checkRef.current;
  }, [markAuthenticated]);

  const retryCheck = useCallback(() => {
    setCheckError(null);
    setState(INITIAL);
  }, []);

  useEffect(() => {
    setSessionRefreshListener(markAuthenticated);
    return () => setSessionRefreshListener(null);
  }, [markAuthenticated]);

  const refresh = useCallback(async (): Promise<BrowserSession | null> => {
    const session = await refreshBrowserSession();
    if (session) {
      markAuthenticated(session);
      return session;
    }
    // Another same-origin tab already rotated the shared cookie; this document
    // has no new metadata, but it is authenticated if the session check says so.
    if (statusRef.current !== "authenticated") {
      await ensureChecked();
    }
    return null;
  }, [markAuthenticated, ensureChecked]);

  const authorized = useCallback(
    async <T,>(operation: () => Promise<T>): Promise<T> => {
      try {
        return await operation();
      } catch (error) {
        if (!isUnauthorized(error)) throw error;
        try {
          await refresh();
        } catch {
          if (mounted.current) {
            markAnonymous();
            sessionProtocol.invalidate("expired");
          }
          throw error;
        }
        return operation();
      }
    },
    [markAnonymous, refresh],
  );

  const signOut = useCallback(async (): Promise<SignOutOutcome> => {
    let outcome: SignOutOutcome;
    let failure: ApiError | null = null;
    try {
      await postNoContent("/api/v1/auth/logout");
      outcome = "revoked";
    } catch (error) {
      if (!isUnauthorized(error)) {
        outcome = "unconfirmed";
        failure = asApiError(error, "logout_unconfirmed");
      } else {
        // The access credential was at its rotation deadline. Refresh once
        // through the shared coordination protocol, then retry the logout.
        let refreshFailure: ApiError | null = null;
        try {
          await refreshBrowserSession();
        } catch (refreshError) {
          refreshFailure = asApiError(refreshError, "refresh_unavailable");
        }
        if (!refreshFailure) {
          try {
            await postNoContent("/api/v1/auth/logout");
            outcome = "revoked";
          } catch (retryError) {
            if (isUnauthorized(retryError)) {
              outcome = "already_signed_out";
            } else {
              outcome = "unconfirmed";
              failure = asApiError(retryError, "logout_unconfirmed");
            }
          }
        } else if (refreshFailure.status === 401) {
          // The refresh credential itself was rejected: no active session can
          // remain, so "already signed out" is truthful.
          outcome = "already_signed_out";
        } else {
          // Network failure or unavailable coordination: the server revocation
          // is unconfirmed and must not be reported as signed out.
          outcome = "unconfirmed";
          failure = refreshFailure;
        }
      }
    }
    markAnonymous();
    sessionProtocol.invalidate("signed-out");
    if (mounted.current) {
      setSignOutUnconfirmed(outcome === "unconfirmed");
      setSignOutError(failure);
    }
    return outcome;
  }, [markAnonymous]);

  // Another same-origin tab (Admin or Auth) signed out or was invalidated.
  useEffect(
    () =>
      sessionProtocol.subscribe((signal) => {
        if (signal.at <= knownEpoch.current) return;
        knownEpoch.current = signal.at;
        if (mounted.current) markAnonymous();
      }),
    [markAnonymous],
  );

  // A suspended or bfcache-restored tab revalidates before showing private
  // account content again.
  useEffect(() => {
    const invalidateIfChanged = () => {
      const epoch = sessionProtocol.invalidatedAt();
      if (epoch <= knownEpoch.current) return false;
      knownEpoch.current = epoch;
      flushSync(markAnonymous);
      return true;
    };
    const onPageShow = (event: PageTransitionEvent) => {
      if (!event.persisted) return;
      if (invalidateIfChanged()) return;
      flushSync(() => setState(INITIAL));
      void ensureChecked();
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
  }, [markAnonymous, ensureChecked]);

  // Refresh proactively shortly before the rotation deadline so an interactive
  // account page does not fail with 401. The absolute family expiry still ends
  // the session; a refresh never extends beyond it. A principal-only session
  // check carries no rotation metadata, so no timer is scheduled in that case.
  useEffect(() => {
    if (state.status !== "authenticated" || !state.session) return;
    const now = Date.now();
    const { rotateAtMillis, sessionExpiresAtMillis } = state.session;
    if (now >= sessionExpiresAtMillis) {
      const expired = window.setTimeout(() => markAnonymous(), 0);
      return () => window.clearTimeout(expired);
    }
    const refreshAt = Math.min(rotateAtMillis - 60_000, sessionExpiresAtMillis - 1_000);
    const delay = Math.min(Math.max(0, refreshAt - now), 2_147_000_000);
    const timer = window.setTimeout(() => {
      void refresh().catch((error: unknown) => {
        if (isUnauthorized(error)) {
          markAnonymous();
          sessionProtocol.invalidate("expired");
        }
      });
    }, delay);
    return () => window.clearTimeout(timer);
  }, [state, refresh, markAnonymous]);

  const value = useMemo<SessionContextValue>(
    () => ({
      state,
      checkError,
      ensureChecked,
      retryCheck,
      markAuthenticated,
      markAnonymous,
      refresh,
      authorized,
      signOut,
      signOutUnconfirmed,
      signOutError,
    }),
    [
      state,
      checkError,
      ensureChecked,
      retryCheck,
      markAuthenticated,
      markAnonymous,
      refresh,
      authorized,
      signOut,
      signOutUnconfirmed,
      signOutError,
    ],
  );

  return <SessionContext.Provider value={value}>{children}</SessionContext.Provider>;
}
