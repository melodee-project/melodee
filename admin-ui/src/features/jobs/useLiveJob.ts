/* eslint-disable react-hooks/set-state-in-effect -- starting, clearing and reconnecting an external SSE subscription is the synchronisation this hook exists for. */
import { useEffect, useState } from "react";
import { getJob } from "../../api/endpoints";
import { subscribeJobEvents } from "../../api/transport";
import type { JobSnapshot } from "../../api/types";

export type LiveConnection = "idle" | "connecting" | "live" | "disconnected";

function isSnapshot(value: unknown): value is JobSnapshot {
  if (typeof value !== "object" || value === null) return false;
  const record = value as Record<string, unknown>;
  return (
    typeof record.id === "string" &&
    typeof record.kind === "string" &&
    typeof record.state === "string" &&
    typeof record.cancelRequested === "boolean"
  );
}

/**
 * Subscribe to the selected job's documented `progress` SSE event. The stream is
 * opened only for the selected job and closed on selection change or unmount.
 * When the stream reports an error, a bounded 10-second GET fallback reads the
 * current snapshot; the UI never invents progression while disconnected.
 */
export function useLiveJob(jobId: string | null) {
  const [snapshot, setSnapshot] = useState<JobSnapshot | null>(null);
  const [connection, setConnection] = useState<LiveConnection>("idle");
  const [lastEventAt, setLastEventAt] = useState<number | null>(null);

  useEffect(() => {
    if (!jobId) {
      // Clearing a subscription's state when it is deselected is the external
      // synchronisation this effect exists for.
      setSnapshot(null);
      setConnection("idle");
      setLastEventAt(null);
      return;
    }
    // Starting an external SSE subscription necessarily resets the stream state.
    setConnection("connecting");
    setSnapshot(null);
    let disposed = false;
    let timer: number | undefined;
    const poll = async () => {
      try {
        const next = await getJob(jobId);
        if (!disposed) {
          setSnapshot(next);
          setLastEventAt(Date.now());
        }
      } catch {
        // A failed fallback read leaves the disconnect state visible.
      }
      if (!disposed) timer = window.setTimeout(poll, 10_000);
    };
    const handle = subscribeJobEvents(jobId, {
      onOpen: () => {
        if (disposed) return;
        setConnection("live");
        if (timer !== undefined) {
          window.clearTimeout(timer);
          timer = undefined;
        }
      },
      onError: () => {
        if (disposed) return;
        setConnection("disconnected");
        if (timer === undefined) timer = window.setTimeout(poll, 10_000);
      },
      onSnapshot: (value) => {
        if (disposed) return;
        if (isSnapshot(value)) {
          setSnapshot(value);
          setLastEventAt(Date.now());
        } else {
          setConnection("disconnected");
        }
      },
      onTerminal: () => {
        if (disposed) return;
        // The terminal event is the final authoritative snapshot. Stop the GET
        // fallback and reconnection: the stream is complete.
        setConnection("live");
        if (timer !== undefined) {
          window.clearTimeout(timer);
          timer = undefined;
        }
      },
    });
    return () => {
      disposed = true;
      handle.close();
      if (timer !== undefined) window.clearTimeout(timer);
    };
  }, [jobId]);

  return { snapshot, connection, lastEventAt };
}
