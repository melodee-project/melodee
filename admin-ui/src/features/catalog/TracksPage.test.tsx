import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { ApiError } from "../../api/errors";
import { renderWithProviders } from "../../test/render";
import type { Track, TrackDetail } from "../../api/types";
import { TracksPage } from "./TracksPage";

const listTracksFiltered = vi.fn();
const getReportCatalog = vi.fn();
const getTrack = vi.fn();

vi.mock("../../api/endpoints", () => ({
  listTracksFiltered: (...args: unknown[]) => listTracksFiltered(...args),
  getReportCatalog: (...args: unknown[]) => getReportCatalog(...args),
  getTrack: (...args: unknown[]) => getTrack(...args),
}));

const track = (id: string, title: string, favorite = false) =>
  ({ id, title, favorite, durationMs: 180000 }) as unknown as Track;

const detail = (id: string, title: string) =>
  ({
    id,
    title,
    durationMs: 180000,
    genres: ["Rock"],
    credits: [{ artistName: "Api Artist", role: "main" }],
    memberships: [{ releaseTitle: "Api Album", discNumber: 1, position: 1 }],
    preferredAsset: { format: "mp3", playable: true },
  }) as unknown as TrackDetail;

const catalog = {
  tracks: 1200,
  playableTracks: 1180,
  unknownDurationTracks: 7,
  tracksWithoutPreferredAsset: 20,
};

beforeEach(() => {
  listTracksFiltered.mockResolvedValue({
    items: [track("t-1", "Api Song 1"), track("t-2", "Api Song 2", true)],
  });
  getReportCatalog.mockResolvedValue(catalog);
  getTrack.mockImplementation(async (id: string) =>
    detail(id, `Api Song ${id.slice(-1)}`),
  );
});

afterEach(() => {
  vi.clearAllMocks();
});

describe("Tracks page", () => {
  it("shows catalog report metrics and lists the returned Tracks", async () => {
    renderWithProviders(<TracksPage />, { route: "/library/tracks" });
    expect(
      await screen.findByRole("heading", { name: "Api Song 1" }),
    ).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Api Song 2" })).toBeInTheDocument();
    expect(screen.getByText("1,200")).toBeInTheDocument();
    expect(screen.getByText("1,180")).toBeInTheDocument();
    expect(screen.getByText("7")).toBeInTheDocument();
    expect(screen.getByText("20")).toBeInTheDocument();
    // Favorite state is a per-Track column, not implied by selection.
    const rows = screen.getAllByRole("row");
    expect(within(rows[1]!).getByText("No")).toBeInTheDocument();
    expect(within(rows[2]!).getByText("Favorite")).toBeInTheDocument();
    expect(screen.getByText("Whole catalog")).toBeInTheDocument();
  });

  it("auto-selects the first row and loads that Track's detail once", async () => {
    renderWithProviders(<TracksPage />, { route: "/library/tracks" });
    expect(await screen.findByText("Api Artist (main)")).toBeInTheDocument();
    expect(getTrack).toHaveBeenCalledTimes(1);
    expect(getTrack).toHaveBeenCalledWith("t-1", expect.anything());
    expect(screen.getByText("Api Album · disc 1 · 1")).toBeInTheDocument();
    expect(screen.getAllByText(/Playable/).length).toBeGreaterThan(0);
    // The selected Track is the inspector heading; it is shown once there.
    expect(screen.getAllByRole("heading", { name: "Api Song 1" })).toHaveLength(1);
    expect(screen.queryByText("Api Song 3")).not.toBeInTheDocument();
  });

  it("selecting another row loads that Track's detail instead", async () => {
    const user = userEvent.setup();
    renderWithProviders(<TracksPage />, { route: "/library/tracks" });
    await screen.findByRole("heading", { name: "Api Song 1" });
    await user.click(screen.getByRole("link", { name: "Api Song 2" }));
    expect(
      await screen.findByRole("heading", { name: "Api Song 2" }),
    ).toBeInTheDocument();
    expect(getTrack).toHaveBeenLastCalledWith("t-2", expect.anything());
  });

  it("sends the title filter to the server and marks the list as filtered", async () => {
    const user = userEvent.setup();
    renderWithProviders(<TracksPage />, { route: "/library/tracks" });
    await screen.findByRole("heading", { name: "Api Song 1" });
    listTracksFiltered.mockResolvedValue({ items: [track("t-9", "Needle")] });
    await user.type(
      screen.getByRole("textbox", { name: "Search Tracks by title" }),
      "Needle",
    );
    await user.click(screen.getByRole("button", { name: "Search" }));
    // The filtered row is listed; the inspector keeps the previously loaded
    // Track rather than showing a new detail under the wrong heading.
    expect(await screen.findByRole("link", { name: "Needle" })).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Api Song 1" })).not.toBeInTheDocument();
    expect(listTracksFiltered).toHaveBeenLastCalledWith(
      expect.objectContaining({ q: "Needle", sort: "title", direction: "asc" }),
      expect.anything(),
    );
    expect(screen.getByText("Server-filtered catalog")).toBeInTheDocument();
  });

  it("reports an empty filtered result and a failed listing distinctly", async () => {
    listTracksFiltered.mockResolvedValue({ items: [] });
    const empty = renderWithProviders(<TracksPage />, {
      route: "/library/tracks?q=zzz",
    });
    expect(await screen.findByText("No Track matches the filters")).toBeInTheDocument();
    empty.unmount();

    // A failed first read shows the normalized error; the summary metrics stay.
    listTracksFiltered.mockRejectedValue(
      new ApiError({ kind: "http", status: 503, code: "unavailable" }),
    );
    renderWithProviders(<TracksPage />, { route: "/library/tracks" });
    expect(await screen.findByText("Code: unavailable")).toBeInTheDocument();
    expect(screen.getByText("HTTP 503")).toBeInTheDocument();
    expect(screen.getByText("Canonical Tracks")).toBeInTheDocument();
  });
});
