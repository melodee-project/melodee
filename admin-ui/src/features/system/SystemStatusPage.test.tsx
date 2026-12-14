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
  getHealth.mockResolvedValue({ status: "ok" });
  getMetrics.mockResolvedValue("melodee_up 1\n");
  getReadiness.mockResolvedValue({
    status: "ready",
    checks: { storage: "ready", database: "ready" },
  });
  getServedOpenApi.mockResolvedValue(served);
});

afterEach(() => {
  vi.clearAllMocks();
});

describe("System Status page", () => {
  it("reports readiness, liveness, capabilities and the contract comparison", async () => {
    renderWithProviders(<SystemStatusPage />, { route: "/status" });
    expect(await screen.findByText("melodee_up 1")).toBeInTheDocument();
    expect(screen.getAllByText("ready").length).toBeGreaterThan(0);
    expect(screen.getByText("Healthy")).toBeInTheDocument();
    expect(screen.getAllByText("Enabled").length).toBeGreaterThanOrEqual(2);
    expect(screen.getAllByText("Disabled").length).toBeGreaterThanOrEqual(2);
    expect(screen.getByText("complete")).toBeInTheDocument();
    // The served document is hashed and compared with the vendored contract.
    expect(
      await screen.findByText("Admin UI and API contract match", undefined, {
        timeout: 4000,
      }),
    ).toBeInTheDocument();
    expect(screen.getAllByText("1.11.0").length).toBeGreaterThanOrEqual(2);
    expect(screen.getByText("Melodee Native API")).toBeInTheDocument();
    expect(screen.getAllByText("3").length).toBeGreaterThan(0);
  });

  it("flags a served contract whose hash differs from the vendored copy", async () => {
    vi.stubGlobal("__CONTRACT_SHA256__", "b".repeat(64));
    renderWithProviders(<SystemStatusPage />, { route: "/status" });
    expect(
      await screen.findByText("Contract mismatch", undefined, { timeout: 4000 }),
    ).toBeInTheDocument();
  });

  it("warns when storage is not ready and offers a refresh that re-reads", async () => {
    const user = userEvent.setup();
    getReadiness.mockResolvedValue({
      status: "degraded",
      checks: { storage: "missing", database: "ready" },
    });
    renderWithProviders(<SystemStatusPage />, { route: "/status" });
    expect(await screen.findByText("Storage is not ready")).toBeInTheDocument();
    getReadiness.mockResolvedValue({
      status: "ready",
      checks: { storage: "ready", database: "ready" },
    });
    await user.click(screen.getAllByRole("button", { name: "Refresh" })[0]!);
    await screen
      .findByText("Storage is not ready", undefined, { timeout: 4000 })
      .catch(() => undefined);
    expect(getReadiness.mock.calls.length).toBeGreaterThanOrEqual(2);
  });
});
