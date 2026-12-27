import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { screen } from "@testing-library/react";
import { renderWithProviders } from "../../test/render";
import { OverviewPage } from "./OverviewPage";

const getHealth = vi.fn();
const getReportCatalog = vi.fn();
const getReportJobs = vi.fn();
const getReportStorage = vi.fn();
const getReportQuality = vi.fn();
const getReportIngestion = vi.fn();
const listJobs = vi.fn();
const listNotificationDeliveries = vi.fn();
const listProviderCircuits = vi.fn();

vi.mock("../../api/endpoints", async () => {
  const actual = await vi.importActual<Record<string, unknown>>("../../api/endpoints");
  return {
    ...actual,
    getHealth: (...args: unknown[]) => getHealth(...args),
    getReportCatalog: (...args: unknown[]) => getReportCatalog(...args),
    getReportJobs: (...args: unknown[]) => getReportJobs(...args),
    getReportStorage: (...args: unknown[]) => getReportStorage(...args),
    getReportQuality: (...args: unknown[]) => getReportQuality(...args),
    getReportIngestion: (...args: unknown[]) => getReportIngestion(...args),
    listJobs: (...args: unknown[]) => listJobs(...args),
    listNotificationDeliveries: (...args: unknown[]) =>
      listNotificationDeliveries(...args),
    listProviderCircuits: (...args: unknown[]) => listProviderCircuits(...args),
  };
});

vi.mock("../session/SessionProvider", () => ({
  useSession: () => ({
    state: "authenticated",
    capabilities: {
      apiVersion: "1.20.2",
      serverVersion: "1.20.2",
      authentication: ["cookie"],
      maxPageSize: 100,
      maxArtworkBytes: 52_428_800,
      rangeStreaming: true,
      streamValidator: "strong",
      playPolicyRevision: 1,
      playMinimumPlayedMs: 30000,
      playMinimumFractionBasisPoints: 5000,
    },
    authCapabilities: null,
    authCapabilitiesChecked: true,
    error: null,
    retry: vi.fn(),
    expire: vi.fn(),
    signOut: vi.fn(),
    signOutUnconfirmed: false,
    signOutError: null,
  }),
}));

vi.mock("../capabilities/CapabilitiesProvider", () => ({
  useCapabilities: () => ({
    probing: false,
    checkedAt: Date.now(),
    state: {
      admin_catalog: "granted",
      admin_jobs: "granted",
      admin_storage: "granted",
      admin_accounts: "granted",
      admin_providers: "granted",
      admin_reports: "granted",
    },
    check: () => "granted" as const,
    markGranted: vi.fn(),
    markDenied: vi.fn(),
    refresh: vi.fn(),
  }),
}));

beforeEach(() => {
  getHealth.mockResolvedValue({ status: "ok" });
  getReportCatalog.mockResolvedValue({
    artists: 1,
    releases: 2,
    tracks: 10,
    memberships: 10,
    byKind: { real: 2 },
  });
  getReportJobs.mockResolvedValue({
    byState: { running: 0, queued: 0, failed: 1 },
    byKind: {},
    oldestQueuedAtMs: null,
  });
  getReportStorage.mockResolvedValue({
    availableBytes: 1024,
    retiredLocationBytes: 0,
    assetsByLifecycle: { active: 10 },
  });
  getReportQuality.mockResolvedValue({
    counts: {},
    assessedTracks: 10,
    totalTracks: 10,
  });
  getReportIngestion.mockResolvedValue({ days: [] });
  listNotificationDeliveries.mockResolvedValue([]);
  listProviderCircuits.mockResolvedValue([]);
  listJobs.mockImplementation((_limit, _cursor, filters?: { state?: string }) => {
    if (filters?.state === "failed") {
      return Promise.resolve({
        items: [
          {
            id: "11111111-1111-4111-8111-111111111111",
            kind: "directory_ingest",
            state: "failed",
            failureSummary: "Cue sheet track count mismatch",
            completedAtMs: Date.UTC(2026, 11, 27, 10, 0),
            updatedAtMs: Date.UTC(2026, 11, 27, 10, 0),
          },
        ],
        nextCursor: null,
      });
    }
    return Promise.resolve({ items: [], nextCursor: null });
  });
});

afterEach(() => {
  vi.clearAllMocks();
});

describe("OverviewPage", () => {
  it("queries failed jobs and displays them under Current alerts", async () => {
    renderWithProviders(<OverviewPage />, { route: "/" });

    expect(await screen.findByText("Directory ingest job failed")).toBeInTheDocument();
    expect(screen.getByText("Cue sheet track count mismatch")).toBeInTheDocument();
    expect(listJobs).toHaveBeenCalledWith(
      6,
      null,
      { active: true },
      expect.any(AbortSignal),
    );
    expect(listJobs).toHaveBeenCalledWith(
      6,
      null,
      { state: "failed" },
      expect.any(AbortSignal),
    );
  });
});
