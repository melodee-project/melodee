import { useEffect, useRef } from "react";

/**
 * Bounded, visibility-aware automatic refresh.
 *
 * The callback is invoked at most once per interval, never overlaps an
 * in-flight refresh and pauses while the document is hidden. When the document
 * becomes visible again it refreshes only if a full interval elapsed while
 * hidden. The hook is a scheduling convenience; every read it triggers still
 * goes through the normal abort/error handling in `useApiResource`.
 */
export function useAutoRefresh({
  enabled = true,
  intervalSeconds,
  onRefresh,
  paused = false,
}: {
  enabled?: boolean;
  intervalSeconds: number;
  onRefresh: () => void;
  paused?: boolean;
}) {
  const callbackRef = useRef(onRefresh);
  const pausedRef = useRef(paused);

  useEffect(() => {
    callbackRef.current = onRefresh;
  }, [onRefresh]);

  useEffect(() => {
    pausedRef.current = paused;
  }, [paused]);

  useEffect(() => {
    if (!enabled || intervalSeconds <= 0) return;
    const intervalMs = intervalSeconds * 1_000;
    let timer: number | undefined;
    let lastRun = Date.now();

    const schedule = (delayMs = intervalMs) => {
      if (timer !== undefined) window.clearTimeout(timer);
      timer = window.setTimeout(tick, Math.max(0, delayMs));
    };

    const tick = () => {
      const hidden = document.visibilityState === "hidden";
      if (hidden || pausedRef.current) {
        schedule();
        return;
      }
      lastRun = Date.now();
      callbackRef.current();
      schedule();
    };

    const onVisibilityChange = () => {
      if (document.visibilityState === "hidden") {
        if (timer !== undefined) window.clearTimeout(timer);
        timer = undefined;
        return;
      }
      const elapsed = Date.now() - lastRun;
      if (elapsed >= intervalMs) tick();
      else schedule(intervalMs - elapsed);
    };

    document.addEventListener("visibilitychange", onVisibilityChange);
    schedule();

    return () => {
      document.removeEventListener("visibilitychange", onVisibilityChange);
      if (timer !== undefined) window.clearTimeout(timer);
    };
  }, [enabled, intervalSeconds]);
}
