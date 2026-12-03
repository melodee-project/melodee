import { afterEach, describe, expect, it, vi } from "vitest";
import { subscribeJobEvents } from "./transport";

type Listener = (event: Event) => void;

class FakeEventSource {
  static instances: FakeEventSource[] = [];
  readonly url: string;
  readonly listeners = new Map<string, Set<Listener>>();
  closed = false;

  constructor(url: string) {
    this.url = url;
    FakeEventSource.instances.push(this);
  }

  addEventListener(type: string, listener: Listener): void {
    const set = this.listeners.get(type) ?? new Set<Listener>();
    set.add(listener);
    this.listeners.set(type, set);
  }

  close(): void {
    this.closed = true;
  }

  emit(type: string, data?: unknown): void {
    for (const listener of [...(this.listeners.get(type) ?? [])]) {
      listener(
        type === "open"
          ? new Event(type)
          : new MessageEvent(type, { data: JSON.stringify(data ?? null) }),
      );
    }
  }
}

function latest(): FakeEventSource {
  const source = FakeEventSource.instances.at(-1);
  if (!source) throw new Error("no EventSource was created");
  return source;
}

afterEach(() => {
  vi.useRealTimers();
  vi.unstubAllGlobals();
  FakeEventSource.instances = [];
});

describe("job event SSE client", () => {
  it("delivers the terminal snapshot and stops reconnecting", () => {
    vi.useFakeTimers();
    vi.stubGlobal("EventSource", FakeEventSource);
    const snapshots: unknown[] = [];
    const terminals: unknown[] = [];
    const errors: number[] = [];
    const handle = subscribeJobEvents("job-1", {
      onOpen: () => undefined,
      onError: () => errors.push(1),
      onSnapshot: (value) => snapshots.push(value),
      onTerminal: (value) => terminals.push(value),
    });
    const source = latest();
    expect(source.url).toBe("/api/v1/admin/jobs/job-1/events");
    source.emit("open");
    source.emit("progress", { id: "job-1", state: "running" });
    source.emit("terminal", { id: "job-1", state: "succeeded" });

    expect(source.closed).toBe(true);
    expect(snapshots).toEqual([
      { id: "job-1", state: "running" },
      { id: "job-1", state: "succeeded" },
    ]);
    expect(terminals).toEqual([{ id: "job-1", state: "succeeded" }]);
    expect(errors).toHaveLength(0);
    vi.advanceTimersByTime(60_000);
    expect(FakeEventSource.instances).toHaveLength(1);
    expect(source.listeners.get("terminal")?.size).toBe(1);
    handle.close();
  });

  it("reconnects with a fresh EventSource after a connection loss", () => {
    vi.useFakeTimers();
    vi.stubGlobal("EventSource", FakeEventSource);
    const snapshots: unknown[] = [];
    const handle = subscribeJobEvents("job-2", {
      onOpen: () => undefined,
      onError: () => undefined,
      onSnapshot: (value) => snapshots.push(value),
    });
    const first = latest();
    first.emit("error");
    expect(first.closed).toBe(true);
    vi.advanceTimersByTime(40_000);
    expect(FakeEventSource.instances).toHaveLength(2);
    const second = latest();
    expect(second).not.toBe(first);
    second.emit("progress", { id: "job-2", state: "running" });
    expect(snapshots).toEqual([{ id: "job-2", state: "running" }]);
    // A late event from the abandoned instance is ignored.
    first.emit("progress", { id: "job-2", state: "stale" });
    expect(snapshots).toHaveLength(1);
    handle.close();
    vi.advanceTimersByTime(60_000);
    expect(FakeEventSource.instances).toHaveLength(2);
  });

  it("bounds repeated failures and stops after disposal", () => {
    vi.useFakeTimers();
    vi.stubGlobal("EventSource", FakeEventSource);
    const errors: number[] = [];
    const handle = subscribeJobEvents("job-3", {
      onOpen: () => undefined,
      onError: () => errors.push(1),
      onSnapshot: () => undefined,
    });
    latest().emit("error");
    vi.advanceTimersByTime(40_000);
    latest().emit("error");
    vi.advanceTimersByTime(40_000);
    expect(errors.length).toBe(2);
    expect(FakeEventSource.instances.length).toBe(3);
    handle.close();
    vi.advanceTimersByTime(120_000);
    expect(FakeEventSource.instances.length).toBe(3);
  });
});
