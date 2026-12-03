import { act, renderHook } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { useAutoRefresh } from "./useAutoRefresh";

function setVisibility(state: "visible" | "hidden") {
  Object.defineProperty(document, "visibilityState", {
    configurable: true,
    get: () => state,
  });
}

describe("useAutoRefresh", () => {
  beforeEach(() => {
    vi.useFakeTimers();
    setVisibility("visible");
  });

  afterEach(() => {
    vi.useRealTimers();
    setVisibility("visible");
  });

  it("refreshes once per configured interval", () => {
    const onRefresh = vi.fn();
    renderHook(() => useAutoRefresh({ intervalSeconds: 60, onRefresh }));

    act(() => {
      vi.advanceTimersByTime(59_000);
    });
    expect(onRefresh).not.toHaveBeenCalled();

    act(() => {
      vi.advanceTimersByTime(1_000);
    });
    expect(onRefresh).toHaveBeenCalledTimes(1);

    act(() => {
      vi.advanceTimersByTime(60_000);
    });
    expect(onRefresh).toHaveBeenCalledTimes(2);
  });

  it("is disabled by zero or a negative interval", () => {
    const onRefresh = vi.fn();
    const { rerender } = renderHook(
      ({ seconds }: { seconds: number }) =>
        useAutoRefresh({ intervalSeconds: seconds, onRefresh }),
      { initialProps: { seconds: 0 } },
    );
    act(() => {
      vi.advanceTimersByTime(600_000);
    });
    expect(onRefresh).not.toHaveBeenCalled();

    rerender({ seconds: -5 });
    act(() => {
      vi.advanceTimersByTime(600_000);
    });
    expect(onRefresh).not.toHaveBeenCalled();
  });

  it("pauses while a refresh is in flight and catches up afterwards", () => {
    const onRefresh = vi.fn();
    const { rerender } = renderHook(
      ({ paused }: { paused: boolean }) =>
        useAutoRefresh({ intervalSeconds: 30, onRefresh, paused }),
      { initialProps: { paused: true } },
    );

    act(() => {
      vi.advanceTimersByTime(90_000);
    });
    expect(onRefresh).not.toHaveBeenCalled();

    rerender({ paused: false });
    act(() => {
      vi.advanceTimersByTime(30_000);
    });
    expect(onRefresh).toHaveBeenCalledTimes(1);
  });

  it("does not refresh while the document is hidden and refreshes on return when due", () => {
    const onRefresh = vi.fn();
    renderHook(() => useAutoRefresh({ intervalSeconds: 30, onRefresh }));

    act(() => {
      setVisibility("hidden");
      document.dispatchEvent(new Event("visibilitychange"));
    });
    act(() => {
      vi.advanceTimersByTime(120_000);
    });
    expect(onRefresh).not.toHaveBeenCalled();

    act(() => {
      setVisibility("visible");
      document.dispatchEvent(new Event("visibilitychange"));
    });
    expect(onRefresh).toHaveBeenCalledTimes(1);
  });
});
