import { afterEach, describe, expect, it, vi } from "vitest";
import { act, renderHook, waitFor } from "@testing-library/react";
import { jsonResponse, mockApi } from "./testSupport";
import { usePlaylistValidation } from "./usePlaylistValidation";

afterEach(() => {
  vi.unstubAllGlobals();
});

describe("usePlaylistValidation", () => {
  it("discards a stale response and never authorizes a later edited query", async () => {
    let resolveFirst: (value: Response) => void = () => undefined;
    const first = new Promise<Response>((resolve) => {
      resolveFirst = resolve;
    });
    let calls = 0;
    mockApi([
      {
        match: (url, init) => init?.method === "POST" && url === "/api/v1/mql/validate",
        handle: () => {
          calls += 1;
          if (calls === 1) return first;
          return jsonResponse({
            valid: false,
            version: "mql/1",
            nodeCount: null,
            errors: [{ code: "unexpected_token", message: "bad", start: 0, end: 1 }],
          });
        },
      },
    ]);

    const { result, rerender } = renderHook(
      ({ query }: { query: string }) => usePlaylistValidation(query),
      { initialProps: { query: "preference.favorite = true" } },
    );
    await act(async () => {
      void result.current.validateNow();
    });
    rerender({ query: "invalid source" });
    const second = await act(async () => result.current.validateNow());
    expect(second?.valid).toBe(false);
    expect(result.current.currentIsValid).toBe(false);

    resolveFirst(
      jsonResponse({ valid: true, version: "mql/1", nodeCount: 3, errors: [] }),
    );
    await new Promise((resolve) => setTimeout(resolve, 20));
    expect(result.current.validation?.valid).toBe(false);
    expect(result.current.currentIsValid).toBe(false);
  });

  it("debounces validation and reports the current query as valid", async () => {
    const { calls } = mockApi([
      {
        match: (url, init) => init?.method === "POST" && url === "/api/v1/mql/validate",
        handle: () =>
          jsonResponse({ valid: true, version: "mql/1", nodeCount: 3, errors: [] }),
      },
    ]);
    const { result } = renderHook(() => usePlaylistValidation("preference.rating > 0"));
    await waitFor(() => expect(result.current.currentIsValid).toBe(true), {
      timeout: 2000,
    });
    expect(calls.filter((call) => call.url === "/api/v1/mql/validate")).toHaveLength(1);
  });

  it("does not validate an empty predicate", async () => {
    const { calls } = mockApi([]);
    const { result } = renderHook(() => usePlaylistValidation("   "));
    await new Promise((resolve) => setTimeout(resolve, 500));
    expect(result.current.validation).toBeNull();
    expect(calls).toHaveLength(0);
  });
});
