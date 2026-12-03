import { describe, expect, it } from "vitest";
import {
  createSessionProtocol,
  INVALIDATION_KEY,
  REFRESH_LOCK_NAME,
  REFRESHED_AT_KEY,
  sessionProtocol,
  SessionCoordinationError,
  type BroadcastChannelLike,
  type SessionProtocolEnvironment,
  type StorageEventLike,
  type StorageLike,
  type WebLocksLike,
} from "./session-protocol";

class FakeStorage implements StorageLike {
  readonly values = new Map<string, string>();
  getItem(key: string): string | null {
    return this.values.get(key) ?? null;
  }
  setItem(key: string, value: string): void {
    this.values.set(key, value);
  }
  removeItem(key: string): void {
    this.values.delete(key);
  }
}

class FakeChannel implements BroadcastChannelLike {
  onmessage: ((event: { data: unknown }) => void) | null = null;
  constructor(
    private readonly channels: Set<FakeChannel>,
    private readonly deliver: (sender: FakeChannel, data: unknown) => void,
  ) {
    this.channels.add(this);
  }
  postMessage(message: unknown): void {
    this.deliver(this, message);
  }
  close(): void {
    this.channels.delete(this);
  }
}

function createFakeLocks(): WebLocksLike & { names: string[] } {
  const names: string[] = [];
  let tail: Promise<unknown> = Promise.resolve();
  return {
    names,
    request<T>(name: string, callback: () => Promise<T>): Promise<T> {
      names.push(name);
      const run = tail.then(callback);
      tail = run.then(
        () => undefined,
        () => undefined,
      );
      return run as Promise<T>;
    },
  };
}

interface Harness {
  environment: SessionProtocolEnvironment;
  storage: FakeStorage;
  lockNames: () => string[];
  emitStorage: (key: string, newValue: string | null) => void;
  channelCount: () => number;
}

/**
 * One harness models the browser: a single same-origin storage area and one
 * BroadcastChannel bus shared by every "document" that creates a protocol.
 */
function createHarness(
  options: {
    locks?: boolean;
    leaseTtlMs?: number;
    leaseWaitMs?: number;
  } = {},
): Harness {
  const storage = new FakeStorage();
  const channels = new Set<FakeChannel>();
  const storageListeners = new Set<(event: StorageEventLike) => void>();
  const locks = options.locks ? createFakeLocks() : null;
  const environment: SessionProtocolEnvironment = {
    storage,
    locks,
    channel: () =>
      new FakeChannel(channels, (sender, data) => {
        for (const channel of channels) {
          if (channel !== sender) channel.onmessage?.({ data });
        }
      }),
    addStorageListener: (listener) => {
      storageListeners.add(listener);
    },
    removeStorageListener: (listener) => {
      storageListeners.delete(listener);
    },
    now: () => Date.now(),
    sleep: (milliseconds) =>
      new Promise((resolve) => {
        setTimeout(resolve, milliseconds);
      }),
    random: () => 0.5,
    leaseWaitMs: options.leaseWaitMs ?? 2_000,
    leaseTtlMs: options.leaseTtlMs ?? 1_000,
    leaseSettleMs: 1,
    leasePollMs: 2,
  };
  return {
    environment,
    storage,
    lockNames: () => (locks ? [...locks.names] : []),
    emitStorage: (key, newValue) => {
      for (const listener of [...storageListeners]) listener({ key, newValue });
    },
    channelCount: () => channels.size,
  };
}

function deferred(): { promise: Promise<void>; release: () => void } {
  let release: () => void = () => undefined;
  const promise = new Promise<void>((resolve) => {
    release = resolve;
  });
  return { promise, release };
}

const NETWORK_LOSS_MESSAGE =
  "the refresh response was lost after the request reached the server";

describe("shared cross-application refresh protocol", () => {
  it("performs one rotation for two same-origin tabs using Web Locks", async () => {
    const harness = createHarness({ locks: true });
    const appAdmin = createSessionProtocol(harness.environment);
    const appAuth = createSessionProtocol(harness.environment);
    const gate = deferred();
    let rotations = 0;
    const operation = async (): Promise<string> => {
      rotations += 1;
      await gate.promise;
      return "rotated";
    };

    const adminRefresh = appAdmin.coordinateRefresh(operation);
    const authRefresh = appAuth.coordinateRefresh(operation);
    await new Promise((resolve) => setTimeout(resolve, 10));
    gate.release();
    const [adminOutcome, authOutcome] = await Promise.all([adminRefresh, authRefresh]);

    expect(rotations).toBe(1);
    expect(
      [adminOutcome.performed, authOutcome.performed].filter(Boolean),
    ).toHaveLength(1);
    expect(harness.lockNames()).toEqual([REFRESH_LOCK_NAME, REFRESH_LOCK_NAME]);
    appAdmin.close();
    appAuth.close();
  });

  it("performs one rotation with Web Locks unavailable (storage lease)", async () => {
    const harness = createHarness({ locks: false });
    const appAdmin = createSessionProtocol(harness.environment);
    const appAuth = createSessionProtocol(harness.environment);
    const gate = deferred();
    let rotations = 0;
    const operation = async (): Promise<string> => {
      rotations += 1;
      await gate.promise;
      return "rotated";
    };

    const adminRefresh = appAdmin.coordinateRefresh(operation);
    const authRefresh = appAuth.coordinateRefresh(operation);
    await new Promise((resolve) => setTimeout(resolve, 10));
    gate.release();
    const outcomes = await Promise.all([adminRefresh, authRefresh]);

    expect(rotations).toBe(1);
    expect(outcomes.filter((outcome) => outcome.performed)).toHaveLength(1);
    expect(harness.storage.getItem("melodee.session.refresh-lease")).toBeNull();
    appAdmin.close();
    appAuth.close();
  });

  it("renews the fallback lease across a response slower than the lease", async () => {
    // The reviewed defect: a 100 ms lease expired while a 250 ms first response
    // was still in flight, so the second document acquired the lease and both
    // rotated the same credential. Renewal keeps ownership for the whole
    // operation.
    const harness = createHarness({
      locks: false,
      leaseTtlMs: 100,
      leaseWaitMs: 2_000,
    });
    const first = createSessionProtocol(harness.environment);
    const second = createSessionProtocol(harness.environment);
    let rotations = 0;
    const slow = async (): Promise<{ rotateAtMillis: number }> => {
      rotations += 1;
      await new Promise((resolve) => setTimeout(resolve, 250));
      return { rotateAtMillis: 900_000 };
    };
    const slowAgain = async (): Promise<{ rotateAtMillis: number }> => {
      rotations += 1;
      await new Promise((resolve) => setTimeout(resolve, 250));
      return { rotateAtMillis: 900_000 };
    };

    const outcomes = await Promise.all([
      first.coordinateRefresh(slow),
      second.coordinateRefresh(slowAgain),
    ]);
    expect(rotations).toBe(1);
    expect(outcomes.filter((outcome) => outcome.performed)).toHaveLength(1);
    expect(harness.storage.getItem("melodee.session.refresh-lease")).toBeNull();
    first.close();
    second.close();
  });

  it("skips a duplicate rotation when the first response is slow", async () => {
    const harness = createHarness({ locks: false });
    const first = createSessionProtocol(harness.environment);
    const second = createSessionProtocol(harness.environment);
    let rotations = 0;
    const slow = async (): Promise<{ rotateAtMillis: number }> => {
      rotations += 1;
      await new Promise((resolve) => setTimeout(resolve, 40));
      return { rotateAtMillis: 900_000 };
    };
    const fast = async (): Promise<{ rotateAtMillis: number }> => {
      rotations += 1;
      return { rotateAtMillis: 1 };
    };

    const slowOutcome = first.coordinateRefresh(slow, (value) => ({
      rotateAtMillis: value.rotateAtMillis,
      sessionExpiresMillis: 1_000_000,
    }));
    // Wait until the first holder has taken the lease, then ask again.
    await new Promise((resolve) => setTimeout(resolve, 10));
    const secondOutcome = second.coordinateRefresh(fast);

    const outcomes = await Promise.all([slowOutcome, secondOutcome]);
    expect(rotations).toBe(1);
    expect(outcomes[0]?.performed).toBe(true);
    expect(outcomes[1]).toEqual({
      performed: false,
      metadata: { rotateAtMillis: 900_000, sessionExpiresMillis: 1_000_000 },
    });
    first.close();
    second.close();
  });

  it("does not record a rotation that completed after an invalidation", async () => {
    const harness = createHarness({ locks: true });
    const admin = createSessionProtocol(harness.environment);
    const auth = createSessionProtocol(harness.environment);
    const gate = deferred();
    const invalidated: string[] = [];
    admin.subscribe((signal) => invalidated.push(signal.reason));

    const pending = admin.coordinateRefresh(async () => {
      await gate.promise;
      return "stale-rotation";
    });
    // Let the lock holder start its request, then sign out from the other
    // application while the refresh response is delayed.
    await new Promise((resolve) => setTimeout(resolve, 10));
    auth.invalidate("signed-out");
    await new Promise((resolve) => setTimeout(resolve, 10));
    gate.release();
    const outcome = await pending;

    expect(outcome.performed).toBe(false);
    expect(harness.storage.getItem(REFRESHED_AT_KEY)).toBeNull();
    expect(invalidated).toContain("signed-out");

    // The next refresh is not skipped by a stale timestamp.
    const next = await admin.coordinateRefresh(async () => "fresh-rotation");
    expect(next.performed).toBe(true);
    admin.close();
    auth.close();
  });

  it("a rejected refresh clears coordination so a later valid refresh works", async () => {
    const harness = createHarness({ locks: true });
    const protocol = createSessionProtocol(harness.environment);
    await expect(
      protocol.coordinateRefresh(async () => {
        throw new Error("401");
      }),
    ).rejects.toThrow("401");
    expect(harness.storage.getItem(REFRESHED_AT_KEY)).toBeNull();
    const recovered = await protocol.coordinateRefresh(async () => "rotated");
    expect(recovered.performed).toBe(true);
    protocol.close();
  });

  it("releases coordination after a lost refresh response and can retry", async () => {
    const harness = createHarness({ locks: false });
    const protocol = createSessionProtocol(harness.environment);
    let attempts = 0;
    const lost = async (): Promise<string> => {
      attempts += 1;
      throw new TypeError(NETWORK_LOSS_MESSAGE);
    };

    await expect(protocol.coordinateRefresh(lost)).rejects.toThrow(
      NETWORK_LOSS_MESSAGE,
    );
    expect(attempts).toBe(1);
    expect(harness.storage.getItem(REFRESHED_AT_KEY)).toBeNull();

    const recovered = await protocol.coordinateRefresh(async () => "rotated");
    expect(recovered.performed).toBe(true);
    expect(harness.storage.getItem(REFRESHED_AT_KEY)).not.toBeNull();
    protocol.close();
  });

  it("fails bounded instead of replaying when coordination cannot be acquired", async () => {
    const harness = createHarness({ locks: false });
    harness.storage.setItem(
      "melodee.session.refresh-lease",
      JSON.stringify({ owner: "another-tab", expiresAt: Date.now() + 60_000 }),
    );
    const protocol = createSessionProtocol({
      ...harness.environment,
      leaseWaitMs: 40,
    });
    let rotations = 0;
    await expect(
      protocol.coordinateRefresh(async () => {
        rotations += 1;
        return "rotated";
      }),
    ).rejects.toBeInstanceOf(SessionCoordinationError);
    expect(rotations).toBe(0);
    protocol.close();
  });
});

describe("shared cross-application invalidation signal", () => {
  it("reaches another application tab without carrying a credential", () => {
    const harness = createHarness();
    const admin = createSessionProtocol(harness.environment);
    const auth = createSessionProtocol(harness.environment);
    const received: unknown[] = [];
    const unsubscribe = auth.subscribe((signal) => received.push(signal));

    admin.invalidate("signed-out");

    expect(received).toEqual([
      { kind: "invalidated", reason: "signed-out", at: expect.any(Number) },
    ]);
    const stored = harness.storage.getItem(INVALIDATION_KEY);
    expect(stored).not.toBeNull();
    const payload = JSON.stringify(received) + String(stored);
    expect(payload).not.toMatch(/cookie|token|bearer|session_id|melodee_session/i);

    unsubscribe();
    admin.close();
    auth.close();
  });

  it("uses storage events when BroadcastChannel is unavailable", () => {
    const harness = createHarness();
    const environment: SessionProtocolEnvironment = {
      ...harness.environment,
      channel: () => null,
    };
    const admin = createSessionProtocol(environment);
    const auth = createSessionProtocol(environment);
    const received: string[] = [];
    const unsubscribe = auth.subscribe((signal) => received.push(signal.reason));

    administerInvalidation(admin, harness);

    expect(received).toEqual(["signed-out"]);
    unsubscribe();
    admin.close();
    auth.close();
  });
  it("shares one protocol instance per document", () => {
    const scope = globalThis as unknown as Record<string, unknown>;
    expect(scope.__melodeeSessionProtocol).toBe(sessionProtocol);
  });
});

function administerInvalidation(
  protocol: ReturnType<typeof createSessionProtocol>,
  harness: Harness,
): void {
  protocol.invalidate("signed-out");
  harness.emitStorage(INVALIDATION_KEY, harness.storage.getItem(INVALIDATION_KEY));
}
