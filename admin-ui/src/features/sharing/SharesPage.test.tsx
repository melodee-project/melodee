import { afterEach, describe, expect, it, vi } from "vitest";
import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { renderWithProviders } from "../../test/render";
import { SharesPage } from "./SharesPage";
import { expectNoUnexpectedDiagnostics } from "../../test/diagnostics";

const SHARE = {
  id: "11111111-1111-4111-8111-111111111111",
  targetKind: "track",
  targetId: "22222222-2222-4222-8222-222222222222",
  title: "Tidal Forms",
  expiresAtMillis: Date.now() + 86_400_000,
  maxUses: 5,
  useCount: 1,
  revoked: false,
  createdAtMillis: Date.now() - 3_600_000,
  lastUsedMillis: Date.now() - 60_000,
};

function jsonResponse(body: unknown, status = 200): Response {
  return new Response(JSON.stringify(body), {
    status,
    headers: { "content-type": "application/json" },
  });
}

interface Route {
  match: (url: string, init?: RequestInit) => boolean;
  handle: (url: string, init?: RequestInit) => Response | Promise<Response>;
}

function mockApi(routes: Route[]) {
  const calls: { url: string; init?: RequestInit }[] = [];
  vi.stubGlobal(
    "fetch",
    vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
      const url = typeof input === "string" ? input : input.toString();
      calls.push({ url, init });
      const route = routes.find((candidate) => candidate.match(url, init));
      if (!route) throw new Error(`unexpected fetch: ${url}`);
      return route.handle(url, init);
    }),
  );
  return { calls };
}

afterEach(() => {
  vi.unstubAllGlobals();
});

describe("share management", () => {
  it("lists shares with expiry, use budget and state", async () => {
    mockApi([
      {
        match: (url) => url.startsWith("/api/v1/shares"),
        handle: () => jsonResponse({ items: [SHARE] }),
      },
    ]);
    renderWithProviders(<SharesPage />);
    expect(await screen.findByText("Tidal Forms")).toBeInTheDocument();
    expect(screen.getByText("1 of 5")).toBeInTheDocument();
    expect(screen.getByText("Active")).toBeInTheDocument();
    expect(screen.getByText(/most recent 100 shares/i)).toBeInTheDocument();
    expectNoUnexpectedDiagnostics();
  });

  it("creates a Track share and shows the recipient link exactly once", async () => {
    const { calls } = mockApi([
      {
        match: (url) => url.startsWith("/api/v1/shares") && url.includes("limit="),
        handle: () => jsonResponse({ items: [] }),
      },
      {
        match: (url) => url.startsWith("/api/v1/search"),
        handle: () =>
          jsonResponse({
            artists: [],
            releases: [],
            tracks: [{ id: SHARE.targetId, title: "Tidal Forms", favorite: false }],
            nextCursors: {},
            counts: { artists: 0, releases: 0, tracks: 1 },
          }),
      },
      {
        match: (url, init) => url === "/api/v1/shares" && init?.method === "POST",
        handle: () =>
          jsonResponse(
            {
              id: SHARE.id,
              token: "recipient-token",
              sharePath: "/api/v1/public/shares/recipient-token",
              expiresAtMillis: Date.now() + 86_400_000,
              maxUses: null,
            },
            201,
          ),
      },
    ]);
    renderWithProviders(<SharesPage />);
    await screen.findByText(/No shares yet/i);
    await userEvent.type(screen.getByLabelText(/Find a Track/i), "Tidal");
    await waitFor(() =>
      expect(calls.some((call) => call.url.startsWith("/api/v1/search"))).toBe(true),
    );
    await userEvent.click(await screen.findByRole("button", { name: "Tidal Forms" }));
    await userEvent.click(screen.getByRole("button", { name: "Create share" }));
    expect(await screen.findByText(/Share link created/i)).toBeInTheDocument();
    expect(
      screen.getByText(`${window.location.origin}/auth/share/recipient-token`),
    ).toBeInTheDocument();
    const post = calls.find((call) => call.init?.method === "POST");
    expect(JSON.parse(String(post?.init?.body))).toEqual({
      targetKind: "track",
      targetId: SHARE.targetId,
      expiresInDays: 30,
    });
  });

  it("revokes a share after the typed confirmation", async () => {
    const { calls } = mockApi([
      {
        match: (url) => url.startsWith("/api/v1/shares") && url.includes("limit="),
        handle: () => jsonResponse({ items: [SHARE] }),
      },
      {
        match: (url, init) =>
          url === `/api/v1/shares/${SHARE.id}` && init?.method === "DELETE",
        handle: () => new Response(null, { status: 204 }),
      },
    ]);
    renderWithProviders(<SharesPage />);
    await userEvent.click(await screen.findByRole("button", { name: "Revoke" }));
    const dialog = await screen.findByRole("dialog");
    await userEvent.type(within(dialog).getByLabelText(/Type REVOKE/i), "REVOKE");
    await userEvent.click(within(dialog).getByRole("button", { name: "Revoke share" }));
    await waitFor(() =>
      expect(
        calls.some(
          (call) =>
            call.url === `/api/v1/shares/${SHARE.id}` && call.init?.method === "DELETE",
        ),
      ).toBe(true),
    );
  });
});
