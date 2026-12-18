import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { renderWithProviders } from "../../test/render";
import { InboundPage } from "./InboundPage";
import type { InboundEntry, InboundReviewSummary } from "../../api/types";

const listStorageVolumes = vi.fn();
const browseInbound = vi.fn();
const browseInboundReviews = vi.fn();

let capabilityState: Record<string, string> = {};

vi.mock("../../api/endpoints", () => ({
  listStorageVolumes: (...args: unknown[]) => listStorageVolumes(...args),
  browseInbound: (...args: unknown[]) => browseInbound(...args),
  browseInboundReviews: (...args: unknown[]) => browseInboundReviews(...args),
}));

vi.mock("../capabilities/CapabilitiesProvider", () => ({
  useCapabilities: () => ({
    check: (capability: string) => capabilityState[capability] ?? "unknown",
  }),
}));

const entries: InboundEntry[] = [
  { name: "Release One", kind: "directory", size: null, modifiedAtMs: null },
  { name: "root.mp3", kind: "file", size: 123, modifiedAtMs: null },
];

const rootSummary: InboundReviewSummary = {
  volume: "11111111-1111-4111-8111-111111111111",
  path: "",
  kind: "directory",
  openReviewCount: 2,
  directOpenReviewCount: 0,
  reasonCounts: [
    {
      reasonCode: "source.incomplete",
      count: 2,
      missingFields: ["release_year", "track_number"],
    },
  ],
  entries: [
    {
      name: "Release One",
      kind: "directory",
      openReviewCount: 2,
      directOpenReviewCount: 1,
      reasonCounts: [
        {
          reasonCode: "source.incomplete",
          count: 2,
          missingFields: ["release_year", "track_number"],
        },
      ],
      ingestState: null,
    },
    {
      name: "root.mp3",
      kind: "file",
      openReviewCount: 0,
      directOpenReviewCount: 0,
      reasonCounts: [],
      ingestState: null,
    },
  ],
  reviews: [],
  reviewsTruncated: false,
  ingestState: null,
  latestScan: {
    dropDirectory: "complete",
    jobId: "22222222-2222-4222-8222-222222222222",
    state: "succeeded",
    failureClass: null,
    reasonCode: null,
    createdAtMs: 1_700_000_000_000,
    completedAtMs: 1_700_000_001_000,
    scannedAtMs: 1_700_000_001_000,
    candidates: 3,
    enqueued: 1,
    deferred: 1,
    skipped: 1,
    removed: 0,
    consumeFailed: 0,
    emptyDirsRemoved: 2,
    rootAudioFilesIgnored: 1,
    stableHandledSkipped: 2,
    ignoredSkipped: 0,
    ignoredRootFiles: 1,
    residueDirs: 0,
    excludedSkipped: 0,
  },
};

const dialogSummary: InboundReviewSummary = {
  ...rootSummary,
  path: "Release One",
  kind: "directory",
  entries: [],
  ingestState: {
    sourcePath: "Release One",
    signature: "a".repeat(64),
    seenSignature: "a".repeat(64),
    unchangedSinceLastAttempt: true,
    lastJobId: "33333333-3333-4333-8333-333333333333",
    lastJobState: "failed",
    failureClass: "permanent",
    reasonCode: "source.incomplete",
    lastScannedAtMs: 1_700_000_002_000,
    lastJobUpdatedAtMs: 1_700_000_003_000,
    sourceRevision: 1,
    ignored: false,
    ignoredAtMs: null,
    ignoredBy: null,
    ignoreReason: null,
    stableHandled: true,
  },
  reviews: [
    {
      id: "44444444-4444-4444-8444-444444444444",
      operationId: "55555555-5555-4555-8555-555555555555",
      generation: 1,
      subject: "Release One",
      sourcePath: "Release One",
      reasonCode: "source.incomplete",
      missingFields: ["release_year", "track_number"],
      state: "open",
      createdAtMs: 1_700_000_000_000,
    },
  ],
};

beforeEach(() => {
  capabilityState = { admin_storage: "granted", admin_catalog: "granted" };
  listStorageVolumes.mockResolvedValue([
    {
      id: "11111111-1111-4111-8111-111111111111",
      name: "Library",
      status: "active",
    },
  ]);
  browseInbound.mockResolvedValue(entries);
  browseInboundReviews.mockImplementation(async (_volume: string, path: string) =>
    path === "Release One" ? dialogSummary : rootSummary,
  );
});

afterEach(() => {
  vi.clearAllMocks();
});

describe("Inbound review diagnostics", () => {
  it("shows row badges, summaries and a read-only diagnostics dialog", async () => {
    const user = userEvent.setup();
    renderWithProviders(<InboundPage />, { route: "/ingest/inbound" });

    const badge = await screen.findByRole("button", {
      name: /view open reviews for release one/i,
    });
    expect(within(badge).getByText("2 open")).toBeInTheDocument();
    expect(
      screen.getByText(/2 open review case\(s\) in this directory/i),
    ).toBeInTheDocument();
    expect(screen.getByText(/missing release_year, track_number/i)).toBeInTheDocument();

    await user.click(badge);
    const dialog = await screen.findByRole("dialog");
    expect(within(dialog).getAllByText(/source\.incomplete/i).length).toBeGreaterThan(
      0,
    );
    expect(
      within(dialog).getAllByText(/required release or track metadata/i).length,
    ).toBeGreaterThan(0);
    expect(
      within(dialog).getAllByText(/release_year, track_number/i).length,
    ).toBeGreaterThan(0);
    expect(within(dialog).getByRole("link", { name: "Open review" })).toHaveAttribute(
      "href",
      "/corrections/reviews/44444444-4444-4444-8444-444444444444",
    );
    expect(within(dialog).getByText(/Latest ingest state/i)).toBeInTheDocument();
    expect(within(dialog).getAllByText(/source\.incomplete/i).length).toBeGreaterThan(
      0,
    );
    expect(
      within(dialog).getByText(/Loose files in the drop root/i),
    ).toBeInTheDocument();
    expect(within(dialog).getByText(/1 loose audio file\(s\)/i)).toBeInTheDocument();
    expect(within(dialog).queryByRole("button", { name: /resolve/i })).toBeNull();
    expect(within(dialog).queryByRole("button", { name: /reject/i })).toBeNull();
    await waitFor(() =>
      expect(browseInboundReviews).toHaveBeenCalledWith(
        "11111111-1111-4111-8111-111111111111",
        "Release One",
        200,
        100,
        expect.anything(),
      ),
    );
  });

  it("hides review diagnostics when admin_catalog is denied", async () => {
    capabilityState = { admin_storage: "granted", admin_catalog: "denied" };
    renderWithProviders(<InboundPage />, { route: "/ingest/inbound" });

    expect(await screen.findByText("Release One")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /view open reviews/i })).toBeNull();
    expect(screen.getByText("Requires admin_catalog")).toBeInTheDocument();
    expect(browseInboundReviews).not.toHaveBeenCalled();
  });
});
