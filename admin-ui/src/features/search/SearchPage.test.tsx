import { afterEach, describe, expect, it, vi } from "vitest";
import { screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { renderWithProviders } from "../../test/render";
import { SearchPage } from "./SearchPage";
import { expectNoUnexpectedDiagnostics } from "../../test/diagnostics";

const ARTIST = {
  id: "11111111-1111-4111-8111-111111111111",
  name: "Tidal Forms",
  kind: "group",
};

const SECOND_ARTIST = {
  id: "22222222-2222-4222-8222-222222222222",
  name: "Tidal Forms Band",
  kind: "group",
};

function jsonResponse(body: unknown): Response {
  return new Response(JSON.stringify(body), {
    status: 200,
    headers: { "content-type": "application/json" },
  });
}

afterEach(() => {
  vi.unstubAllGlobals();
});

describe("search totals", () => {
  it("shows server totals and does not turn loaded rows into the total", async () => {
    vi.stubGlobal(
      "fetch",
      vi.fn(async (input: RequestInfo | URL) => {
        const url = typeof input === "string" ? input : input.toString();
        if (url.includes("cursor=")) {
          return jsonResponse({
            artists: [SECOND_ARTIST],
            releases: [],
            tracks: [],
            nextCursors: { artists: null, releases: null, tracks: null },
            counts: { artists: 999, releases: 999, tracks: 999 },
          });
        }
        return jsonResponse({
          artists: [ARTIST],
          releases: [],
          tracks: [],
          nextCursors: { artists: "next-artist", releases: null, tracks: null },
          counts: { artists: 127, releases: 4, tracks: 0 },
        });
      }),
    );
    renderWithProviders(<SearchPage />, { route: "/search?q=tidal" });
    expect(
      await screen.findByText(/127 artists · 4 releases · 0 tracks/),
    ).toBeInTheDocument();
    expect(screen.getByText("Artists (127)")).toBeInTheDocument();
    expect(screen.getByText("Showing 1 of 127")).toBeInTheDocument();

    await userEvent.click(screen.getByRole("button", { name: "Load more Artists" }));

    expect(await screen.findByText("Tidal Forms Band")).toBeInTheDocument();
    expect(screen.getByText("Showing 2 of 127")).toBeInTheDocument();
    expect(screen.getByText(/127 artists · 4 releases · 0 tracks/)).toBeInTheDocument();
    expectNoUnexpectedDiagnostics();
  });
});
