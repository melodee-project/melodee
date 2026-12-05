import { afterEach, describe, expect, it, vi } from "vitest";
import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { Route, Routes } from "react-router";
import { renderWithProviders } from "../../test/render";
import { expectNoUnexpectedDiagnostics } from "../../test/diagnostics";
import { DynamicPlaylistDetailPage } from "./DynamicPlaylistDetailPage";
import {
  definition,
  emptyResponse,
  evaluationPage,
  jsonResponse,
  mockApi,
  PLAYLIST_ID,
} from "./testSupport";

afterEach(() => {
  vi.unstubAllGlobals();
});

function renderDetail() {
  return renderWithProviders(
    <Routes>
      <Route
        path="/library/playlists/:playlistId"
        element={<DynamicPlaylistDetailPage />}
      />
      <Route path="/library/playlists" element={<p>Playlist list</p>} />
    </Routes>,
    {
      route: `/library/playlists/${PLAYLIST_ID}`,
    },
  );
}

describe("dynamic playlist detail", () => {
  it("reads metadata without evaluating the query", async () => {
    const { calls } = mockApi([
      {
        match: (url) => url === `/api/v1/playlists/${PLAYLIST_ID}/metadata`,
        handle: () => jsonResponse(definition()),
      },
    ]);
    renderDetail();
    expect(await screen.findByText("preference.favorite = true")).toBeInTheDocument();
    expect(calls).toHaveLength(1);
    expect(calls[0]?.url).toBe(`/api/v1/playlists/${PLAYLIST_ID}/metadata`);
    expect(
      calls.some(
        (call) =>
          call.url.includes("/evaluations") ||
          call.url.includes("/preview") ||
          call.url.includes("/playlist-evaluations"),
      ),
    ).toBe(false);
    expect(
      screen.getByRole("heading", { level: 1, name: "Your Favorite Tracks" }),
    ).toBeInTheDocument();
    expectNoUnexpectedDiagnostics();
  });

  it("starts one explicit saved evaluation only after Preview", async () => {
    const { calls } = mockApi([
      {
        match: (url) => url === `/api/v1/playlists/${PLAYLIST_ID}/metadata`,
        handle: () => jsonResponse(definition({ isActive: true })),
      },
      {
        match: (url, init) =>
          init?.method === "POST" &&
          url === `/api/v1/playlists/${PLAYLIST_ID}/evaluations`,
        handle: () => jsonResponse(evaluationPage(), 201),
      },
    ]);
    renderDetail();
    await screen.findByText("preference.favorite = true");
    const panel = screen.getByRole("region", { name: /Results preview/i });
    await userEvent.click(
      within(panel).getByRole("button", { name: "Preview results" }),
    );
    await waitFor(() =>
      expect(
        calls.some(
          (call) =>
            call.init?.method === "POST" &&
            call.url === `/api/v1/playlists/${PLAYLIST_ID}/evaluations`,
        ),
      ).toBe(true),
    );
    const start = calls.find(
      (call) =>
        call.init?.method === "POST" &&
        call.url === `/api/v1/playlists/${PLAYLIST_ID}/evaluations`,
    );
    expect(start?.body).toEqual({ revision: 3, mode: "explicit", pageSize: 25 });
    expect(await screen.findByText("Tidal Forms")).toBeInTheDocument();
    expect(screen.getByText(/Evaluated for your account/i)).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "New shuffle" })).toBeInTheDocument();
  });

  it("uses a labeled draft preview for an inactive definition instead of a saved evaluation", async () => {
    const { calls } = mockApi([
      {
        match: (url) => url === `/api/v1/playlists/${PLAYLIST_ID}/metadata`,
        handle: () => jsonResponse(definition({ isActive: false })),
      },
      {
        match: (url, init) =>
          init?.method === "POST" && url === "/api/v1/admin/dynamic-playlists/preview",
        handle: () =>
          jsonResponse(evaluationPage({ draftDigest: "abc", revision: null })),
      },
    ]);
    renderDetail();
    await screen.findByText("preference.favorite = true");
    expect(screen.getByText(/Inactive definition/)).toBeInTheDocument();
    const panel = screen.getByRole("region", { name: /Results preview/i });
    await userEvent.click(
      within(panel).getByRole("button", { name: "Preview inactive draft" }),
    );
    await waitFor(() =>
      expect(
        calls.some(
          (call) =>
            call.init?.method === "POST" &&
            call.url === "/api/v1/admin/dynamic-playlists/preview",
        ),
      ).toBe(true),
    );
    expect(
      calls.some((call) => call.url === `/api/v1/playlists/${PLAYLIST_ID}/evaluations`),
    ).toBe(false);
  });

  it("explains a legacy policy instead of rendering an empty Track table", async () => {
    mockApi([
      {
        match: (url) => url === `/api/v1/playlists/${PLAYLIST_ID}/metadata`,
        handle: () => jsonResponse(definition({ isActive: true, resultPolicy: null })),
      },
    ]);
    renderDetail();
    await screen.findByText("preference.favorite = true");
    expect(screen.getAllByText(/Legacy result policy/).length).toBeGreaterThan(0);
    expect(screen.queryByText(/Ordered evaluated Tracks/)).not.toBeInTheDocument();
    const panel = screen.getByRole("region", { name: /Results preview/i });
    expect(
      within(panel).getByRole("button", { name: "Preview results" }),
    ).toBeDisabled();
  });

  it("sends an explicit deactivation with the displayed revision", async () => {
    const { calls } = mockApi([
      {
        match: (url) => url === `/api/v1/playlists/${PLAYLIST_ID}/metadata`,
        handle: () => jsonResponse(definition({ isActive: true })),
      },
      {
        match: (url, init) =>
          init?.method === "PUT" &&
          url === `/api/v1/admin/dynamic-playlists/${PLAYLIST_ID}/active`,
        handle: () => jsonResponse({ revision: 4 }),
      },
    ]);
    renderDetail();
    await screen.findByText("preference.favorite = true");
    await userEvent.click(screen.getByRole("button", { name: "Deactivate" }));
    const dialog = await screen.findByRole("dialog");
    expect(within(dialog).getByText(/revision 3/)).toBeInTheDocument();
    await userEvent.click(
      within(dialog).getByRole("button", { name: "Deactivate now" }),
    );
    await waitFor(() =>
      expect(
        calls.some(
          (call) =>
            call.init?.method === "PUT" &&
            call.url === `/api/v1/admin/dynamic-playlists/${PLAYLIST_ID}/active`,
        ),
      ).toBe(true),
    );
    const mutation = calls.find(
      (call) =>
        call.init?.method === "PUT" &&
        call.url === `/api/v1/admin/dynamic-playlists/${PLAYLIST_ID}/active`,
    );
    expect(mutation?.body).toEqual({ revision: 3, isActive: false });
  });

  it("links cover management to the existing playlist artwork screen", async () => {
    mockApi([
      {
        match: (url) => url === `/api/v1/playlists/${PLAYLIST_ID}/metadata`,
        handle: () => jsonResponse(definition()),
      },
    ]);
    renderDetail();
    await screen.findByText("preference.favorite = true");
    expect(screen.getByRole("link", { name: "Manage cover" })).toHaveAttribute(
      "href",
      `/library/artwork/playlist/${PLAYLIST_ID}`,
    );
  });

  it("opens the distinct snapshot export review", async () => {
    mockApi([
      {
        match: (url) => url === `/api/v1/playlists/${PLAYLIST_ID}/metadata`,
        handle: () => jsonResponse(definition({ isActive: true })),
      },
    ]);
    renderDetail();
    await screen.findByText("preference.favorite = true");
    await userEvent.click(screen.getByRole("button", { name: "Export snapshot" }));
    const dialog = await screen.findByRole("dialog");
    expect(
      within(dialog).getByText(/Static snapshot, not a definition export/i),
    ).toBeInTheDocument();
    expect(within(dialog).getByText(/\.playlist-snapshot\.json/)).toBeInTheDocument();
  });

  it("retires the definition and returns to the filtered list", async () => {
    const { calls } = mockApi([
      {
        match: (url) => url === `/api/v1/playlists/${PLAYLIST_ID}/metadata`,
        handle: () => jsonResponse(definition()),
      },
      {
        match: (url, init) =>
          init?.method === "DELETE" &&
          url === `/api/v1/admin/dynamic-playlists/${PLAYLIST_ID}?revision=3`,
        handle: () => emptyResponse(204),
      },
    ]);
    renderDetail();
    await screen.findByText("preference.favorite = true");
    await userEvent.click(screen.getByRole("button", { name: "Delete" }));
    const dialog = await screen.findByRole("dialog");
    expect(
      within(dialog).getByText(/Retirement is not deactivation/i),
    ).toBeInTheDocument();
    await userEvent.click(
      within(dialog).getByRole("button", { name: "Retire definition" }),
    );
    await waitFor(() =>
      expect(
        calls.some(
          (call) =>
            call.init?.method === "DELETE" &&
            call.url === `/api/v1/admin/dynamic-playlists/${PLAYLIST_ID}?revision=3`,
        ),
      ).toBe(true),
    );
  });
});
