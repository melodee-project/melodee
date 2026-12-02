import { createContext } from "react";
import type { BrowserSession } from "../../api/schemas";

export type SessionStatus = "unknown" | "authenticated" | "anonymous";

export interface SessionState {
  status: SessionStatus;
  session: BrowserSession | null;
}

export interface SessionContextValue {
  state: SessionState;
  markAuthenticated: (session: BrowserSession) => void;
  markAnonymous: () => void;
  refresh: () => Promise<BrowserSession>;
  authorized: <T>(operation: () => Promise<T>) => Promise<T>;
  signOut: () => Promise<"signed_out" | "already_signed_out">;
}

export const SessionContext = createContext<SessionContextValue | null>(null);
