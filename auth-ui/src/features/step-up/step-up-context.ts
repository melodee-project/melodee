import { createContext } from "react";

export type StepUpOutcome = "stepped_up" | "redirected" | "cancelled";

export interface StepUpContextValue {
  /**
   * Ask for a recent-authentication step-up. Resolves `stepped_up` when the
   * current browser session is fresh again, `redirected` when the caller is
   * navigating to an explicit email re-authentication, and `cancelled` when the
   * user declined.
   */
  promptStepUp: (continuationPath: string) => Promise<StepUpOutcome>;
}

export const StepUpContext = createContext<StepUpContextValue | null>(null);
