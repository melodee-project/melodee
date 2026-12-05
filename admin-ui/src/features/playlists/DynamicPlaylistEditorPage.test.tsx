import { afterEach, describe, expect, it, vi } from "vitest";
import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { createMemoryRouter, RouterProvider } from "react-router";
import { MantineProvider } from "@mantine/core";
import { theme } from "../../app/theme";
import { ToastProvider } from "../../design-system/Toast";
import { expectNoUnexpectedDiagnostics } from "../../test/diagnostics";
import { DynamicPlaylistEditorPage } from "./DynamicPlaylistEditorPage";
import {
  definition,
  emptyResponse,
  evaluationPage,
  headerValue,
  jsonResponse,
  mockApi,
  PLAYLIST_ID,
  type MockRoute,
} from "./testSupport";

const MQL_FIELDS = {
  version: "mql/1",
  fields: [
    {
      name: "preference.favorite",
      kind: "bool",
      nullable: false,
      description: "Favorite state",
      scope: "current_listener",
    },
    {
      name: "community.has_rating",
      kind: "bool",
      nullable: false,
      description: "Community rating existence",
      scope: "community",
    },
  ],
};

function validationFor(query: string) {
  return query.includes("invalid")
    ? {
        valid: false,
        version: "mql/1",
        nodeCount: null,
        errors: [
          {
            code: "unexpected_token",
            message: "Unexpected token",
            start: 0,
            end: 1,
          },
        ],
      }
    : { valid: true, version: "mql/1", nodeCount: 3, errors: [] };
}

function renderEditor(path: string) {
  const router = createMemoryRouter(
    [
      { path: "/library/playlists/new", element: <DynamicPlaylistEditorPage /> },
      {
        path: "/library/playlists/:playlistId/edit",
        element: <DynamicPlaylistEditorPage />,
      },
      {
        path: "/library/playlists/:playlistId",
        element: <p>Playlist detail</p>,
      },
      { path: "/library/playlists", element: <p>Playlist list</p> },
    ],
    { initialEntries: [path] },
  );
  return {
    router,
    ...render(
      <MantineProvider theme={theme} forceColorScheme="light">
        <ToastProvider>
          <RouterProvider router={router} />
        </ToastProvider>
      </MantineProvider>,
    ),
  };
}

function commonRoutes(extra: MockRoute[] = []): MockRoute[] {
  return [
    {
      match: (url, init) =>
        (init?.method ?? "GET") === "GET" && url === "/api/v1/mql/fields",
      handle: () => jsonResponse(MQL_FIELDS),
    },
    {
      match: (url, init) => init?.method === "POST" && url === "/api/v1/mql/validate",
      handle: (_url, init) => {
        const body = JSON.parse(String(init?.body)) as { query: string };
        return jsonResponse(validationFor(body.query));
      },
    },
    ...extra,
  ];
}

afterEach(() => {
  vi.unstubAllGlobals();
});

describe("dynamic playlist editor", () => {
  it("shows the approved new-definition defaults and issues no mutation", async () => {
    const { calls } = mockApi(commonRoutes());
    renderEditor("/library/playlists/new?scope=catalog");
    expect(await screen.findByLabelText(/Title/)).toHaveValue("");
    expect(screen.getByLabelText(/Management scope/)).toHaveValue("catalog");
    expect(screen.getByLabelText(/Visibility/)).toHaveValue("private");
    expect(screen.getByLabelText(/^Active$/)).not.toBeChecked();
    expect(screen.getByLabelText(/Result order/)).toHaveValue("random");
    expect(screen.getByLabelText(/Maximum Tracks/)).toHaveValue(100);
    expect(screen.getByRole("button", { name: "Save inactive" })).toBeInTheDocument();
    expect(calls.some((call) => call.init?.method === "POST")).toBe(false);
    expectNoUnexpectedDiagnostics();
  });

  it("inserts the exact predicate and policy for a template", async () => {
    mockApi(commonRoutes());
    renderEditor("/library/playlists/new?scope=catalog");
    await userEvent.click(
      await screen.findByRole("button", { name: "My top played Tracks" }),
    );
    expect(screen.getByLabelText(/MQL source/)).toHaveValue("history.play_count > 0");
    expect(screen.getByLabelText(/Result order/)).toHaveValue("play_count_desc");
    expect(screen.getByLabelText(/Visibility/)).toHaveValue("private");
    expect(screen.getByLabelText(/^Active$/)).not.toBeChecked();
  });

  it("requires an explicit local confirmation before replacing a nonempty source", async () => {
    mockApi(commonRoutes());
    renderEditor("/library/playlists/new?scope=catalog");
    const source = await screen.findByLabelText(/MQL source/);
    await userEvent.type(source, 'genre = "jazz"');
    await userEvent.click(screen.getByRole("button", { name: "My favorites" }));
    const dialog = await screen.findByRole("dialog");
    expect(
      within(dialog).getByText(/will replace the current nonempty source/i),
    ).toBeInTheDocument();
    await userEvent.click(
      within(dialog).getByRole("button", { name: "Replace source" }),
    );
    expect(screen.getByLabelText(/MQL source/)).toHaveValue(
      "preference.favorite = true",
    );
  });

  it("creates an inactive catalog definition with one stable idempotency key", async () => {
    const { calls } = mockApi(
      commonRoutes([
        {
          match: (url, init) =>
            init?.method === "POST" && url === "/api/v1/admin/dynamic-playlists",
          handle: () =>
            jsonResponse(
              { playlistId: PLAYLIST_ID, revision: 1, replayed: false },
              201,
            ),
        },
        {
          match: (url) => url === `/api/v1/admin/dynamic-playlists/${PLAYLIST_ID}`,
          handle: () => jsonResponse(definition({ id: PLAYLIST_ID, revision: 1 })),
        },
      ]),
    );
    renderEditor("/library/playlists/new?scope=catalog");
    await userEvent.type(await screen.findByLabelText(/Title/), "My Favorites");
    await userEvent.click(screen.getByRole("button", { name: "My favorites" }));
    await waitFor(
      () => expect(screen.getByRole("button", { name: "Save inactive" })).toBeEnabled(),
      { timeout: 2000 },
    );
    await userEvent.click(screen.getByRole("button", { name: "Save inactive" }));
    expect(await screen.findByText("Playlist detail")).toBeInTheDocument();
    const create = calls.find(
      (call) =>
        call.init?.method === "POST" && call.url === "/api/v1/admin/dynamic-playlists",
    );
    expect(create).toBeDefined();
    expect(headerValue(create?.init, "Idempotency-Key")).toBeTruthy();
    expect(create?.body).toEqual({
      title: "My Favorites",
      visibility: "private",
      isActive: false,
      mqlVersion: "mql/1",
      mqlQuery: "preference.favorite = true",
      resultPolicy: { order: "random", maxTracks: 100 },
    });
    expectNoUnexpectedDiagnostics();
  });

  it("prevents a duplicate submission while the create is pending", async () => {
    let resolveCreate: (response: Response) => void = () => undefined;
    const pending = new Promise<Response>((resolve) => {
      resolveCreate = resolve;
    });
    const { calls } = mockApi(
      commonRoutes([
        {
          match: (url, init) =>
            init?.method === "POST" && url === "/api/v1/admin/dynamic-playlists",
          handle: () => pending,
        },
      ]),
    );
    renderEditor("/library/playlists/new?scope=catalog");
    await userEvent.type(await screen.findByLabelText(/Title/), "Pending");
    await userEvent.click(screen.getByRole("button", { name: "My favorites" }));
    await waitFor(
      () => expect(screen.getByRole("button", { name: "Save inactive" })).toBeEnabled(),
      { timeout: 2000 },
    );
    await userEvent.click(screen.getByRole("button", { name: "Save inactive" }));
    await waitFor(() =>
      expect(
        calls.filter(
          (call) =>
            call.init?.method === "POST" &&
            call.url === "/api/v1/admin/dynamic-playlists",
        ),
      ).toHaveLength(1),
    );
    expect(screen.getByRole("button", { name: "Save inactive" })).toBeDisabled();
    resolveCreate(jsonResponse({ error: { code: "unavailable", message: "no" } }, 503));
    await waitFor(() =>
      expect(screen.getByText(/unavailable|try later/i)).toBeInTheDocument(),
    );
  });

  it("clears a stored description on a catalog update and sends the displayed revision", async () => {
    const { calls } = mockApi(
      commonRoutes([
        {
          match: (url) => url === `/api/v1/playlists/${PLAYLIST_ID}/metadata`,
          handle: () =>
            jsonResponse(definition({ description: "Old description", revision: 4 })),
        },
        {
          match: (url, init) =>
            init?.method === "PUT" &&
            url === `/api/v1/admin/dynamic-playlists/${PLAYLIST_ID}`,
          handle: () => jsonResponse(definition({ description: null, revision: 5 })),
        },
      ]),
    );
    renderEditor(`/library/playlists/${PLAYLIST_ID}/edit`);
    const description = await screen.findByLabelText(/Description/);
    expect(description).toHaveValue("Old description");
    await userEvent.clear(description);
    await waitFor(
      () => expect(screen.getByRole("button", { name: "Save changes" })).toBeEnabled(),
      { timeout: 2000 },
    );
    await userEvent.click(screen.getByRole("button", { name: "Save changes" }));
    expect(await screen.findByText("Playlist detail")).toBeInTheDocument();
    const update = calls.find(
      (call) =>
        call.init?.method === "PUT" &&
        call.url === `/api/v1/admin/dynamic-playlists/${PLAYLIST_ID}`,
    );
    expect(update?.body).toMatchObject({
      revision: 4,
      description: null,
      title: "Your Favorite Tracks",
    });
  });

  it("keeps the draft on a revision conflict and reapplies it to the reviewed revision", async () => {
    let updates = 0;
    const { calls } = mockApi(
      commonRoutes([
        {
          match: (url) => url === `/api/v1/playlists/${PLAYLIST_ID}/metadata`,
          handle: () => jsonResponse(definition({ revision: 3 })),
        },
        {
          match: (url, init) =>
            init?.method === "PUT" &&
            url === `/api/v1/admin/dynamic-playlists/${PLAYLIST_ID}`,
          handle: () => {
            updates += 1;
            if (updates === 1) {
              return jsonResponse(
                { error: { code: "revision_conflict", message: "changed" } },
                409,
              );
            }
            return jsonResponse(definition({ revision: 6 }));
          },
        },
        {
          match: (url) => url === `/api/v1/admin/dynamic-playlists/${PLAYLIST_ID}`,
          handle: () => jsonResponse(definition({ revision: 5 })),
        },
      ]),
    );
    renderEditor(`/library/playlists/${PLAYLIST_ID}/edit`);
    const title = await screen.findByLabelText(/Title/);
    await userEvent.clear(title);
    await userEvent.type(title, "Changed title");
    await waitFor(
      () => expect(screen.getByRole("button", { name: "Save changes" })).toBeEnabled(),
      { timeout: 2000 },
    );
    await userEvent.click(screen.getByRole("button", { name: "Save changes" }));
    expect(
      await screen.findByText(/The definition changed while you were editing/i),
    ).toBeInTheDocument();
    expect(screen.getByLabelText(/Title/)).toHaveValue("Changed title");
    await userEvent.click(
      screen.getByRole("button", { name: /Reapply my draft to revision 5/i }),
    );
    expect(await screen.findByText("Playlist detail")).toBeInTheDocument();
    const second = calls.filter(
      (call) =>
        call.init?.method === "PUT" &&
        call.url === `/api/v1/admin/dynamic-playlists/${PLAYLIST_ID}`,
    )[1];
    expect(second?.body).toMatchObject({ revision: 5, title: "Changed title" });
  });

  it("retains the same idempotency key when retrying a failed create", async () => {
    let attempts = 0;
    const { calls } = mockApi(
      commonRoutes([
        {
          match: (url, init) =>
            init?.method === "POST" && url === "/api/v1/admin/dynamic-playlists",
          handle: () => {
            attempts += 1;
            if (attempts === 1) {
              return jsonResponse(
                { error: { code: "unavailable", message: "try later" } },
                503,
              );
            }
            return jsonResponse(
              { playlistId: PLAYLIST_ID, revision: 1, replayed: true },
              201,
            );
          },
        },
        {
          match: (url) => url === `/api/v1/admin/dynamic-playlists/${PLAYLIST_ID}`,
          handle: () => jsonResponse(definition({ id: PLAYLIST_ID })),
        },
      ]),
    );
    renderEditor("/library/playlists/new?scope=catalog");
    await userEvent.type(await screen.findByLabelText(/Title/), "Retry");
    await userEvent.click(screen.getByRole("button", { name: "My favorites" }));
    await waitFor(
      () => expect(screen.getByRole("button", { name: "Save inactive" })).toBeEnabled(),
      { timeout: 2000 },
    );
    await userEvent.click(screen.getByRole("button", { name: "Save inactive" }));
    await userEvent.click(
      await screen.findByRole("button", {
        name: "Retry save with the same idempotency key",
      }),
    );
    expect(await screen.findByText("Playlist detail")).toBeInTheDocument();
    const creates = calls.filter(
      (call) =>
        call.init?.method === "POST" && call.url === "/api/v1/admin/dynamic-playlists",
    );
    expect(creates).toHaveLength(2);
    expect(headerValue(creates[0]?.init, "Idempotency-Key")).toBe(
      headerValue(creates[1]?.init, "Idempotency-Key"),
    );
  });

  it("cancels an open draft evaluation when the draft changes", async () => {
    const { calls } = mockApi(
      commonRoutes([
        {
          match: (url, init) =>
            init?.method === "POST" &&
            url === "/api/v1/admin/dynamic-playlists/preview",
          handle: () =>
            jsonResponse(evaluationPage({ draftDigest: "draft", revision: null })),
        },
        {
          match: (url) => url.startsWith("/api/v1/playlist-evaluations/"),
          handle: () => emptyResponse(204),
        },
      ]),
    );
    renderEditor("/library/playlists/new?scope=catalog");
    await userEvent.type(await screen.findByLabelText(/Title/), "Draft preview");
    await userEvent.click(screen.getByRole("button", { name: "My favorites" }));
    await waitFor(
      () => expect(screen.getByRole("button", { name: "Preview" })).toBeEnabled(),
      { timeout: 2000 },
    );
    await userEvent.click(screen.getByRole("button", { name: "Preview" }));
    await waitFor(() =>
      expect(
        calls.some(
          (call) =>
            call.init?.method === "POST" &&
            call.url === "/api/v1/admin/dynamic-playlists/preview",
        ),
      ).toBe(true),
    );
    await userEvent.type(screen.getByLabelText(/Title/), " changed");
    await waitFor(() =>
      expect(
        calls.some(
          (call) =>
            call.init?.method === "DELETE" &&
            call.url.startsWith("/api/v1/playlist-evaluations/"),
        ),
      ).toBe(true),
    );
  });

  it("keeps the MQL source and description out of the URL", async () => {
    const { router } = renderEditor("/library/playlists/new?scope=catalog");
    await userEvent.type(await screen.findByLabelText(/Title/), "URL safe");
    await userEvent.type(
      screen.getByLabelText(/MQL source/),
      "preference.favorite = true",
    );
    await userEvent.type(screen.getByLabelText(/Description/), "private draft");
    const search = router.state.location.search;
    expect(search).toBe("?scope=catalog");
    expect(search).not.toContain("preference");
    expect(search).not.toContain("private");
  });

  it("warns before discarding an unsaved draft through Cancel", async () => {
    mockApi(commonRoutes());
    renderEditor("/library/playlists/new?scope=catalog");
    await userEvent.type(await screen.findByLabelText(/Title/), "Draft");
    await userEvent.click(screen.getByRole("button", { name: "Cancel" }));
    const dialog = await screen.findByRole("dialog");
    expect(
      within(dialog).getByText(/unsaved changes will be discarded/i),
    ).toBeInTheDocument();
    await userEvent.click(within(dialog).getByRole("button", { name: "Keep editing" }));
    expect(screen.getByLabelText(/Title/)).toHaveValue("Draft");
  });
});
