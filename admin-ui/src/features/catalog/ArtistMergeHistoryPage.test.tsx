import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { renderWithProviders } from "../../test/render";
import { ArtistMergeHistoryPage } from "./ArtistMergeHistoryPage";
import type { ArtistMergeReport, ArtistMergeReportMeta } from "../../api/types";

const meta: ArtistMergeReportMeta = {
  id: "11111111-1111-4111-8111-111111111111",
  sourceArtistId: "22222222-2222-4222-8222-222222222222",
  sourceArtistName: "Api Artist",
  targetArtistId: "33333333-3333-4333-8333-333333333333",
  targetArtistName: "Target Artist",
  actor: "Library administrator",
  reason: "Duplicate identity",
  mergedAtMillis: Date.UTC(2026, 11, 12, 21),
  counts: {
    releasesMerged: 1,
    releasesMoved: 1,
    tracksMoved: 0,
    tracksMerged: 9,
    tracksAppended: 4,
    tracksDeduplicated: 0,
    releaseCreditsMoved: 1,
    trackCreditsRewritten: 12,
    aliasesMoved: 2,
    externalIdsMoved: 1,
    favoritesMoved: 3,
    ratingsMoved: 2,
    dislikesMoved: 1,
    pinsMoved: 1,
    relationshipsMoved: 2,
    relationshipsDeduplicated: 1,
    artworkMoved: 2,
    sharesMoved: 0,
    fieldLocksMoved: 1,
    playlistConcertsMoved: 0,
    userStateReferencesMoved: 4,
  },
};

const report: ArtistMergeReport = {
  ...meta,
  releaseMappings: [
    {
      sourceReleaseId: "44444444-4444-4444-8444-444444444444",
      sourceTitle: "Api Album",
      targetReleaseId: "55555555-5555-4555-8555-555555555555",
      targetTitle: "Target Album",
      mode: "merge",
      tracksMoved: 0,
      tracksMerged: 9,
      tracksAppended: 0,
      tracksDeduplicated: 0,
    },
  ],
};

const listArtistMerges = vi.fn();
const getArtistMerge = vi.fn();

vi.mock("../../api/endpoints", () => ({
  listArtistMerges: (...args: unknown[]) => listArtistMerges(...args),
  getArtistMerge: (...args: unknown[]) => getArtistMerge(...args),
}));

beforeEach(() => {
  listArtistMerges.mockResolvedValue({ items: [meta] });
  getArtistMerge.mockResolvedValue(report);
});

afterEach(() => {
  vi.clearAllMocks();
});

describe("artist merge history", () => {
  it("opens the saved Release mapping for a selected merge", async () => {
    renderWithProviders(<ArtistMergeHistoryPage />, {
      route: "/library/artist-merges",
    });
    const user = userEvent.setup();
    const row = await screen.findByText(/Api Artist → Target Artist/);
    await user.click(row);
    expect(await screen.findByText("Saved Release mapping")).toBeInTheDocument();
    expect(screen.getByText("Api Album")).toBeInTheDocument();
    expect(screen.getByText("Target Album")).toBeInTheDocument();
    expect(getArtistMerge).toHaveBeenCalledWith(meta.id, expect.anything());
  });
});
