import { useCallback, useEffect, useMemo, useState } from "react";
import type { ReactNode } from "react";
import {
  isUnauthorized,
  postNoContent,
  refreshBrowserSession,
  setSessionRefreshListener,
  withSessionRetry,
} from "../../api/client";
import type { BrowserSession } from "../../api/schemas";
import { SessionContext } from "./session-context";
import type { SessionContextValue, SessionState } from "./session-context";

const INITIAL: SessionState = { status: "unknown", session: null };

export function SessionProvider({ children }: { children: ReactNode }) {
  const [state, setState] = useState<SessionState>(INITIAL);

  const markAuthenticated = useCallback((session: BrowserSession) => {
    setState({ status: "authenticated", session });
  }, []);

  const markAnonymous = useCallback(() => {
    setState({ status: "anonymous", session: null });
  }, []);

  useEffect(() => {
    setSessionRefreshListener(markAuthenticated);
    return () => setSessionRefreshListener(null);
  }, [markAuthenticated]);

  const refresh = useCallback(async () => {
    const session = await refreshBrowserSession();
    markAuthenticated(session);
    return session;
  }, [markAuthenticated]);

  const authorized = useCallback(
    async <T,>(operation: () => Promise<T>): Promise<T> => {
      try {
        return await operation();
      } catch (error) {
        if (!isUnauthorized(error)) throw error;
        try {
          await refresh();
        } catch {
          markAnonymous();
          throw error;
        }
        return operation();
      }
    },
    [markAnonymous, refresh],
  );

  const signOut = useCallback(async () => {
    try {
      await withSessionRetry(() => postNoContent("/api/v1/auth/logout"));
      markAnonymous();
      return "signed_out" as const;
    } catch (error) {
      if (!isUnauthorized(error)) throw error;
      // An already-invalid session is truthfully signed out.
      markAnonymous();
      return "already_signed_out" as const;
    }
  }, [markAnonymous]);

  // Refresh proactively shortly before the rotation deadline so an interactive
  // account page does not fail with 401. The absolute family expiry still ends
  // the session; a refresh never extends beyond it.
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
        if (isUnauthorized(error)) markAnonymous();
      });
    }, delay);
    return () => window.clearTimeout(timer);
  }, [state, refresh, markAnonymous]);

  const value = useMemo<SessionContextValue>(
    () => ({
      state,
      markAuthenticated,
      markAnonymous,
      refresh,
      authorized,
      signOut,
    }),
    [state, markAuthenticated, markAnonymous, refresh, authorized, signOut],
  );

  return <SessionContext.Provider value={value}>{children}</SessionContext.Provider>;
}
