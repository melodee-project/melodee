import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { renderWithProviders } from "../../test/render";
import { SystemStatusPage } from "./SystemStatusPage";

const getHealth = vi.fn();
const getMetrics = vi.fn();
const getReadiness = vi.fn();
const getServedOpenApi = vi.fn();

vi.mock("../../api/endpoints", () => ({
  getHealth: (...args: unknown[]) => getHealth(...args),
  getMetrics: (...args: unknown[]) => getMetrics(...args),
  getReadiness: (...args: unknown[]) => getReadiness(...args),
  getServedOpenApi: (...args: unknown[]) => getServedOpenApi(...args),
}));

vi.mock("../../features/session/SessionProvider", () => ({
  useSession: () => ({
    capabilities: {
      apiVersion: "1.0",
      serverVersion: "1.20.2",
      authentication: ["cookie", "bearer"],
      maxPageSize: 100,
      maxArtworkBytes: 5_242_880,
      rangeStreaming: true,
      streamValidator: "hmac-sha256",
      playPolicyRevision: 2,
      playMinimumPlayedMs: 30_000,
      playMinimumFractionBasisPoints: 5000,
    },
    authCapabilities: {
      magicLink: { enabled: true },
      recovery: { enabled: true },
      passkey: { enabled: false },
      google: { enabled: false },
      browserSessions: true,
      bootstrap: "complete",
    },
  }),
}));

// The build injects the vendored contract identity (vite.config.ts define).
// The test pins it so the contract-consistency panel's comparison is real.
vi.stubGlobal("__CONTRACT_VERSION__", "1.11.0");

async function sha256(text: string): Promise<string> {
  const bytes = await crypto.subtle.digest("SHA-256", new TextEncoder().encode(text));
  return Array.from(new Uint8Array(bytes), (byte) =>
    byte.toString(16).padStart(2, "0"),
  ).join("");
}

const served = JSON.stringify({
  info: { version: "1.11.0", title: "Melodee Native API" },
  paths: { "/api/v1/a": {}, "/api/v1/b": {}, "/api/v1/c": {} },
});

beforeEach(async () => {
  // The vendored identity is the real digest of the served text, so the
  // consistency panel's own comparison is what proves the hash.
  vi.stubGlobal("__CONTRACT_SHA256__", await sha256(served));
  getHealth.mockResolvedValue({
    status: "ok",
    service: "melodee-api",
    version: "1.20.2",
  });
  getMetrics.mockResolvedValue("melodee_up 1\n");
  getReadiness.mockResolvedValue({
    status: "ready",
    checks: { storage: "ok", database: "ok" },
  });
  getServedOpenApi.mockResolvedValue(served);
});

afterEach(() => {
  vi.clearAllMocks();
});

describe("System Status page", () => {
  it("shows semantic cards, deployment versions, auth pills, and collapsed diagnostics when healthy", async () => {
    const user = userEvent.setup();
    renderWithProviders(<SystemStatusPage />, { route: "/status" });

    expect(await screen.findByText("Ready")).toBeInTheDocument();
    expect(screen.getAllByText("Ok").length).toBeGreaterThanOrEqual(3);
    expect(
      await screen.findByText("Admin UI and API contract match", undefined, {
        timeout: 4000,
      }),
    ).toBeInTheDocument();
    expect(screen.getAllByText("Matched").length).toBeGreaterThanOrEqual(2);

    // Deployment & versions + Authentication methods
    expect(screen.getByText("Deployment & versions")).toBeInTheDocument();
    expect(screen.getAllByText("melodee-api").length).toBeGreaterThanOrEqual(2);
    expect(screen.getByText("1.20.2")).toBeInTheDocument();
    expect(screen.getAllByText("Enabled").length).toBe(3);
    expect(screen.getAllByText("Disabled").length).toBe(2);
    expect(screen.getByText("Complete")).toBeInTheDocument();

    // Unhealthy notices and retired boilerplate are absent when healthy
    expect(screen.queryByText("Storage is not ready")).not.toBeInTheDocument();
    expect(screen.queryByText("Database is not ready")).not.toBeInTheDocument();
    expect(screen.queryByText("Contract mismatch")).not.toBeInTheDocument();
    expect(screen.queryByText("No restart or update controls")).not.toBeInTheDocument();

    // Diagnostics disclosures start collapsed when healthy
    const contractSummary = screen.getByText("Contract details");
    const capabilitiesSummary = screen.getByText("API capabilities");
    const metricsSummary = screen.getByText("Raw metrics");
    const contractDisclosure = contractSummary.closest("details");
    const capabilitiesDisclosure = capabilitiesSummary.closest("details");
    const metricsDisclosure = metricsSummary.closest("details");
    expect(contractDisclosure).not.toHaveAttribute("open");
    expect(capabilitiesDisclosure).not.toHaveAttribute("open");
    expect(metricsDisclosure).not.toHaveAttribute("open");

    // Expanding disclosures reveals detailed diagnostics
    await user.click(contractSummary);
    expect(contractDisclosure).toHaveAttribute("open");
    expect(screen.getByText("Melodee Native API")).toBeInTheDocument();
    expect(screen.getByText("3")).toBeInTheDocument();

    await user.click(capabilitiesSummary);
    expect(capabilitiesDisclosure).toHaveAttribute("open");
    expect(screen.getByText("hmac-sha256")).toBeInTheDocument();

    await user.click(metricsSummary);
    expect(metricsDisclosure).toHaveAttribute("open");
    expect(await screen.findByText("melodee_up 1")).toBeInTheDocument();
  });

  it("alerts and auto-expands Contract details when the served contract hash mismatches", async () => {
    vi.stubGlobal("__CONTRACT_SHA256__", "b".repeat(64));
    renderWithProviders(<SystemStatusPage />, { route: "/status" });

    expect(
      await screen.findAllByText("Contract mismatch", undefined, { timeout: 4000 }),
    ).not.toHaveLength(0);
    const contractDisclosure = screen.getByText("Contract details").closest("details");
    expect(contractDisclosure).toHaveAttribute("open");
  });

  it("alerts when storage is missing and reloads on Refresh", async () => {
    const user = userEvent.setup();
    getReadiness.mockResolvedValue({
      status: "degraded",
      checks: { storage: "missing", database: "ok" },
    });
    renderWithProviders(<SystemStatusPage />, { route: "/status" });

    expect(await screen.findByText("Storage is not ready")).toBeInTheDocument();
    getReadiness.mockResolvedValue({
      status: "ready",
      checks: { storage: "ok", database: "ok" },
    });
    await user.click(screen.getAllByRole("button", { name: "Refresh" })[0]!);
    await screen
      .findByText("Storage is not ready", undefined, { timeout: 4000 })
      .catch(() => undefined);
    expect(getReadiness.mock.calls.length).toBeGreaterThanOrEqual(2);
  });
});
