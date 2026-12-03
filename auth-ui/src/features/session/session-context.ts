import { createContext } from "react";
import type { ApiError } from "../../api/client";
import type { BrowserSession } from "../../api/schemas";

export type SessionStatus = "unknown" | "authenticated" | "anonymous";

export interface SessionState {
  status: SessionStatus;
  /**
   * Non-secret rotation metadata when this document learned it from its own
   * refresh. `null` after a principal-only session check or when another
   * same-origin tab performed the rotation.
   */
  session: BrowserSession | null;
}

export type SignOutOutcome = "revoked" | "already_signed_out" | "unconfirmed";

export interface SessionContextValue {
  state: SessionState;
  /** Failure of the session check itself (network/outage), never a grant. */
  checkError: ApiError | null;
  /**
   * Perform the one authenticated session check when the state is still
   * unknown. Account and device layouts call this before rendering.
   */
  ensureChecked: () => Promise<void>;
  /** Retry a failed session check; presentation returns to the pending state. */
  retryCheck: () => void;
  markAuthenticated: (session: BrowserSession | null) => void;
  markAnonymous: () => void;
  refresh: () => Promise<BrowserSession | null>;
  authorized: <T>(operation: () => Promise<T>) => Promise<T>;
  signOut: () => Promise<SignOutOutcome>;
  signOutUnconfirmed: boolean;
  signOutError: ApiError | null;
}

export const SessionContext = createContext<SessionContextValue | null>(null);
