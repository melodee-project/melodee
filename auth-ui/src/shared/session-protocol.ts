/**
 * Shared Melodee cross-application browser session protocol.
 *
 * `admin-ui` and `auth-ui` are separately built applications served on one
 * origin. They share the API-owned HttpOnly cookie jar, so they must coordinate
 * cookie rotation and invalidation with exactly the same rules. A one-sided
 * change would let the two applications race or replay the one-time refresh
 * credential; the API treats replay as theft and revokes the whole session
 * family. This file is intentionally duplicated byte-for-byte in both
 * applications (the repository deliberately has no shared workspace package) and
 * `scripts/check-cross-app.mjs` fails the build when the copies differ. Never
 * edit only one copy.
 *
 * Nothing here reads, stores or transmits a cookie, bearer token, refresh secret
 * or account secret. The only persisted values are non-secret coordination
 * timestamps, a rotating session's non-secret deadline metadata and the reason
 * for an invalidation. The API remains the only authority for the session.
 */

/** One name shared by both applications, or two tabs can rotate concurrently. */
export const REFRESH_LOCK_NAME = "melodee.session.refresh";

/** Same-origin channel name shared by both applications. */
export const INVALIDATION_CHANNEL_NAME = "melodee.session.invalidation";

/** Non-secret coordination keys. Never hold a credential. */
export const REFRESHED_AT_KEY = "melodee.session.refreshed-at";
export const REFRESHED_METADATA_KEY = "melodee.session.refreshed-metadata";
export const INVALIDATION_KEY = "melodee.session.invalidated-at";
const LEASE_KEY = "melodee.session.refresh-lease";

const LEASE_TTL_MS = 5_000;
const LEASE_WAIT_MS = 4_000;
const LEASE_SETTLE_MS = 25;
const LEASE_POLL_MS = 40;

export type SessionInvalidationReason = "signed-out" | "expired" | "unauthorized";

export interface SessionInvalidationSignal {
  kind: "invalidated";
  reason: SessionInvalidationReason;
  at: number;
}

/** Non-secret metadata of the rotated cookie session. There is no token here. */
export interface SessionRefreshMetadata {
  rotateAtMillis: number;
  sessionExpiresMillis: number;
}

export interface RefreshPerformed<T> {
  performed: true;
  value: T;
  metadata: SessionRefreshMetadata | null;
}

export interface RefreshShared {
  performed: false;
  metadata: SessionRefreshMetadata | null;
}

export type RefreshOutcome<T> = RefreshPerformed<T> | RefreshShared;

export interface StorageLike {
  getItem(key: string): string | null;
  setItem(key: string, value: string): void;
  removeItem(key: string): void;
}

export interface WebLocksLike {
  request<T>(name: string, callback: () => Promise<T>): Promise<T>;
}

export interface BroadcastChannelLike {
  postMessage(message: unknown): void;
  close(): void;
  onmessage: ((event: { data: unknown }) => void) | null;
}

export interface StorageEventLike {
  key: string | null;
  newValue: string | null;
}

export interface SessionProtocolEnvironment {
  storage: StorageLike | null;
  locks: WebLocksLike | null;
  channel: () => BroadcastChannelLike | null;
  addStorageListener: (listener: (event: StorageEventLike) => void) => void;
  removeStorageListener: (listener: (event: StorageEventLike) => void) => void;
  now: () => number;
  sleep: (milliseconds: number) => Promise<void>;
  random: () => number;
  /** Bounded wait for the storage-lease fallback; overridable for tests. */
  leaseWaitMs?: number;
  leaseTtlMs?: number;
  leaseSettleMs?: number;
  leasePollMs?: number;
}

export interface SessionProtocol {
  /**
   * Rotate the cookie at most once across every same-origin tab and both
   * applications. The second caller skips its rotation when another tab already
   * refreshed after this caller asked for one; the cookie jar is shared, so the
   * caller's original request can simply be retried.
   */
  coordinateRefresh<T>(
    operation: () => Promise<T>,
    describe?: (value: T) => SessionRefreshMetadata | null,
  ): Promise<RefreshOutcome<T>>;
  /** Last non-secret invalidation timestamp (0 when none was ever recorded). */
  invalidatedAt(): number;
  /** Publish a same-origin invalidation to every other document. */
  invalidate(reason: SessionInvalidationReason): void;
  subscribe(listener: (signal: SessionInvalidationSignal) => void): () => void;
  close(): void;
}

/** Thrown when the fallback coordination cannot be acquired in bounded time. */
export class SessionCoordinationError extends Error {
  constructor() {
    super("cross-tab session refresh coordination is unavailable");
    this.name = "SessionCoordinationError";
  }
}

function resolveDefaultStorage(): StorageLike | null {
  try {
    return typeof window === "undefined" ? null : window.localStorage;
  } catch {
    return null;
  }
}

function resolveDefaultLocks(): WebLocksLike | null {
  try {
    if (typeof navigator === "undefined") return null;
    const locks = navigator.locks;
    return locks && typeof locks.request === "function" ? locks : null;
  } catch {
    return null;
  }
}

function resolveDefaultChannel(): BroadcastChannelLike | null {
  try {
    if (typeof BroadcastChannel === "undefined") return null;
    return new BroadcastChannel(
      INVALIDATION_CHANNEL_NAME,
    ) as unknown as BroadcastChannelLike;
  } catch {
    return null;
  }
}

export function defaultSessionProtocolEnvironment(): SessionProtocolEnvironment {
  const storageHandlers = new Map<
    (event: StorageEventLike) => void,
    (event: StorageEvent) => void
  >();
  return {
    storage: resolveDefaultStorage(),
    locks: resolveDefaultLocks(),
    channel: resolveDefaultChannel,
    addStorageListener: (listener) => {
      if (typeof window === "undefined") return;
      const handler = (event: StorageEvent): void => {
        listener({ key: event.key, newValue: event.newValue });
      };
      storageHandlers.set(listener, handler);
      window.addEventListener("storage", handler);
    },
    removeStorageListener: (listener) => {
      const handler = storageHandlers.get(listener);
      if (!handler) return;
      storageHandlers.delete(listener);
      if (typeof window !== "undefined") {
        window.removeEventListener("storage", handler);
      }
    },
    now: () => Date.now(),
    sleep: (milliseconds) =>
      new Promise((resolve) => {
        setTimeout(resolve, milliseconds);
      }),
    random: () => Math.random(),
  };
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null;
}

function isInvalidationReason(value: unknown): value is SessionInvalidationReason {
  return value === "signed-out" || value === "expired" || value === "unauthorized";
}

export function parseInvalidationSignal(
  raw: string | null,
): SessionInvalidationSignal | null {
  if (!raw) return null;
  try {
    const parsed: unknown = JSON.parse(raw);
    if (!isRecord(parsed)) return null;
    if (parsed.kind !== "invalidated") return null;
    if (!isInvalidationReason(parsed.reason)) return null;
    if (typeof parsed.at !== "number" || !Number.isFinite(parsed.at)) return null;
    return { kind: "invalidated", reason: parsed.reason, at: parsed.at };
  } catch {
    return null;
  }
}

export function parseRefreshMetadata(
  raw: string | null,
): SessionRefreshMetadata | null {
  if (!raw) return null;
  try {
    const parsed: unknown = JSON.parse(raw);
    if (!isRecord(parsed)) return null;
    const { rotateAtMillis, sessionExpiresMillis } = parsed;
    if (
      typeof rotateAtMillis !== "number" ||
      !Number.isFinite(rotateAtMillis) ||
      typeof sessionExpiresMillis !== "number" ||
      !Number.isFinite(sessionExpiresMillis)
    ) {
      return null;
    }
    return { rotateAtMillis, sessionExpiresMillis };
  } catch {
    return null;
  }
}

export function createSessionProtocol(
  environment: SessionProtocolEnvironment = defaultSessionProtocolEnvironment(),
): SessionProtocol {
  const memory = new Map<string, string>();
  const leaseWaitMs = environment.leaseWaitMs ?? LEASE_WAIT_MS;
  const leaseTtlMs = environment.leaseTtlMs ?? LEASE_TTL_MS;
  const leaseSettleMs = environment.leaseSettleMs ?? LEASE_SETTLE_MS;
  const leasePollMs = environment.leasePollMs ?? LEASE_POLL_MS;

  const readValue = (key: string): string | null => {
    try {
      if (environment.storage) return environment.storage.getItem(key);
    } catch {
      // A blocked or full storage area falls back to the in-document map.
    }
    return memory.get(key) ?? null;
  };

  const writeValue = (key: string, value: string): void => {
    memory.set(key, value);
    try {
      environment.storage?.setItem(key, value);
    } catch {
      // The in-memory value still coordinates this document.
    }
  };

  const removeValue = (key: string): void => {
    memory.delete(key);
    try {
      environment.storage?.removeItem(key);
    } catch {
      // Nothing else to clear.
    }
  };

  const readInvalidatedAt = (): number => {
    const signal = parseInvalidationSignal(readValue(INVALIDATION_KEY));
    return signal?.at ?? 0;
  };

  const channelRef: { current: BroadcastChannelLike | null } = { current: null };
  const listeners = new Set<(signal: SessionInvalidationSignal) => void>();
  let lastDeliveredAt = 0;
  let closed = false;

  const ensureChannel = (): BroadcastChannelLike | null => {
    if (channelRef.current) return channelRef.current;
    const channel = environment.channel();
    if (!channel) return null;
    channel.onmessage = (event) => deliver(event.data);
    channelRef.current = channel;
    return channel;
  };

  const deliver = (value: unknown): void => {
    const signal =
      typeof value === "string"
        ? parseInvalidationSignal(value)
        : isRecord(value) &&
            value.kind === "invalidated" &&
            isInvalidationReason(value.reason) &&
            typeof value.at === "number"
          ? ({ kind: "invalidated", reason: value.reason, at: value.at } as const)
          : null;
    if (!signal || signal.at <= lastDeliveredAt) return;
    lastDeliveredAt = signal.at;
    for (const listener of [...listeners]) listener(signal);
  };

  const onStorage = (event: StorageEventLike): void => {
    if (event.key !== INVALIDATION_KEY) return;
    deliver(event.newValue);
  };

  const invalidate = (reason: SessionInvalidationReason): void => {
    const at = Math.max(environment.now(), readInvalidatedAt() + 1);
    const signal: SessionInvalidationSignal = { kind: "invalidated", reason, at };
    writeValue(INVALIDATION_KEY, JSON.stringify(signal));
    lastDeliveredAt = at;
    ensureChannel()?.postMessage(signal);
  };

  const withStorageLease = async <T>(task: () => Promise<T>): Promise<T> => {
    const owner = `${environment.now()}-${Math.floor(environment.random() * 1_000_000_000)}`;
    const deadline = environment.now() + leaseWaitMs;
    for (;;) {
      const now = environment.now();
      const current = parseLease(readValue(LEASE_KEY));
      if (!current || current.expiresAt <= now) {
        writeValue(LEASE_KEY, JSON.stringify({ owner, expiresAt: now + leaseTtlMs }));
        // Let a competing writer land so the last writer can be detected.
        await environment.sleep(
          leaseSettleMs + Math.floor(environment.random() * leaseSettleMs),
        );
        if (parseLease(readValue(LEASE_KEY))?.owner === owner) {
          // A rotation can outlive a fixed lease when the network is slow. Renew
          // ownership for as long as the operation runs so a second document
          // cannot acquire the lease and rotate the same credential again. If
          // renewal loses ownership (for example a suspended tab), fail with a
          // bounded coordination error rather than reporting an outcome that may
          // race another rotation.
          let finished = false;
          let lost = false;
          void (async () => {
            while (!finished) {
              await environment.sleep(Math.max(10, Math.floor(leaseTtlMs / 3)));
              if (finished) return;
              const held = parseLease(readValue(LEASE_KEY));
              if (!held || held.owner !== owner) {
                lost = true;
                return;
              }
              writeValue(
                LEASE_KEY,
                JSON.stringify({
                  owner,
                  expiresAt: environment.now() + leaseTtlMs,
                }),
              );
            }
          })();
          try {
            const result = await task();
            if (lost) throw new SessionCoordinationError();
            return result;
          } finally {
            // Do not await the renewal loop: a fast operation would otherwise be
            // delayed by up to one renewal interval. The flag makes the loop exit
            // before it can write again.
            finished = true;
            if (parseLease(readValue(LEASE_KEY))?.owner === owner) {
              removeValue(LEASE_KEY);
            }
          }
        }
      }
      if (environment.now() >= deadline) throw new SessionCoordinationError();
      await environment.sleep(
        leasePollMs + Math.floor(environment.random() * leasePollMs),
      );
    }
  };

  const coordinateRefresh = async <T>(
    operation: () => Promise<T>,
    describe?: (value: T) => SessionRefreshMetadata | null,
  ): Promise<RefreshOutcome<T>> => {
    const requestedAt = environment.now();
    const run = async (): Promise<RefreshOutcome<T>> => {
      const last = Number(readValue(REFRESHED_AT_KEY));
      if (Number.isFinite(last) && last > 0 && last >= requestedAt) {
        return {
          performed: false,
          metadata: parseRefreshMetadata(readValue(REFRESHED_METADATA_KEY)),
        };
      }
      const invalidationBefore = readInvalidatedAt();
      const value = await operation();
      // A logout, revocation or expiry that landed while the refresh response
      // was in flight must not be recorded as a successful rotation. The cookie
      // may already be revoked by the API; treating this response as fresh would
      // make the next tab skip a legitimate refresh and could resurrect local
      // state from a stale server response.
      if (readInvalidatedAt() > invalidationBefore) {
        return {
          performed: false,
          metadata: parseRefreshMetadata(readValue(REFRESHED_METADATA_KEY)),
        };
      }
      writeValue(REFRESHED_AT_KEY, String(environment.now()));
      const metadata = describe ? describe(value) : null;
      if (metadata) {
        writeValue(REFRESHED_METADATA_KEY, JSON.stringify(metadata));
      }
      return { performed: true, value, metadata };
    };
    if (environment.locks) {
      return environment.locks.request(REFRESH_LOCK_NAME, run);
    }
    return withStorageLease(run);
  };

  const subscribe = (
    listener: (signal: SessionInvalidationSignal) => void,
  ): (() => void) => {
    listeners.add(listener);
    lastDeliveredAt = Math.max(lastDeliveredAt, readInvalidatedAt());
    ensureChannel();
    environment.addStorageListener(onStorage);
    return () => {
      listeners.delete(listener);
      if (listeners.size === 0) {
        environment.removeStorageListener(onStorage);
        channelRef.current?.close();
        channelRef.current = null;
      }
    };
  };

  const close = (): void => {
    if (closed) return;
    closed = true;
    listeners.clear();
    environment.removeStorageListener(onStorage);
    channelRef.current?.close();
    channelRef.current = null;
  };

  return {
    coordinateRefresh,
    invalidatedAt: readInvalidatedAt,
    invalidate,
    subscribe,
    close,
  };
}

interface Lease {
  owner: string;
  expiresAt: number;
}

function parseLease(raw: string | null): Lease | null {
  if (!raw) return null;
  try {
    const parsed: unknown = JSON.parse(raw);
    if (!isRecord(parsed)) return null;
    if (typeof parsed.owner !== "string") return null;
    if (typeof parsed.expiresAt !== "number" || !Number.isFinite(parsed.expiresAt)) {
      return null;
    }
    return { owner: parsed.owner, expiresAt: parsed.expiresAt };
  } catch {
    return null;
  }
}

/** The single protocol instance for this document (and application). */
const SESSION_PROTOCOL_GLOBAL = "__melodeeSessionProtocol";
const globalProtocol = globalThis as unknown as Record<
  string,
  SessionProtocol | undefined
>;
// One protocol instance per document even when a bundler emits the shared module
// in more than one chunk. A duplicated module otherwise owns a separate
// in-flight refresh and Web Lock caller, which was observed to rotate twice.
export const sessionProtocol: SessionProtocol =
  globalProtocol[SESSION_PROTOCOL_GLOBAL] ??
  (globalProtocol[SESSION_PROTOCOL_GLOBAL] = createSessionProtocol());
