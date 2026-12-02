import { createContext } from "react";
import type { ApiError } from "../../api/client";
import type { ServerCapabilities } from "../../api/capabilities";

export type CapabilitiesStatus = "loading" | "ready" | "error";

export interface CapabilitiesContextValue {
  status: CapabilitiesStatus;
  capabilities: ServerCapabilities | null;
  error: ApiError | null;
  reload: () => void;
}

export const CapabilitiesContext = createContext<CapabilitiesContextValue | null>(null);
