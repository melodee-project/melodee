import { afterEach, describe, expect, it } from "vitest";
import { screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { errorResponse, mockApi } from "../test/api";
import { jsonResponse, renderAt } from "../test/render";

const TOKEN = "share-token-value";
const EXPIRES = Date.now() + 86_400_000;

function view(overrides: Record<string, unknown> = {}) {
  return {
    kind: "playlist",
    title: "Late night mix",
    expiresAtMillis: EXPIRES,
    playbackExpiresAtMillis: EXPIRES,
    items: [
      {
        trackId: "11111111-1111-4111-8111-111111111111",
        title: "First Track",
        durationMillis: 185_000,
        position: 1,
        playable: true,
        streamPath: `/api/v1/public/shares/${TOKEN}/tracks/11111111-1111-4111-8111-111111111111/stream`,
      },
      {
        trackId: "22222222-2222-4222-8222-222222222222",
        title: "Second Track",
        durationMillis: null,
        position: 2,
        playable: false,
      },
    ],
    nextCursor: null,
    ...overrides,
  };
}

afterEach(() => {
  window.localStorage.clear();
  window.sessionStorage.clear();
});

describe("shared music recipient page", () => {
  it("shows only the shared Tracks without a session or protected request", async () => {
    const { calls, fetchMock } = mockApi(async (url) => {
      if (url.startsWith("/api/v1/public/shares/")) return jsonResponse(view());
      throw new Error(`unexpected ${url}`);
    });
    renderAt(`/auth/share/${TOKEN}`);
    expect(await screen.findByText("Late night mix")).toBeInTheDocument();
    expect(screen.getByText("First Track")).toBeInTheDocument();
    expect(screen.getByText("Second Track")).toBeInTheDocument();
    expect(screen.getByText("Shared playlist")).toBeInTheDocument();
    expect(screen.getByText(/Only the Tracks in this share/i)).toBeInTheDocument();
    expect(calls.map((call) => call.url)).toEqual([
      `/api/v1/public/shares/${TOKEN}?limit=50`,
    ]);
    const requested = fetchMock.mock.calls.map((call) => String(call[0]));
    expect(requested.some((url) => url.includes("/auth/capabilities"))).toBe(false);
    expect(requested.some((url) => url.includes("/auth/refresh"))).toBe(false);
    expect(window.localStorage.length).toBe(0);
    expect(window.sessionStorage.length).toBe(0);
  });

  it("plays a shared Track from its public stream path", async () => {
    mockApi(async () => jsonResponse(view()));
    renderAt(`/auth/share/${TOKEN}`);
    await userEvent.click(
      await screen.findByRole("button", { name: "Play First Track" }),
    );
    const player = screen.getByLabelText("Now playing First Track");
    expect(player.tagName).toBe("AUDIO");
    expect(player).toHaveAttribute("src", view().items[0]?.streamPath);
  });

  it("continues through a bounded next page", async () => {
    const { calls } = mockApi(async (url) => {
      if (url.includes("cursor=page-2")) {
        return jsonResponse(
          view({
            items: [
              {
                trackId: "33333333-3333-4333-8333-333333333333",
                title: "Third Track",
                durationMillis: 60_000,
                playable: false,
              },
            ],
            nextCursor: null,
          }),
        );
      }
      return jsonResponse(view({ nextCursor: "page-2" }));
    });
    renderAt(`/auth/share/${TOKEN}`);
    await userEvent.click(
      await screen.findByRole("button", { name: "Load more Tracks" }),
    );
    expect(await screen.findByText("Third Track")).toBeInTheDocument();
    expect(calls.map((call) => call.url)).toContain(
      `/api/v1/public/shares/${TOKEN}?limit=50&cursor=page-2`,
    );
  });

  it("explains an expired, revoked or unknown link", async () => {
    mockApi(async () => errorResponse(404, "not_found", "share"));
    renderAt(`/auth/share/${TOKEN}`);
    expect(
      await screen.findByText("This share is no longer available"),
    ).toBeInTheDocument();
    expect(screen.getByText(/expired, been revoked/i)).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /Play/ })).not.toBeInTheDocument();
  });

  it("reports rate limiting without retrying automatically", async () => {
    const { calls } = mockApi(async () => errorResponse(429, "rate_limited"));
    renderAt(`/auth/share/${TOKEN}`);
    expect(await screen.findByText(/Too many requests/i)).toBeInTheDocument();
    expect(calls).toHaveLength(1);
  });

  it("offers a manual retry after a transport failure", async () => {
    let attempt = 0;
    mockApi(async () => {
      attempt += 1;
      if (attempt === 1) throw new TypeError("network down");
      return jsonResponse(view());
    });
    renderAt(`/auth/share/${TOKEN}`);
    expect(
      await screen.findByText(/could not be loaded. Check your connection/i),
    ).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Try again" }));
    await waitFor(() => expect(screen.getByText("Late night mix")).toBeInTheDocument());
  });
});
