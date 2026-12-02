import { useContext } from "react";
import { CapabilitiesContext } from "./capabilities-context";
import type { CapabilitiesContextValue } from "./capabilities-context";

export function useCapabilities(): CapabilitiesContextValue {
  const context = useContext(CapabilitiesContext);
  if (!context) {
    throw new Error("useCapabilities must be used inside CapabilitiesProvider");
  }
  return context;
}
