import { ApiError } from "./errors";
import { describeValidationFailure, validateResponse } from "./validate";
import { emitSessionExpired } from "../shared/session-events";
import {
  sessionProtocol,
  type SessionRefreshMetadata,
} from "../shared/session-protocol";

const API_PREFIX = "/api/";
const REFRESH_URL = "/api/v1/auth/refresh";
const CSRF_COOKIE = "melodee_csrf";
const CSRF_HEADER = "X-CSRF-Token";
const MAX_REQUEST_ID = 128;
const MAX_ERROR_DETAIL = 500;

export type HttpMethod = "GET" | "POST" | "PUT" | "PATCH" | "DELETE";

function readCookie(name: string): string | null {
  try {
    const prefix = `${name}=`;
    for (const part of document.cookie.split(";")) {
      const trimmed = part.trim();
      if (trimmed.startsWith(prefix)) return trimmed.slice(prefix.length);
    }
  } catch {
    // No cookie jar means no CSRF header; the API remains authoritative.
  }
  return null;
}

function requestId(response: Response): string | null {
  const raw = response.headers.get("x-request-id");
  if (!raw) return null;
  const unique = Array.from(
    new Set(
      raw
        .split(",")
        .map((part) => part.trim())
        .filter(Boolean),
    ),
  ).join(", ");
  return unique && unique.length <= MAX_REQUEST_ID ? unique : null;
}

async function readErrorPayload(
  response: Response,
): Promise<{ code: string; detail: string | null }> {
  try {
    const body: unknown = await response.json();
    if (
      typeof body === "object" &&
      body !== null &&
      "error" in body &&
      typeof body.error === "object" &&
      body.error !== null
    ) {
      const errObj = body.error as { code?: unknown; message?: unknown };
      const code =
        typeof errObj.code === "string" && errObj.code.length <= 200
          ? errObj.code
          : `http_${response.status}`;
      const rawMessage =
        typeof errObj.message === "string" ? errObj.message.trim() : "";
      const detail =
        rawMessage.length > 0
          ? rawMessage.length > MAX_ERROR_DETAIL
            ? `${rawMessage.slice(0, MAX_ERROR_DETAIL - 1)}…`
            : rawMessage
          : null;
      return { code, detail };
    }
  } catch {
    // Non-JSON error bodies are intentionally not surfaced.
  }
  return { code: `http_${response.status}`, detail: null };
}

function assertAllowedUrl(url: string): void {
  if (!url.startsWith(API_PREFIX) && url !== "/healthz") {
    throw new ApiError({
      kind: "contract",
      status: 0,
      code: "unsupported_endpoint",
    });
  }
  if (url.startsWith("//") || url.includes("\\")) {
    throw new ApiError({ kind: "contract", status: 0, code: "unsupported_endpoint" });
  }
}

async function execute(
  method: HttpMethod,
  url: string,
  options: {
    body?: BodyInit | undefined;
    signal?: AbortSignal | undefined;
    headers?: Record<string, string>;
    onUnauthorizedRefresh: boolean;
  },
): Promise<Response> {
  assertAllowedUrl(url);
  const headers = new Headers(options.headers);
  headers.set("Accept", "application/json");
  if (
    options.body !== undefined &&
    !headers.has("Content-Type") &&
    !(options.body instanceof FormData)
  ) {
    headers.set("Content-Type", "application/json");
  }
  if (method !== "GET") {
    const csrf = readCookie(CSRF_COOKIE);
    if (csrf) headers.set(CSRF_HEADER, csrf);
  }
  let response: Response;
  try {
    response = await fetch(url, {
      method,
      headers,
      credentials: "include",
      redirect: "error",
      cache: "no-store",
      referrerPolicy: "no-referrer",
      body: options.body ?? null,
      signal: options.signal ?? null,
    });
  } catch (error) {
    if (options.signal?.aborted) {
      throw new ApiError({ kind: "aborted", status: 0, code: "aborted", cause: error });
    }
    throw new ApiError({
      kind: "network",
      status: 0,
      code: "network_error",
      cause: error,
    });
  }
  if (response.status === 401 && options.onUnauthorizedRefresh) {
    try {
      await refreshSession();
    } catch (refreshError) {
      // Local private state is cleared either way (fail closed), but the caller
      // is told the truth: only a rejected refresh proves the session invalid.
      // A network failure or a coordination timeout means the server
      // revocation is unconfirmed and must not be reported as signed out.
      emitSessionExpired();
      if (refreshError instanceof ApiError && refreshError.status === 401) {
        throw new ApiError({
          kind: "http",
          status: 401,
          code: "unauthenticated",
          requestId: requestId(response),
        });
      }
      throw refreshError instanceof ApiError
        ? refreshError
        : new ApiError({
            kind: "network",
            status: 0,
            code: "refresh_unavailable",
            requestId: requestId(response),
            cause: refreshError,
          });
    }
    return execute(method, url, { ...options, onUnauthorizedRefresh: false });
  }
  if (response.status === 401) emitSessionExpired();
  return response;
}

async function ensureOk(response: Response): Promise<Response> {
  if (response.ok) return response;
  const { code, detail } = await readErrorPayload(response);
  throw new ApiError({
    kind: "http",
    status: response.status,
    code,
    detail,
    requestId: requestId(response),
  });
}

async function readJson(response: Response, operationId: string): Promise<unknown> {
  const contentType = response.headers.get("content-type") ?? "";
  if (!contentType.toLowerCase().includes("application/json")) {
    throw new ApiError({
      kind: "contract",
      status: response.status,
      code: "unexpected_content_type",
      requestId: requestId(response),
    });
  }
  let body: unknown;
  try {
    body = await response.json();
  } catch (error) {
    throw new ApiError({
      kind: "contract",
      status: response.status,
      code: "invalid_json",
      requestId: requestId(response),
      cause: error,
    });
  }
  const failures = validateResponse(operationId, response.status, body);
  if (failures.length > 0) {
    throw new ApiError({
      kind: "contract",
      status: response.status,
      code: "unexpected_response",
      requestId: requestId(response),
      validation: failures.map(describeValidationFailure),
    });
  }
  return body;
}

/** Read a documented JSON response. The registered contract schema is enforced. */
/** Public readiness document; 503 still carries dependency detail for operators. */
export type Readiness = {
  status: string;
  checks?: Record<string, string>;
};

export async function getReadiness(signal?: AbortSignal): Promise<Readiness> {
  const response = await fetch("/readyz", {
    signal,
    credentials: "same-origin",
    headers: { accept: "application/json" },
  });
  if (response.status !== 200 && response.status !== 503) {
    throw new Error(`readiness request failed (${response.status})`);
  }
  return (await response.json()) as Readiness;
}

export async function getJson<T>(
  operationId: string,
  url: string,
  signal?: AbortSignal,
): Promise<T> {
  const response = await ensureOk(
    await execute("GET", url, {
      signal,
      onUnauthorizedRefresh: true,
    }),
  );
  return (await readJson(response, operationId)) as T;
}

/** Read a text response (Prometheus metrics, CSV export, OpenAPI document). */
export async function getText(url: string, signal?: AbortSignal): Promise<string> {
  const response = await ensureOk(
    await execute("GET", url, { signal, onUnauthorizedRefresh: true }),
  );
  try {
    return await response.text();
  } catch (error) {
    throw new ApiError({
      kind: "contract",
      status: response.status,
      code: "invalid_text",
      requestId: requestId(response),
      cause: error,
    });
  }
}

export async function postJson<T>(
  operationId: string,
  url: string,
  body: unknown,
  options: { signal?: AbortSignal; headers?: Record<string, string> } = {},
): Promise<T> {
  const response = await ensureOk(
    await execute("POST", url, {
      body: JSON.stringify(body),
      signal: options.signal,
      headers: options.headers,
      onUnauthorizedRefresh: true,
    }),
  );
  return (await readJson(response, operationId)) as T;
}

/** POST whose published contract has no request body. */
export async function postJsonNoBody<T>(operationId: string, url: string): Promise<T> {
  const response = await ensureOk(
    await execute("POST", url, { onUnauthorizedRefresh: true }),
  );
  return (await readJson(response, operationId)) as T;
}

export async function putJson<T>(
  operationId: string,
  url: string,
  body: unknown,
): Promise<T> {
  const response = await ensureOk(
    await execute("PUT", url, {
      body: JSON.stringify(body),
      onUnauthorizedRefresh: true,
    }),
  );
  return (await readJson(response, operationId)) as T;
}

export async function patchJson<T>(
  operationId: string,
  url: string,
  body: unknown,
): Promise<T> {
  const response = await ensureOk(
    await execute("PATCH", url, {
      body: JSON.stringify(body),
      onUnauthorizedRefresh: true,
    }),
  );
  return (await readJson(response, operationId)) as T;
}

/** A mutation whose success carries no body (204, or 200/201/202 with no body).
 * Accepts the documented response-code drift recorded in `contract-gaps.md`. */
export async function postNoContent(url: string, body?: unknown): Promise<void> {
  const response = await ensureOk(
    await execute("POST", url, {
      ...(body === undefined ? {} : { body: JSON.stringify(body) }),
      onUnauthorizedRefresh: true,
    }),
  );
  if (![200, 201, 202, 204].includes(response.status)) {
    throw new ApiError({
      kind: "contract",
      status: response.status,
      code: "unexpected_response",
      requestId: requestId(response),
    });
  }
  await response.body?.cancel().catch(() => undefined);
}

export async function putNoContent(url: string, body?: unknown): Promise<void> {
  const response = await ensureOk(
    await execute("PUT", url, {
      ...(body === undefined ? {} : { body: JSON.stringify(body) }),
      onUnauthorizedRefresh: true,
    }),
  );
  if (![200, 201, 204].includes(response.status)) {
    throw new ApiError({
      kind: "contract",
      status: response.status,
      code: "unexpected_response",
      requestId: requestId(response),
    });
  }
  await response.body?.cancel().catch(() => undefined);
}

export async function deleteNoContent(url: string): Promise<void> {
  const response = await ensureOk(
    await execute("DELETE", url, { onUnauthorizedRefresh: true }),
  );
  if (![200, 202, 204].includes(response.status)) {
    throw new ApiError({
      kind: "contract",
      status: response.status,
      code: "unexpected_response",
      requestId: requestId(response),
    });
  }
  await response.body?.cancel().catch(() => undefined);
}

/** DELETE where the implementation returns a small JSON summary. */
export async function deleteJson<T>(operationId: string, url: string): Promise<T> {
  const response = await ensureOk(
    await execute("DELETE", url, { onUnauthorizedRefresh: true }),
  );
  return (await readJson(response, operationId)) as T;
}

/** Raw single-file upload. Catalog artwork also accepts image/webp bytes. */
export async function postBinary<T>(
  operationId: string,
  url: string,
  file: Blob,
  contentType: string,
): Promise<T> {
  const response = await ensureOk(
    await execute("POST", url, {
      body: file,
      headers: { "Content-Type": contentType },
      onUnauthorizedRefresh: true,
    }),
  );
  return (await readJson(response, operationId)) as T;
}

/** POST a multipart form. The browser supplies the multipart boundary; no
 * JSON content type is added. Used only for bounded sidecar inspection. */
export async function postForm<T>(
  operationId: string,
  url: string,
  form: FormData,
  signal?: AbortSignal,
): Promise<T> {
  const response = await ensureOk(
    await execute("POST", url, {
      body: form,
      signal,
      onUnauthorizedRefresh: true,
    }),
  );
  return (await readJson(response, operationId)) as T;
}

/** Fetch an artwork derivative as a Blob. This is the only binary read; artwork
 * bytes are never stored in application state beyond a revocable object URL. */
export async function getBlob(url: string, signal?: AbortSignal): Promise<Blob> {
  assertAllowedUrl(url);
  const response = await ensureOk(
    await execute("GET", url, { signal, onUnauthorizedRefresh: true }),
  );
  const contentType = response.headers.get("content-type") ?? "";
  if (!contentType.startsWith("image/")) {
    throw new ApiError({
      kind: "contract",
      status: response.status,
      code: "unexpected_content_type",
      requestId: requestId(response),
    });
  }
  return response.blob();
}

// ---------------------------------------------------------------------------
// Browser session
// ---------------------------------------------------------------------------

export type SessionMetadata = {
  accountId?: string;
  rotationDeadline?: number;
  absoluteExpiry?: number;
};

let inFlightRefresh: Promise<void> | null = null;

function readSessionMetadata(body: unknown): SessionRefreshMetadata | null {
  if (typeof body !== "object" || body === null) return null;
  const record = body as Record<string, unknown>;
  const rotateAtMillis = record.rotateAtMillis;
  const sessionExpiresMillis = record.sessionExpiresMillis;
  if (
    typeof rotateAtMillis !== "number" ||
    !Number.isFinite(rotateAtMillis) ||
    typeof sessionExpiresMillis !== "number" ||
    !Number.isFinite(sessionExpiresMillis)
  ) {
    return null;
  }
  return { rotateAtMillis, sessionExpiresMillis };
}

async function performRefresh(): Promise<SessionRefreshMetadata | null> {
  const refreshHeaders: Record<string, string> = { Accept: "application/json" };
  // The API requires double-submit CSRF proof for cookie-authenticated refresh.
  const csrf = readCookie(CSRF_COOKIE);
  if (csrf) refreshHeaders[CSRF_HEADER] = csrf;
  const response = await fetch(REFRESH_URL, {
    method: "POST",
    credentials: "include",
    redirect: "error",
    cache: "no-store",
    referrerPolicy: "no-referrer",
    headers: refreshHeaders,
  });
  if (!response.ok) {
    throw new ApiError({
      kind: "http",
      status: response.status,
      code: "refresh_failed",
      requestId: requestId(response),
    });
  }
  // The browser refresh rotates HttpOnly cookies. The body carries only
  // non-secret rotation metadata; no browser bearer is exposed. The metadata is
  // shared with the other application through the session protocol so it never
  // rotates the same cookie twice.
  const contentType = response.headers.get("content-type") ?? "";
  if (!contentType.toLowerCase().includes("application/json")) {
    await response.body?.cancel().catch(() => undefined);
    return null;
  }
  try {
    return readSessionMetadata(await response.json());
  } catch {
    return null;
  }
}

/**
 * Refresh the browser session once across every same-origin tab and both
 * applications. The shared protocol uses the one shared Web Lock name, falls
 * back to a bounded same-origin storage lease when Web Locks are unavailable,
 * and skips a second rotation when another tab already refreshed after this
 * tab asked for one. The server's replay defence is unchanged. A refresh never
 * stores a token.
 */
export function refreshSession(): Promise<void> {
  if (!inFlightRefresh) {
    inFlightRefresh = sessionProtocol
      .coordinateRefresh(performRefresh, (metadata) => metadata)
      .then(() => undefined)
      .finally(() => {
        inFlightRefresh = null;
      });
  }
  return inFlightRefresh;
}

export type SseHandle = { close: () => void };

/**
 * Subscribe to the documented job progress SSE stream. EventSource is bound to
 * the same origin and sends the HttpOnly cookie automatically. Reconnection uses
 * bounded exponential backoff; no progress is inferred when disconnected.
 */
export function subscribeJobEvents(
  jobId: string,
  handlers: {
    onSnapshot: (data: unknown) => void;
    onOpen: () => void;
    onError: () => void;
    onTerminal?: (data: unknown) => void;
  },
): SseHandle {
  const encoded = encodeURIComponent(jobId);
  const url = `/api/v1/admin/jobs/${encoded}/events`;
  let closed = false;
  let terminated = false;
  let attempts = 0;
  let retryTimer: number | null = null;
  let source: EventSource | null = null;

  const clearRetry = () => {
    if (retryTimer !== null) {
      window.clearTimeout(retryTimer);
      retryTimer = null;
    }
  };

  const detach = () => {
    const current = source;
    source = null;
    current?.close();
  };

  const connect = () => {
    if (closed || terminated) return;
    // A fresh EventSource per attempt: a closed instance never reconnects and
    // retains its listeners, so reusing it silently stops delivering events.
    const current = new EventSource(url);
    source = current;
    current.addEventListener("open", () => {
      if (source !== current) return;
      attempts = 0;
      handlers.onOpen();
    });
    current.addEventListener("progress", (event: Event) => {
      if (source !== current || !(event instanceof MessageEvent)) return;
      try {
        handlers.onSnapshot(JSON.parse(String(event.data)));
      } catch {
        handlers.onError();
      }
    });
    current.addEventListener("terminal", (event: Event) => {
      if (source !== current) return;
      let parsed: unknown;
      try {
        parsed = event instanceof MessageEvent ? JSON.parse(String(event.data)) : null;
      } catch {
        parsed = null;
      }
      terminated = true;
      detach();
      handlers.onSnapshot(parsed);
      handlers.onTerminal?.(parsed);
    });
    current.addEventListener("error", () => {
      if (source !== current || closed || terminated) return;
      handlers.onError();
      detach();
      attempts += 1;
      const base = Math.min(30_000, 1_000 * 2 ** Math.min(attempts, 5));
      const jitter = Math.floor(base * 0.2 * Math.random());
      retryTimer = window.setTimeout(() => {
        retryTimer = null;
        connect();
      }, base + jitter);
    });
  };
  connect();

  return {
    close: () => {
      closed = true;
      clearRetry();
      detach();
    },
  };
}
