import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { renderWithProviders } from "../../test/render";
import { expectNoUnexpectedDiagnostics } from "../../test/diagnostics";
import { PlaylistExportDialog } from "./PlaylistExportDialog";
import {
  definition,
  EVALUATION_ID,
  evaluationItem,
  evaluationPage,
  jsonResponse,
  mockApi,
} from "./testSupport";

let downloads: string[] = [];
let revokeObjectURL: ReturnType<typeof vi.fn>;

beforeEach(() => {
  downloads = [];
  Object.defineProperty(URL, "createObjectURL", {
    configurable: true,
    writable: true,
    value: vi.fn(() => "blob:mock-snapshot"),
  });
  revokeObjectURL = vi.fn();
  Object.defineProperty(URL, "revokeObjectURL", {
    configurable: true,
    writable: true,
    value: revokeObjectURL,
  });
  vi.spyOn(HTMLAnchorElement.prototype, "click").mockImplementation(function (
    this: HTMLAnchorElement,
  ) {
    downloads.push(this.download);
  });
});

afterEach(() => {
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

const SECOND_OCCURRENCE = "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa";

function snapshot(entries = 2) {
  return {
    schema: "melodee-playlist-snapshot/1",
    kind: "static",
    source: { namespace: "melodee", instance: "i", id: "p", revision: 3 },
    evaluationId: EVALUATION_ID,
    evaluatedAtMillis: Date.now(),
    exportedAtMillis: Date.now(),
    selectionMode: "explicit",
    resultPolicy: { order: "random", maxTracks: 100 },
    entries: Array.from({ length: entries }, (_, index) => ({
      occurrenceId: index === 0 ? evaluationItem().occurrenceId : SECOND_OCCURRENCE,
      ordinal: index + 1,
      available: true,
      track: {
        namespace: "melodee",
        instance: "i",
        id: evaluationItem().trackId,
        capturedTitle: `Track ${index + 1}`,
        capturedDurationMillis: 245_000,
        artist: "Blue District",
        release: "Tidal Forms",
      },
    })),
  };
}

function renderDialog(target = definition({ isActive: true })) {
  return renderWithProviders(
    <PlaylistExportDialog opened definition={target} onClose={() => undefined} />,
    { route: "/library/playlists" },
  );
}

describe("snapshot export dialog", () => {
  it("evaluates, pages the complete result and downloads the distinct snapshot schema", async () => {
    const { calls } = mockApi([
      {
        match: (url, init) =>
          init?.method === "POST" &&
          url === `/api/v1/playlists/${definition().id}/evaluations`,
        handle: () =>
          jsonResponse(
            evaluationPage({
              resultCount: 2,
              nextCursor: "page-2",
              items: [evaluationItem()],
            }),
            201,
          ),
      },
      {
        match: (url) =>
          url.startsWith(`/api/v1/playlist-evaluations/${EVALUATION_ID}?`) &&
          url.includes("cursor=page-2"),
        handle: () =>
          jsonResponse(
            evaluationPage({
              resultCount: 2,
              items: [
                evaluationItem({
                  occurrenceId: SECOND_OCCURRENCE,
                  ordinal: 2,
                  title: "Second Track",
                }),
              ],
              nextCursor: null,
            }),
          ),
      },
      {
        match: (url) =>
          url === `/api/v1/playlist-evaluations/${EVALUATION_ID}/snapshot`,
        handle: () => jsonResponse(snapshot()),
      },
      {
        match: (url) =>
          url.startsWith(`/api/v1/playlist-evaluations/${EVALUATION_ID}?`),
        handle: () =>
          jsonResponse(evaluationPage({ resultCount: 2, nextCursor: "page-2" })),
      },
    ]);
    renderDialog();
    await userEvent.click(
      screen.getByRole("button", { name: "Evaluate and download snapshot" }),
    );
    expect(
      await screen.findByText(/Static snapshot of 2 evaluated Tracks downloaded/i),
    ).toBeInTheDocument();
    expect(downloads).toEqual(["Your Favorite Tracks.playlist-snapshot.json"]);
    expect(
      calls.some(
        (call) => call.url === `/api/v1/playlist-evaluations/${EVALUATION_ID}/snapshot`,
      ),
    ).toBe(true);
    expect(calls.some((call) => call.url.includes("/definition"))).toBe(false);
    await waitFor(() => expect(revokeObjectURL).toHaveBeenCalled());
    expectNoUnexpectedDiagnostics();
  });

  it("refuses an incomplete snapshot instead of reporting a complete download", async () => {
    mockApi([
      {
        match: (url, init) => init?.method === "POST" && url.endsWith("/evaluations"),
        handle: () =>
          jsonResponse(evaluationPage({ resultCount: 2, nextCursor: null }), 201),
      },
      {
        match: (url) => url.endsWith("/snapshot"),
        handle: () => jsonResponse(snapshot(1)),
      },
      {
        match: (url) => url.startsWith("/api/v1/playlist-evaluations/"),
        handle: () => jsonResponse(evaluationPage({ resultCount: 2 })),
      },
    ]);
    renderDialog();
    await userEvent.click(
      screen.getByRole("button", { name: "Evaluate and download snapshot" }),
    );
    expect(await screen.findByText(/snapshot was incomplete/i)).toBeInTheDocument();
    expect(downloads).toEqual([]);
  });

  it("blocks an inactive or legacy definition with an explanation", async () => {
    mockApi([]);
    const { unmount } = renderDialog(
      definition({ resultPolicy: null, isActive: true }),
    );
    expect(
      await screen.findByText(/legacy definition has no explicit result policy/i),
    ).toBeInTheDocument();
    expect(
      screen.getByRole("button", { name: "Evaluate and download snapshot" }),
    ).toBeDisabled();
    unmount();
    renderDialog(definition({ isActive: false }));
    expect(await screen.findByText(/definition is inactive/i)).toBeInTheDocument();
    expect(
      screen.getByRole("button", { name: "Evaluate and download snapshot" }),
    ).toBeDisabled();
  });
});
