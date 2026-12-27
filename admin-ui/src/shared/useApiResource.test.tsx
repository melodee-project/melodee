import { act, renderHook } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { useApiResource } from "./useApiResource";

function deferred<T>() {
  let resolve!: (value: T) => void;
  let reject!: (reason?: unknown) => void;
  const promise = new Promise<T>((res, rej) => {
    resolve = res;
    reject = rej;
  });
  return { promise, resolve, reject };
}

describe("useApiResource", () => {
  it("clears data synchronously when the key changes by default", async () => {
    const first = deferred<string>();
    let pending = first;

    const { result, rerender } = renderHook(
      ({ key }: { key: string }) => useApiResource(() => pending.promise, key),
      { initialProps: { key: "artist:1" } },
    );

    expect(result.current.status).toBe("loading");
    expect(result.current.data).toBeNull();

    await act(async () => {
      first.resolve("Artist One");
    });

    expect(result.current.status).toBe("ready");
    expect(result.current.data).toBe("Artist One");

    const second = deferred<string>();
    pending = second;
    rerender({ key: "artist:2" });

    expect(result.current.status).toBe("loading");
    expect(result.current.data).toBeNull();
    expect(result.current.refreshing).toBe(false);

    await act(async () => {
      second.resolve("Artist Two");
    });

    expect(result.current.status).toBe("ready");
    expect(result.current.data).toBe("Artist Two");
  });

  it("retains previous data and sets refreshing when keepPreviousData is true", async () => {
    const first = deferred<string>();
    let pending = first;

    const { result, rerender } = renderHook(
      ({ key }: { key: string }) =>
        useApiResource(() => pending.promise, key, { keepPreviousData: true }),
      { initialProps: { key: "curations:all" } },
    );

    await act(async () => {
      first.resolve("All Curations");
    });

    expect(result.current.status).toBe("ready");
    expect(result.current.data).toBe("All Curations");
    expect(result.current.refreshing).toBe(false);

    const second = deferred<string>();
    pending = second;
    rerender({ key: "curations:active" });

    expect(result.current.status).toBe("ready");
    expect(result.current.data).toBe("All Curations");
    expect(result.current.refreshing).toBe(true);

    await act(async () => {
      second.resolve("Active Curations");
    });

    expect(result.current.status).toBe("ready");
    expect(result.current.data).toBe("Active Curations");
    expect(result.current.refreshing).toBe(false);
  });

  it("retains previous data within a scoped identity and resets when that identity changes", async () => {
    const first = deferred<string>();
    let pending = first;

    const { result, rerender } = renderHook(
      ({ curationId, tab }: { curationId: string; tab: string }) =>
        useApiResource(() => pending.promise, `curation-entries:${curationId}:${tab}`, {
          keepPreviousData: curationId,
        }),
      { initialProps: { curationId: "curation-1", tab: "all" } },
    );

    await act(async () => {
      first.resolve("C1 All");
    });

    const second = deferred<string>();
    pending = second;
    rerender({ curationId: "curation-1", tab: "missing" });

    expect(result.current.status).toBe("ready");
    expect(result.current.data).toBe("C1 All");
    expect(result.current.refreshing).toBe(true);

    await act(async () => {
      second.resolve("C1 Missing");
    });

    expect(result.current.data).toBe("C1 Missing");
    expect(result.current.refreshing).toBe(false);

    const third = deferred<string>();
    pending = third;
    rerender({ curationId: "curation-2", tab: "missing" });

    expect(result.current.status).toBe("loading");
    expect(result.current.data).toBeNull();
    expect(result.current.refreshing).toBe(false);

    await act(async () => {
      third.resolve("C2 Missing");
    });

    expect(result.current.status).toBe("ready");
    expect(result.current.data).toBe("C2 Missing");
  });
});
