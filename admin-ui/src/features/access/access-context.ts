import { createContext, useContext } from "react";
import type { AccountCapability } from "../../api/types";
import type { ApiError } from "../../api/errors";

export type AdminAccessState =
  "checking" | "authorized" | "unauthorized" | "unavailable" | "anonymous";

export type CapabilityState = "granted" | "denied" | "unknown";
export type CapabilityMap = Record<AccountCapability, CapabilityState>;

export type AdminAccessContextValue = {
  state: AdminAccessState;
  capabilities: CapabilityMap;
  checkedAt: number | null;
  error: ApiError | null;
  retry: () => void;
  markGranted: (capability: AccountCapability) => void;
  markDenied: (capability: AccountCapability) => void;
};

export const AdminAccessContext = createContext<AdminAccessContextValue | null>(null);

export function useAdminAccess(): AdminAccessContextValue {
  const context = useContext(AdminAccessContext);
  if (!context) {
    throw new Error("useAdminAccess must be used inside AdminAccessProvider");
  }
  return context;
}
