import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { screen } from "@testing-library/react";
import { renderWithProviders } from "../../test/render";
import { ReportMissingReleaseArtworkPage } from "./ReportMissingReleaseArtworkPage";
import type { ReportMissingReleaseArtwork } from "../../api/types";

const getReportMissingReleaseArtwork = vi.fn();
const fetchReportCsv = vi.fn();

vi.mock("../../api/endpoints", () => ({
  getReportMissingReleaseArtwork: (...args: unknown[]) =>
    getReportMissingReleaseArtwork(...args),
  fetchReportCsv: (...args: unknown[]) => fetchReportCsv(...args),
}));

const RELEASE_ID = "11111111-1111-4111-8111-111111111111";
const ARTIST_ID = "22222222-2222-4222-8222-222222222222";

function report(): ReportMissingReleaseArtwork {
  return {
    items: [
      {
        publicId: RELEASE_ID,
        title: "Low Light",
        artist: "Blue District",
        artistId: ARTIST_ID,
        year: 2024,
        releaseKind: "real",
        trackCount: 9,
        hasAdditionalArtwork: false,
      },
    ],
    count: 1,
  };
}

beforeEach(() => {
  getReportMissingReleaseArtwork.mockResolvedValue(report());
});

afterEach(() => {
  vi.clearAllMocks();
});

describe("missing release artwork report", () => {
  it("lists the release and links to its artwork owner page", async () => {
    renderWithProviders(<ReportMissingReleaseArtworkPage />, {
      route: "/reports/releases/missing-artwork",
    });

    expect(
      await screen.findByRole("heading", {
        level: 1,
        name: /reports · releases without artwork/i,
      }),
    ).toBeInTheDocument();
    const releaseLink = screen.getByRole("link", { name: "Low Light" });
    expect(releaseLink).toHaveAttribute(
      "href",
      `/library/artwork/release/${RELEASE_ID}`,
    );
    const artistLink = screen.getByRole("link", { name: "Blue District" });
    expect(artistLink).toHaveAttribute("href", `/library/artwork/artist/${ARTIST_ID}`);
    expect(screen.getByText("9")).toBeInTheDocument();
    expect(screen.getByText("None")).toBeInTheDocument();
    expect(
      screen.getByRole("table", {
        name: /releases without current primary artwork/i,
      }),
    ).toBeInTheDocument();
  });
});
