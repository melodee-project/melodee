import { afterEach, describe, expect, it, vi } from "vitest";
import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { renderWithProviders } from "../../test/render";
import { expectNoUnexpectedDiagnostics } from "../../test/diagnostics";
import { DynamicPlaylistsPage } from "./DynamicPlaylistsPage";
import { definition, jsonResponse, mockApi, PLAYLIST_ID } from "./testSupport";
import type { DynamicPlaylistPage } from "../../api/types";

function page(items: DynamicPlaylistPage["items"], nextCursor: string | null = null) {
  return { items, nextCursor };
}

afterEach(() => {
  vi.unstubAllGlobals();
});

describe("dynamic playlist list", () => {
  it("uses the catalog admin list by default, never evaluating rows", async () => {
    const { calls } = mockApi([
      {
        match: (url, init) =>
          (init?.method ?? "GET") === "GET" &&
          url.startsWith("/api/v1/admin/dynamic-playlists?"),
        handle: () => jsonResponse(page([definition()])),
      },
    ]);
    renderWithProviders(<DynamicPlaylistsPage />, {
      route: "/library/playlists",
    });
    expect(await screen.findByText("Your Favorite Tracks")).toBeInTheDocument();
    const listCall = calls.find((call) =>
      call.url.startsWith("/api/v1/admin/dynamic-playlists?"),
    );
    expect(listCall?.url).toContain("limit=25");
    expect(listCall?.url).not.toContain("cursor=");
    expect(
      calls.some(
        (call) => call.url.includes("/evaluations") || call.url.includes("/preview"),
      ),
    ).toBe(false);
    expect(screen.getByRole("button", { name: "Activate" })).toBeInTheDocument();
    expectNoUnexpectedDiagnostics();
  });

  it("derives row actions from server permissions", async () => {
    mockApi([
      {
        match: (url, init) =>
          (init?.method ?? "GET") === "GET" &&
          url.startsWith("/api/v1/admin/dynamic-playlists?"),
        handle: () =>
          jsonResponse(
            page([
              definition({
                title: "Read only",
                permissions: {
                  canEdit: false,
                  canDelete: false,
                  canActivate: false,
                  canEvaluate: false,
                  canPreviewDraft: false,
                  canExportDefinition: false,
                  canExportSnapshot: false,
                  canCopy: false,
                  canManageArtwork: false,
                },
              }),
            ]),
          ),
      },
    ]);
    renderWithProviders(<DynamicPlaylistsPage />, {
      route: "/library/playlists",
    });
    await screen.findByText("Read only");
    expect(screen.getByRole("link", { name: "View" })).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Edit" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Activate" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Delete" })).not.toBeInTheDocument();
  });

  it("switches tabs to the correct personal data source and hides lifecycle filters", async () => {
    const { calls } = mockApi([
      {
        match: (url, init) =>
          (init?.method ?? "GET") === "GET" &&
          url.startsWith("/api/v1/admin/dynamic-playlists?"),
        handle: () => jsonResponse(page([definition()])),
      },
      {
        match: (url, init) =>
          (init?.method ?? "GET") === "GET" &&
          url.startsWith("/api/v1/playlists/definitions?"),
        handle: () =>
          jsonResponse(
            page([
              definition({
                id: "22222222-2222-4222-8222-222222222222",
                title: "Mine only",
                managementScope: "personal",
              }),
            ]),
          ),
      },
    ]);
    renderWithProviders(<DynamicPlaylistsPage />, {
      route: "/library/playlists",
    });
    await screen.findByText("Your Favorite Tracks");
    await userEvent.click(screen.getByRole("tab", { name: "My playlists" }));
    await screen.findByText("Mine only");
    const mine = calls.find(
      (call) =>
        call.url.startsWith("/api/v1/playlists/definitions?") &&
        call.url.includes("view=mine"),
    );
    expect(mine).toBeDefined();

    await userEvent.click(screen.getByRole("tab", { name: "Shared with me" }));
    await waitFor(() =>
      expect(
        calls.some(
          (call) =>
            call.url.startsWith("/api/v1/playlists/definitions?") &&
            call.url.includes("view=shared"),
        ),
      ).toBe(true),
    );
    expect(screen.queryByLabelText("Active state filter")).not.toBeInTheDocument();
    expect(screen.queryByLabelText("Visibility filter")).not.toBeInTheDocument();
    const shared = calls.find(
      (call) =>
        call.url.startsWith("/api/v1/playlists/definitions?") &&
        call.url.includes("view=shared"),
    );
    expect(shared?.url).not.toContain("state=");
    expect(shared?.url).not.toContain("visibility=");
    expectNoUnexpectedDiagnostics();
  });

  it("debounces search, resets the cursor and preserves server filters", async () => {
    const { calls } = mockApi([
      {
        match: (url, init) =>
          (init?.method ?? "GET") === "GET" &&
          url.startsWith("/api/v1/admin/dynamic-playlists?"),
        handle: () => jsonResponse(page([definition()])),
      },
    ]);
    renderWithProviders(<DynamicPlaylistsPage />, {
      route: "/library/playlists?cursor=old-cursor&q=old",
    });
    await screen.findByText("Your Favorite Tracks");
    const search = screen.getByLabelText("Search title or description");
    await userEvent.clear(search);
    await userEvent.type(search, "rated");
    await waitFor(
      () =>
        expect(
          calls.some(
            (call) =>
              call.url.startsWith("/api/v1/admin/dynamic-playlists?") &&
              call.url.includes("q=rated") &&
              !call.url.includes("cursor="),
          ),
        ).toBe(true),
      { timeout: 2000 },
    );
    expectNoUnexpectedDiagnostics();
  });

  it("offers truthful empty states for no definitions and no filter matches", async () => {
    mockApi([
      {
        match: (url, init) =>
          (init?.method ?? "GET") === "GET" &&
          url.startsWith("/api/v1/admin/dynamic-playlists?"),
        handle: () => jsonResponse(page([])),
      },
    ]);
    renderWithProviders(<DynamicPlaylistsPage />, {
      route: "/library/playlists?state=inactive",
    });
    expect(await screen.findByText("No inactive definitions")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "New playlist" })).toBeInTheDocument();
  });

  it("shows a no-match state with Clear filters for an active search", async () => {
    mockApi([
      {
        match: (url, init) =>
          (init?.method ?? "GET") === "GET" &&
          url.startsWith("/api/v1/admin/dynamic-playlists?"),
        handle: () => jsonResponse(page([])),
      },
    ]);
    renderWithProviders(<DynamicPlaylistsPage />, {
      route: "/library/playlists?q=absent",
    });
    expect(
      await screen.findByText("No definitions match these filters"),
    ).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Clear filters" })).toBeInTheDocument();
  });

  it("shows an inactive badge and does not offer Play", async () => {
    mockApi([
      {
        match: (url, init) =>
          (init?.method ?? "GET") === "GET" &&
          url.startsWith("/api/v1/admin/dynamic-playlists?"),
        handle: () => jsonResponse(page([definition({ isActive: false })])),
      },
    ]);
    renderWithProviders(<DynamicPlaylistsPage />, {
      route: "/library/playlists",
    });
    await screen.findByText("Your Favorite Tracks");
    const row = screen.getByText("Your Favorite Tracks").closest("tr");
    expect(row).not.toBeNull();
    expect(within(row as HTMLElement).getByText("Inactive")).toBeInTheDocument();
    expect(
      within(row as HTMLElement).queryByRole("button", { name: /^Play/i }),
    ).not.toBeInTheDocument();
  });

  it("reports a service failure instead of an empty list", async () => {
    mockApi([
      {
        match: (url, init) =>
          (init?.method ?? "GET") === "GET" &&
          url.startsWith("/api/v1/admin/dynamic-playlists?"),
        handle: () =>
          jsonResponse(
            { error: { code: "temporarily_unavailable", message: "try later" } },
            503,
          ),
      },
    ]);
    renderWithProviders(<DynamicPlaylistsPage />, {
      route: "/library/playlists",
    });
    expect(await screen.findByText(/temporarily_unavailable/)).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Retry read" })).toBeInTheDocument();
  });

  it("links artwork management to the existing playlist artwork route", async () => {
    mockApi([
      {
        match: (url, init) =>
          (init?.method ?? "GET") === "GET" &&
          url.startsWith("/api/v1/admin/dynamic-playlists?"),
        handle: () => jsonResponse(page([definition()])),
      },
    ]);
    renderWithProviders(<DynamicPlaylistsPage />, {
      route: "/library/playlists",
    });
    await screen.findByText("Your Favorite Tracks");
    const cover = screen.getByRole("link", { name: "Cover" });
    expect(cover).toHaveAttribute("href", `/library/artwork/playlist/${PLAYLIST_ID}`);
  });
});
