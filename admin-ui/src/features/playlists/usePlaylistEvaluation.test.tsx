import { afterEach, describe, expect, it, vi } from "vitest";
import { act, renderHook, waitFor } from "@testing-library/react";
import {
  emptyResponse,
  EVALUATION_ID,
  evaluationPage,
  jsonResponse,
  mockApi,
  PLAYLIST_ID,
} from "./testSupport";
import { usePlaylistEvaluation } from "./usePlaylistEvaluation";

afterEach(() => {
  vi.unstubAllGlobals();
});

describe("usePlaylistEvaluation", () => {
  it("starts a saved evaluation and pages on the same evaluation id", async () => {
    const { calls } = mockApi([
      {
        match: (url, init) => init?.method === "POST" && url.endsWith("/evaluations"),
        handle: () =>
          jsonResponse(
            evaluationPage({
              nextCursor: "page-2",
              resultCount: 2,
              items: [evaluationPage().items[0]!],
            }),
            201,
          ),
      },
      {
        match: (url, init) =>
          (init?.method ?? "GET") === "GET" &&
          url.startsWith(`/api/v1/playlist-evaluations/${EVALUATION_ID}?`),
        handle: (url) =>
          jsonResponse(
            url.includes("cursor=page-2")
              ? evaluationPage({
                  resultCount: 2,
                  items: [
                    {
                      ...evaluationPage().items[0]!,
                      occurrenceId: "77777777-7777-4777-8777-777777777777",
                      ordinal: 2,
                    },
                  ],
                  nextCursor: null,
                })
              : evaluationPage({ resultCount: 2, nextCursor: "page-2" }),
          ),
      },
    ]);
    const { result } = renderHook(() => usePlaylistEvaluation());
    await act(async () => {
      await result.current.startSaved({
        playlistId: PLAYLIST_ID,
        revision: 3,
      });
    });
    await waitFor(() => expect(result.current.status).toBe("ready"));
    expect(result.current.page?.evaluationId).toBe(EVALUATION_ID);
    expect(result.current.canNext).toBe(true);

    act(() => result.current.next());
    await waitFor(() => expect(result.current.page?.items[0]?.ordinal).toBe(2));
    expect(result.current.canPrevious).toBe(true);
    const pageCall = calls.find((call) =>
      call.url.startsWith(`/api/v1/playlist-evaluations/${EVALUATION_ID}?`),
    );
    expect(pageCall?.url).toContain("cursor=page-2");

    act(() => result.current.previous());
    await waitFor(() => expect(result.current.page?.items[0]?.ordinal).toBe(1));
  });

  it("refreshes by cancelling the old session and starting a new one", async () => {
    let started = 0;
    const { calls } = mockApi([
      {
        match: (url, init) => init?.method === "POST" && url.endsWith("/evaluations"),
        handle: () => {
          started += 1;
          return jsonResponse(
            evaluationPage({
              evaluationId:
                started === 1 ? EVALUATION_ID : "88888888-8888-4888-8888-888888888888",
            }),
            201,
          );
        },
      },
      {
        match: (url) => url.startsWith("/api/v1/playlist-evaluations/"),
        handle: () => emptyResponse(204),
      },
    ]);
    const { result } = renderHook(() => usePlaylistEvaluation());
    await act(async () => {
      await result.current.startSaved({ playlistId: PLAYLIST_ID, revision: 3 });
    });
    await waitFor(() => expect(result.current.status).toBe("ready"));
    await act(async () => {
      await result.current.refresh();
    });
    await waitFor(() =>
      expect(result.current.page?.evaluationId).toBe(
        "88888888-8888-4888-8888-888888888888",
      ),
    );
    expect(
      calls.some(
        (call) =>
          call.init?.method === "DELETE" &&
          call.url === `/api/v1/playlist-evaluations/${EVALUATION_ID}`,
      ),
    ).toBe(true);
    expect(started).toBe(2);
  });

  it("keeps the page and requires an explicit refresh after expiry invalidation", async () => {
    mockApi([
      {
        match: (url, init) => init?.method === "POST" && url.endsWith("/evaluations"),
        handle: () => jsonResponse(evaluationPage({ nextCursor: "next" }), 201),
      },
      {
        match: (url) =>
          url.startsWith(`/api/v1/playlist-evaluations/${EVALUATION_ID}?`),
        handle: () =>
          jsonResponse(
            { error: { code: "evaluation_expired", message: "expired" } },
            410,
          ),
      },
      {
        match: (url) => url.startsWith("/api/v1/playlist-evaluations/"),
        handle: () => emptyResponse(204),
      },
    ]);
    const { result } = renderHook(() => usePlaylistEvaluation());
    await act(async () => {
      await result.current.startSaved({ playlistId: PLAYLIST_ID, revision: 3 });
    });
    await waitFor(() => expect(result.current.status).toBe("ready"));
    act(() => result.current.next());
    await waitFor(() => expect(result.current.status).toBe("invalidated"));
    expect(result.current.page?.evaluationId).toBe(EVALUATION_ID);
    expect(result.current.invalidation?.code).toBe("evaluation_expired");
    expect(result.current.error).toBeNull();
  });

  it("surfaces a legacy policy start failure as an invalidation, not an empty result", async () => {
    mockApi([
      {
        match: (url, init) => init?.method === "POST" && url.endsWith("/evaluations"),
        handle: () =>
          jsonResponse(
            { error: { code: "result_policy_required", message: "no policy" } },
            409,
          ),
      },
    ]);
    const { result } = renderHook(() => usePlaylistEvaluation());
    await act(async () => {
      await result.current.startSaved({ playlistId: PLAYLIST_ID, revision: 3 });
    });
    await waitFor(() => expect(result.current.status).toBe("invalidated"));
    expect(result.current.invalidation?.title).toMatch(/result policy/i);
  });

  it("cancels the owned evaluation and aborts on unmount", async () => {
    const { calls } = mockApi([
      {
        match: (url, init) => init?.method === "POST" && url.endsWith("/evaluations"),
        handle: () => jsonResponse(evaluationPage(), 201),
      },
      {
        match: (url) => url.startsWith("/api/v1/playlist-evaluations/"),
        handle: () => emptyResponse(204),
      },
    ]);
    const { result, unmount } = renderHook(() => usePlaylistEvaluation());
    await act(async () => {
      await result.current.startSaved({ playlistId: PLAYLIST_ID, revision: 3 });
    });
    await waitFor(() => expect(result.current.status).toBe("ready"));
    unmount();
    await waitFor(() =>
      expect(
        calls.some(
          (call) =>
            call.init?.method === "DELETE" &&
            call.url === `/api/v1/playlist-evaluations/${EVALUATION_ID}`,
        ),
      ).toBe(true),
    );
  });
});
