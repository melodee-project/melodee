import { beforeEach, describe, expect, it, vi } from "vitest";
import { screen } from "@testing-library/react";
import { renderWithProviders } from "../../test/render";
import { CapabilitiesProvider } from "../capabilities/CapabilitiesProvider";
import {
  AdminAccessContext,
  type AdminAccessContextValue,
  type CapabilityMap,
} from "../access/access-context";
import { ProviderCircuitsPage } from "./ProviderCircuitsPage";
import type { ProviderCircuit } from "../../api/types";

const listProviderCircuits = vi.fn();
const resetProviderCircuit = vi.fn();

vi.mock("../../api/endpoints", () => ({
  listProviderCircuits: () => listProviderCircuits(),
  resetProviderCircuit: (host: string) => resetProviderCircuit(host),
}));

const circuits: ProviderCircuit[] = [
  {
    host: "provider.example.test",
    consecutiveFailures: 3,
    openedUntilMs: null,
  },
];

function access(capability: "granted" | "denied"): AdminAccessContextValue {
  const names = [
    "admin_jobs",
    "admin_catalog",
    "admin_storage",
    "admin_providers",
    "admin_reports",
    "admin_accounts",
  ] as const;
  const capabilities = Object.fromEntries(
    names.map((name) => [name, name === "admin_providers" ? capability : "denied"]),
  ) as CapabilityMap;
  return {
    state: "authorized",
    principal: null,
    capabilities,
    checkedAt: Date.now(),
    error: null,
    retry: () => undefined,
    markGranted: () => undefined,
    markDenied: () => undefined,
  };
}

function renderPage(capability: "granted" | "denied") {
  return renderWithProviders(
    <AdminAccessContext.Provider value={access(capability)}>
      <CapabilitiesProvider>
        <ProviderCircuitsPage />
      </CapabilitiesProvider>
    </AdminAccessContext.Provider>,
  );
}

describe("ProviderCircuitsPage capability", () => {
  beforeEach(() => {
    listProviderCircuits.mockReset().mockResolvedValue(circuits);
    resetProviderCircuit.mockReset();
  });

  it("requires admin_providers and does not claim the catalog capability", async () => {
    renderPage("granted");
    expect(
      await screen.findByText(/provider circuit operations require/i),
    ).toBeInTheDocument();
    expect(await screen.findByText("provider.example.test")).toBeInTheDocument();
    expect(screen.queryByText(/admin_catalog/i)).not.toBeInTheDocument();
  });

  it("shows the Access restricted state when admin_providers is denied", async () => {
    renderPage("denied");
    expect(await screen.findByText("Access restricted")).toBeInTheDocument();
    expect(screen.getAllByText("admin_providers").length).toBeGreaterThan(0);
  });
});
