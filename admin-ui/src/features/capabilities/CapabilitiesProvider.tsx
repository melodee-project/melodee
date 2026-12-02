import { createContext, useContext, useMemo, type ReactNode } from "react";
import type { AccountCapability } from "../../api/types";
import { useAdminAccess, type CapabilityState } from "../access/access-context";

export type { CapabilityState } from "../access/access-context";

type Check<T extends string> = Record<T, CapabilityState>;

type CapabilitiesContextValue = {
  probing: boolean;
  checkedAt: number | null;
  state: Check<AccountCapability>;
  check: (capability: AccountCapability) => CapabilityState;
  markGranted: (capability: AccountCapability) => void;
  markDenied: (capability: AccountCapability) => void;
  refresh: () => void;
};

const CapabilitiesContext = createContext<CapabilitiesContextValue | null>(null);

/**
 * Capability-aware controls for an already-authorized session. Authorization
 * itself is established once by `AdminAccessProvider` above the application
 * shell; this provider never starts probes of its own. A page's successful read
 * or `403` updates the same in-memory map.
 */
export function CapabilitiesProvider({ children }: { children: ReactNode }) {
  const access = useAdminAccess();

  const value = useMemo<CapabilitiesContextValue>(
    () => ({
      probing: access.state === "checking",
      checkedAt: access.checkedAt,
      state: access.capabilities,
      check: (capability: AccountCapability) =>
        access.capabilities[capability] ?? "unknown",
      markGranted: access.markGranted,
      markDenied: access.markDenied,
      refresh: access.retry,
    }),
    [access],
  );

  return (
    <CapabilitiesContext.Provider value={value}>
      {children}
    </CapabilitiesContext.Provider>
  );
}

export function useCapabilities(): CapabilitiesContextValue {
  const context = useContext(CapabilitiesContext);
  if (!context)
    throw new Error("useCapabilities must be used inside CapabilitiesProvider");
  return context;
}
