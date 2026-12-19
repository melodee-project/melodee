import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { renderWithProviders } from "../../test/render";
import type { Artist } from "../../api/types";
import { formatDateTime } from "../../shared/format";
import { ArtistsPage } from "./ArtistsPage";

const listArtists = vi.fn();
const getReportCatalog = vi.fn();

vi.mock("../../api/endpoints", () => ({
  listArtists: (...args: unknown[]) => listArtists(...args),
  getReportCatalog: (...args: unknown[]) => getReportCatalog(...args),
  ownerArtworkUrl: (kind: string, id: string) => `/api/v1/artworks/${kind}/${id}`,
}));

function artist(id: string, name: string, createdAtMillis: number): Artist {
  return { id, name, createdAtMillis, updatedAtMillis: createdAtMillis } as Artist;
}

const catalog = { artists: 2, systemArtists: 1, releases: 2 };

beforeEach(() => {
  listArtists.mockResolvedValue({
    items: [
      artist("artist-2", "Newest Artist", 1_700_200_000_000),
      artist("artist-1", "Older Artist", 1_600_000_000_000),
    ],
  });
  getReportCatalog.mockResolvedValue(catalog);
});

afterEach(() => {
  vi.clearAllMocks();
});

describe("Artists page", () => {
  it("requests most recently created first and shows the Created date", async () => {
    renderWithProviders(<ArtistsPage />, { route: "/library/artists" });

    expect(
      await screen.findByRole("link", { name: "Newest Artist" }),
    ).toBeInTheDocument();
    expect(listArtists).toHaveBeenCalledWith(
      50,
      null,
      expect.anything(),
      "created",
      "desc",
    );

    const table = screen.getByRole("table", { name: /^Artists on this page/ });
    expect(
      within(table).getByRole("columnheader", { name: "Created" }),
    ).toBeInTheDocument();
    expect(
      within(table).getAllByText(formatDateTime(1_700_200_000_000)).length,
    ).toBeGreaterThan(0);
  });

  it("sends selected sort and direction to the server", async () => {
    const user = userEvent.setup();
    renderWithProviders(<ArtistsPage />, { route: "/library/artists" });
    expect(
      await screen.findByRole("link", { name: "Newest Artist" }),
    ).toBeInTheDocument();

    await user.selectOptions(screen.getByLabelText("Sort Artists"), "artist");
    await waitFor(() =>
      expect(listArtists).toHaveBeenLastCalledWith(
        50,
        null,
        expect.anything(),
        "artist",
        "desc",
      ),
    );

    await user.selectOptions(
      screen.getByLabelText("Sort direction for Artists"),
      "asc",
    );
    await waitFor(() =>
      expect(listArtists).toHaveBeenLastCalledWith(
        50,
        null,
        expect.anything(),
        "artist",
        "asc",
      ),
    );
  });
});
