import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { renderWithProviders } from "../../test/render";
import { ArtistMergeDialog } from "./ArtistMergeDialog";
import type {
  ArtistDetail,
  ArtistMergePreview,
  ArtistMergeReport,
} from "../../api/types";

const sourceArtist = {
  id: "11111111-1111-4111-8111-111111111111",
  name: "Api Artist",
  kind: "group",
  revision: 1,
  aliases: [],
  releases: { items: [], nextCursor: null },
  releaseCount: 2,
  trackCreditCount: 12,
} as unknown as ArtistDetail;

const sourceRelease = "22222222-2222-4222-8222-222222222222";
const targetRelease = "33333333-3333-4333-8333-333333333333";
const targetArtist = {
  id: "44444444-4444-4444-8444-444444444444",
  name: "Target Artist",
  kind: "group",
};

const preview: ArtistMergePreview = {
  source: {
    id: sourceArtist.id,
    name: "Api Artist",
    kind: "group",
    releaseCount: 1,
    trackCreditCount: 12,
  },
  target: {
    id: targetArtist.id,
    name: "Target Artist",
    kind: "group",
    releaseCount: 1,
    trackCreditCount: 8,
  },
  sourceReleases: [
    {
      id: sourceRelease,
      title: "Api Album",
      year: 2024,
      releaseKind: "real",
      classification: "studio",
      trackCount: 9,
    },
  ],
  targetReleases: [
    {
      id: targetRelease,
      title: "Target Album",
      year: 2024,
      releaseKind: "real",
      classification: "studio",
      trackCount: 9,
    },
  ],
  suggestions: [{ sourceReleaseId: sourceRelease, targetReleaseId: targetRelease }],
};

const report: ArtistMergeReport = {
  id: "55555555-5555-4555-8555-555555555555",
  sourceArtistId: sourceArtist.id,
  sourceArtistName: "Api Artist",
  targetArtistId: targetArtist.id,
  targetArtistName: "Target Artist",
  actor: "Library administrator",
  reason: "Duplicate identity",
  mergedAtMillis: Date.now(),
  counts: {
    releasesMerged: 1,
    releasesMoved: 0,
    tracksMoved: 0,
    tracksMerged: 9,
    tracksAppended: 0,
    tracksDeduplicated: 0,
    releaseCreditsMoved: 0,
    trackCreditsRewritten: 9,
    aliasesMoved: 1,
    externalIdsMoved: 0,
    favoritesMoved: 0,
    ratingsMoved: 0,
    dislikesMoved: 0,
    pinsMoved: 0,
    relationshipsMoved: 0,
    relationshipsDeduplicated: 0,
    artworkMoved: 1,
    sharesMoved: 0,
    fieldLocksMoved: 0,
    playlistConcertsMoved: 0,
    userStateReferencesMoved: 0,
  },
  releaseMappings: [
    {
      sourceReleaseId: sourceRelease,
      sourceTitle: "Api Album",
      targetReleaseId: targetRelease,
      targetTitle: "Target Album",
      mode: "merge",
      tracksMoved: 0,
      tracksMerged: 9,
      tracksAppended: 0,
      tracksDeduplicated: 0,
    },
  ],
};

const searchCatalogPage = vi.fn();
const previewArtistMerge = vi.fn();
const mergeArtist = vi.fn();

vi.mock("../../api/endpoints", () => ({
  searchCatalogPage: (...args: unknown[]) => searchCatalogPage(...args),
  previewArtistMerge: (...args: unknown[]) => previewArtistMerge(...args),
  mergeArtist: (...args: unknown[]) => mergeArtist(...args),
}));

beforeEach(() => {
  searchCatalogPage.mockResolvedValue({
    artists: [targetArtist],
    releases: [],
    tracks: [],
    nextCursors: {},
  });
  previewArtistMerge.mockResolvedValue(preview);
  mergeArtist.mockResolvedValue(report);
});

afterEach(() => {
  vi.clearAllMocks();
});

describe("artist merge dialog", () => {
  it("suggests the title/year pairing and sends the explicit mapping", async () => {
    const onMerged = vi.fn();
    renderWithProviders(
      <ArtistMergeDialog
        opened
        source={sourceArtist}
        onClose={() => undefined}
        onMerged={onMerged}
      />,
    );
    const user = userEvent.setup();
    await user.type(screen.getByLabelText("Target Artist"), "Target");
    await user.click(await screen.findByRole("button", { name: "Select" }));
    await screen.findByText(/Suggested by title and year/);
    await user.type(
      screen.getByLabelText(/Reason/),
      "Duplicate Artist identity confirmed",
    );
    await user.type(
      screen.getByLabelText(/Type MERGE/),
      `MERGE ${sourceArtist.id.slice(0, 8)}`,
    );
    await user.click(screen.getByRole("button", { name: "Merge Artist" }));
    await waitFor(() => {
      expect(mergeArtist).toHaveBeenCalledWith(sourceArtist.id, {
        targetArtistId: targetArtist.id,
        reason: "Duplicate Artist identity confirmed",
        mappings: [{ sourceReleaseId: sourceRelease, targetReleaseId: targetRelease }],
      });
    });
    expect(await screen.findByText(/Artist merge complete/)).toBeInTheDocument();
  });
});
