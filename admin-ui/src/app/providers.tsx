import type { ReactNode } from "react";
import { AppearanceProvider } from "./AppearanceProvider";
import { ToastProvider } from "../design-system/Toast";
import { SessionProvider } from "../features/session/SessionProvider";
import { AdminAccessProvider } from "../features/access/AdminAccessProvider";
import { CapabilitiesProvider } from "../features/capabilities/CapabilitiesProvider";

/** Provider order matters: appearance wraps Mantine; session must exist before
 * the authorization boundary; capability-aware controls read that one result.
 * Toasts are available to every feature. */
export function AppProviders({ children }: { children: ReactNode }) {
  return (
    <AppearanceProvider>
      <ToastProvider>
        <SessionProvider>
          <AdminAccessProvider>
            <CapabilitiesProvider>{children}</CapabilitiesProvider>
          </AdminAccessProvider>
        </SessionProvider>
      </ToastProvider>
    </AppearanceProvider>
  );
}
