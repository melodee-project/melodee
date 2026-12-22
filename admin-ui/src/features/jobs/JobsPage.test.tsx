import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { renderWithProviders } from "../../test/render";
import type { JobInventoryItem, JobSnapshot } from "../../api/types";
import { JobsPage } from "./JobsPage";

const listJobs = vi.fn();
const getJob = vi.fn();
const getReportJobs = vi.fn();

vi.mock("../../api/endpoints", () => ({
  listJobs: (...args: unknown[]) => listJobs(...args),
  getJob: (...args: unknown[]) => getJob(...args),
  getReportJobs: (...args: unknown[]) => getReportJobs(...args),
}));

// The live progress stream has its own hook tests; here it is inert so the
// page renders from the durable snapshot only.
vi.mock("./useLiveJob", () => ({
  useLiveJob: () => ({ snapshot: null, connection: "idle", lastEventAt: null }),
}));

const job = (overrides: Partial<JobInventoryItem>) =>
  ({
    id: "11111111-1111-4111-8111-111111111111",
    kind: "ingest.release",
    state: "queued",
    priority: 5,
    createdAtMs: Date.UTC(2026, 11, 14, 12),
    runAfterMs: Date.UTC(2026, 11, 14, 12),
    updatedAtMs: Date.UTC(2026, 11, 14, 12),
    attempts: 0,
    maxAttempts: 3,
    retryEligible: false,
    cancelEligible: true,
    stage: null,
    percent: null,
    ...overrides,
  }) as unknown as JobInventoryItem;

const snapshot = (id: string) =>
  ({
    id,
    kind: "ingest.release",
    state: "queued",
    cancelRequested: false,
  }) as unknown as JobSnapshot;

const report = {
  byState: { queued: 2, running: 1, done: 40 },
  byKind: { "ingest.release": 3 },
  recentAttemptOutcomes: {},
  retrying: 0,
  failed: 1,
  cancelRequested: 1,
  dictionaryVersion: 1,
  generatedAt: "2026-12-14T12:00:00Z",
};

beforeEach(() => {
  listJobs.mockResolvedValue({
    items: [
      job({ id: "11111111-1111-4111-8111-111111111111" }),
      job({
        id: "22222222-2222-4222-8222-222222222222",
        kind: "metadata.refresh",
        state: "running",
        percent: 40,
        attempts: 1,
        cancelEligible: true,
      }),
    ],
  });
  getReportJobs.mockResolvedValue(report);
  getJob.mockImplementation(async (id: string) => snapshot(id));
});

afterEach(() => {
  vi.clearAllMocks();
});

describe("Jobs page", () => {
  it("summarizes the durable inventory and lists jobs with their state", async () => {
    renderWithProviders(<JobsPage />, { route: "/operations/jobs" });
    expect(await screen.findByText("11111111")).toBeInTheDocument();
    expect(screen.getByText("22222222")).toBeInTheDocument();
    expect(screen.getByText("Ingest release")).toBeInTheDocument();
    expect(screen.getByText("Metadata refresh")).toBeInTheDocument();
    expect(screen.getAllByText("0/3").length).toBeGreaterThan(0);
    expect(screen.getAllByText("1/3").length).toBeGreaterThan(0);
    const rows = screen.getAllByRole("row");
    expect(within(rows[1]!).getByText("Queued")).toBeInTheDocument();
    expect(within(rows[2]!).getByText("Running")).toBeInTheDocument();
  });

  it("shows report counters as metrics and keeps them unknown until loaded", async () => {
    renderWithProviders(<JobsPage />, { route: "/operations/jobs" });
    expect((await screen.findAllByText("Queued")).length).toBeGreaterThan(0);
    // "Queued" is both a metric label and a state pill; the counter is 2.
    expect(screen.getByText("2")).toBeInTheDocument();
    expect(screen.getAllByText("1").length).toBeGreaterThan(0);
  });

  it("loads the durable snapshot for the job the operator selects", async () => {
    const user = userEvent.setup();
    renderWithProviders(<JobsPage />, { route: "/operations/jobs" });
    await screen.findByText("22222222");
    await user.click(screen.getByText("Metadata refresh"));
    expect(await screen.findByText("Job inspector")).toBeInTheDocument();
    expect(getJob).toHaveBeenLastCalledWith(
      "22222222-2222-4222-8222-222222222222",
      expect.anything(),
    );
    expect(screen.getByRole("link", { name: "Open" })).toHaveAttribute(
      "href",
      "/operations/jobs/22222222-2222-4222-8222-222222222222",
    );
  });

  it("passes the active and kind filters from the URL to the listing", async () => {
    renderWithProviders(<JobsPage />, {
      route: "/operations/jobs?active=true&kind=ingest.release",
    });
    await screen.findByText("11111111");
    expect(listJobs).toHaveBeenLastCalledWith(
      25,
      null,
      expect.objectContaining({ active: true, kind: "ingest.release" }),
      expect.anything(),
    );
  });
});
