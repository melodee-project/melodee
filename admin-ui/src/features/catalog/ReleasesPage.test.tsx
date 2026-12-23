import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { renderWithProviders } from "../../test/render";
import type { Release } from "../../api/types";
import { formatDateTime } from "../../shared/format";
import { ReleasesPage } from "./ReleasesPage";

const listReleases = vi.fn();
const getReportCatalog = vi.fn();
const getRelease = vi.fn();

vi.mock("../../api/endpoints", () => ({
  listReleases: (...args: unknown[]) => listReleases(...args),
  getReportCatalog: (...args: unknown[]) => getReportCatalog(...args),
  getRelease: (...args: unknown[]) => getRelease(...args),
  ownerArtworkUrl: (kind: string, id: string) => `/api/v1/artworks/${kind}/${id}`,
}));

function release(
  id: string,
  title: string,
  createdAtMillis: number,
  updatedAtMillis: number,
): Release {
  return {
    id,
    title,
    kind: "real",
    classification: "studio",
    originalYear: 2020,
    revision: 1,
    hasPrimaryArtwork: true,
    mainArtist: { id: "artist-1", name: "Artist One" },
    createdAtMillis,
    updatedAtMillis,
  } as Release;
}

const catalog = { releases: 2, memberships: 3, tracks: 4 };

beforeEach(() => {
  listReleases.mockResolvedValue({
    items: [
      release("release-2", "Most Recent", 1_700_000_000_000, 1_700_200_000_000),
      release("release-1", "Older", 1_600_000_000_000, 1_700_000_000_000),
    ],
  });
  getReportCatalog.mockResolvedValue(catalog);
});

afterEach(() => {
  vi.clearAllMocks();
});

describe("Releases page", () => {
  it("requests most recently updated first and shows Created and Updated dates", async () => {
    renderWithProviders(<ReleasesPage />, { route: "/library/releases" });

    expect(
      await screen.findByRole("link", { name: "Most Recent" }),
    ).toBeInTheDocument();
    expect(listReleases).toHaveBeenCalledWith(
      25,
      null,
      expect.anything(),
      "updated",
      "desc",
    );

    const table = screen.getByRole("table", { name: /^Releases on this page/ });
    expect(
      within(table).getByRole("columnheader", { name: "Created" }),
    ).toBeInTheDocument();
    expect(
      within(table).getByRole("columnheader", { name: "Updated" }),
    ).toBeInTheDocument();
    expect(
      within(table).getAllByText(formatDateTime(1_700_200_000_000)).length,
    ).toBeGreaterThan(0);
    expect(
      within(table).getAllByText(formatDateTime(1_700_000_000_000)).length,
    ).toBeGreaterThan(0);
  });

  it("sends selected sort and direction to the server", async () => {
    const user = userEvent.setup();
    renderWithProviders(<ReleasesPage />, {
      route: "/library/releases?sort=originalYear&direction=asc",
    });
    expect(
      await screen.findByRole("link", { name: "Most Recent" }),
    ).toBeInTheDocument();
    expect(listReleases).toHaveBeenLastCalledWith(
      25,
      null,
      expect.anything(),
      "originalYear",
      "asc",
    );

    await user.selectOptions(screen.getByLabelText("Sort Releases"), "mainArtist");
    await waitFor(() =>
      expect(listReleases).toHaveBeenLastCalledWith(
        25,
        null,
        expect.anything(),
        "mainArtist",
        "asc",
      ),
    );

    await user.selectOptions(
      screen.getByLabelText("Sort direction for Releases"),
      "desc",
    );
    await waitFor(() =>
      expect(listReleases).toHaveBeenLastCalledWith(
        25,
        null,
        expect.anything(),
        "mainArtist",
        "desc",
      ),
    );
  });
});
