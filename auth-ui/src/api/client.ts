import type { z } from "zod";
import { browserSessionSchema } from "./schemas";
import type { BrowserSession } from "./schemas";
import { sessionProtocol } from "../shared/session-protocol";

const API_PREFIX = "/api/v1/";
const REFRESH_URL = "/api/v1/auth/refresh";

/**
 * Explicitly allowlisted public metadata paths outside `/api/v1/`. The liveness
 * document carries only `status`, `service` and `version`; the sign-in page reads
 * it to negotiate contract compatibility without downloading the OpenAPI
 * document. Never add an authenticated path here.
 */
const PUBLIC_METADATA_URLS: ReadonlySet<string> = new Set(["/healthz"]);

export type ApiErrorKind = "http" | "network" | "contract";

export class ApiError extends Error {
  readonly kind: ApiErrorKind;
  readonly status: number;
  readonly code: string;
  readonly requestId: string | null;

  constructor(options: {
    kind: ApiErrorKind;
    status: number;
    code: string;
    requestId?: string | null;
    cause?: unknown;
  }) {
    super(options.code, { cause: options.cause });
    this.name = "ApiError";
    this.kind = options.kind;
    this.status = options.status;
    this.code = options.code;
    this.requestId = options.requestId ?? null;
  }
}

function readCookie(name: string): string | null {
  try {
    const prefix = `${name}=`;
    for (const part of document.cookie.split(";")) {
      const trimmed = part.trim();
      if (trimmed.startsWith(prefix)) return trimmed.slice(prefix.length);
    }
  } catch {
    // A blocked cookie jar simply means no CSRF header. The API remains the
    // authority and will reject the mutation.
  }
  return null;
}

function isUnsafe(method: string): boolean {
  return method !== "GET" && method !== "HEAD";
}

function requestId(response: Response): string | null {
  const value = response.headers.get("x-request-id");
  return value && value.length <= 128 ? value : null;
}

async function readError(response: Response): Promise<{ code: string }> {
  try {
    const body: unknown = await response.json();
    if (
      typeof body === "object" &&
      body !== null &&
      "error" in body &&
      typeof body.error === "object" &&
      body.error !== null
    ) {
      const error = body.error as { code?: unknown };
      if (typeof error.code === "string" && error.code.length <= 200) {
        return { code: error.code };
      }
    }
  } catch {
    // A non-JSON error body is deliberately not surfaced.
  }
  return { code: `http_${response.status}` };
}

async function execute(
  url: string,
  init: RequestInit,
  options: { anonymous?: boolean } = {},
): Promise<Response> {
  if (!url.startsWith(API_PREFIX) && !PUBLIC_METADATA_URLS.has(url)) {
    throw new ApiError({
      kind: "contract",
      status: 0,
      code: "unsupported_endpoint",
    });
  }
  const method = (init.method ?? "GET").toUpperCase();
  const headers = new Headers(init.headers);
  headers.set("Accept", "application/json");
  if (init.body !== undefined) headers.set("Content-Type", "application/json");
  if (isUnsafe(method)) {
    const csrf = readCookie("melodee_csrf");
    if (csrf) headers.set("X-CSRF-Token", csrf);
  }
  let response: Response;
  try {
    response = await fetch(url, {
      ...init,
      method,
      headers,
      // Public reads never attach the browser session. Only documented
      // authenticated operations use the API-owned cookie.
      credentials: options.anonymous ? "omit" : "include",
      redirect: "error",
      cache: "no-store",
      referrerPolicy: "no-referrer",
    });
  } catch (error) {
    throw new ApiError({
      kind: "network",
      status: 0,
      code: "network_error",
      cause: error,
    });
  }
  if (!response.ok) {
    const parsed = await readError(response);
    throw new ApiError({
      kind: "http",
      status: response.status,
      code: parsed.code,
      requestId: requestId(response),
    });
  }
  return response;
}

async function parseJson<T>(response: Response, schema: z.ZodType<T>): Promise<T> {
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
  const parsed = schema.safeParse(body);
  if (!parsed.success) {
    throw new ApiError({
      kind: "contract",
      status: response.status,
      code: "unexpected_response",
      requestId: requestId(response),
    });
  }
  return parsed.data;
}

export async function getJson<T>(
  url: string,
  schema: z.ZodType<T>,
  signal?: AbortSignal,
): Promise<T> {
  const response = await execute(url, {
    method: "GET",
    signal: signal ?? null,
  });
  return parseJson(response, schema);
}

/**
 * Read a documented public resource without sending any credential. Used by the
 * anonymous share recipient route; the API remains the authority for expiry and
 * revocation.
 */
export async function getAnonymousJson<T>(
  url: string,
  schema: z.ZodType<T>,
  signal?: AbortSignal,
): Promise<T> {
  const response = await execute(
    url,
    { method: "GET", signal: signal ?? null },
    { anonymous: true },
  );
  return parseJson(response, schema);
}

export async function postJson<T>(
  url: string,
  body: unknown,
  schema: z.ZodType<T>,
): Promise<T> {
  const response = await execute(url, {
    method: "POST",
    body: JSON.stringify(body),
  });
  return parseJson(response, schema);
}

/** POST with no request body, for the browser cookie refresh endpoint. */
export async function postNoBody<T>(url: string, schema: z.ZodType<T>): Promise<T> {
  const response = await execute(url, { method: "POST" });
  return parseJson(response, schema);
}

/** A successful mutation whose response body is intentionally not read. */
export async function postDiscard(url: string, body?: unknown): Promise<void> {
  const response = await execute(url, {
    method: "POST",
    ...(body === undefined ? {} : { body: JSON.stringify(body) }),
  });
  // Do not buffer the response. The UI never reads reusable credentials from a
  // response body; browser sessions are delivered only as HttpOnly cookies.
  await response.body?.cancel().catch(() => undefined);
}

export async function postNoContent(url: string, body?: unknown): Promise<void> {
  const response = await execute(url, {
    method: "POST",
    ...(body === undefined ? {} : { body: JSON.stringify(body) }),
  });
  if (response.status !== 204 && response.status !== 200) {
    throw new ApiError({
      kind: "contract",
      status: response.status,
      code: "unexpected_response",
      requestId: requestId(response),
    });
  }
  await response.body?.cancel().catch(() => undefined);
}

export async function putJsonNoContent(url: string, body: unknown): Promise<void> {
  const response = await execute(url, {
    method: "PUT",
    body: JSON.stringify(body),
  });
  if (response.status !== 204 && response.status !== 200) {
    throw new ApiError({
      kind: "contract",
      status: response.status,
      code: "unexpected_response",
      requestId: requestId(response),
    });
  }
  await response.body?.cancel().catch(() => undefined);
}

/** DELETE whose successful response carries a JSON body (for example a count). */
export async function deleteJson<T>(url: string, schema: z.ZodType<T>): Promise<T> {
  const response = await execute(url, { method: "DELETE" });
  return parseJson(response, schema);
}

/**
 * DELETE that may answer with a JSON body or `204 No Content`. Some published
 * operations document 204 while the committed implementation returns a small
 * JSON summary; accept either without inventing data.
 */
export async function deleteJsonOrNull<T>(
  url: string,
  schema: z.ZodType<T>,
): Promise<T | null> {
  const response = await execute(url, { method: "DELETE" });
  if (response.status === 204) {
    await response.body?.cancel().catch(() => undefined);
    return null;
  }
  return parseJson(response, schema);
}

export async function deleteNoContent(url: string): Promise<void> {
  const response = await execute(url, { method: "DELETE" });
  if (response.status !== 204 && response.status !== 200) {
    throw new ApiError({
      kind: "contract",
      status: response.status,
      code: "unexpected_response",
      requestId: requestId(response),
    });
  }
  await response.body?.cancel().catch(() => undefined);
}

type SessionListener = (session: BrowserSession) => void;
let sessionListener: SessionListener | null = null;

/**
 * Register the in-memory session observer. It receives only non-secret session
 * metadata (`accountId`, rotation deadline and absolute expiry), never a token.
 */
export function setSessionRefreshListener(listener: SessionListener | null): void {
  sessionListener = listener;
}

let inFlightRefresh: Promise<BrowserSession | null> | null = null;

async function performRefresh(): Promise<BrowserSession> {
  const refreshed = await postNoBody(REFRESH_URL, browserSessionSchema);
  sessionListener?.(refreshed);
  return refreshed;
}

/**
 * Refresh the browser session at most once across every same-origin tab and
 * both applications (the Admin UI shares the cookie jar).
 *
 * The shared protocol uses one Web Lock name and falls back to a bounded
 * same-origin storage lease when Web Locks are unavailable. A caller that finds
 * another tab already rotated the shared cookie skips its own rotation and
 * returns `null`; the cookie is fresh, so the caller's original request can be
 * retried. The server's replay defence is unchanged: an actually replayed
 * credential is still rejected and its family revoked.
 */
export function refreshBrowserSession(): Promise<BrowserSession | null> {
  if (!inFlightRefresh) {
    inFlightRefresh = sessionProtocol
      .coordinateRefresh(performRefresh, (session) => ({
        rotateAtMillis: session.rotateAtMillis,
        sessionExpiresMillis: session.sessionExpiresAtMillis,
      }))
      .then((outcome) => (outcome.performed ? outcome.value : null))
      .finally(() => {
        inFlightRefresh = null;
      });
  }
  return inFlightRefresh;
}

/**
 * Run a protected request with at most one cookie refresh on `401`. A `401`
 * means the API did not authorize the request, so replaying an idempotent read or
 * a mutation cannot duplicate an accepted side effect.
 */
export async function withSessionRetry<T>(operation: () => Promise<T>): Promise<T> {
  try {
    return await operation();
  } catch (error) {
    if (!(error instanceof ApiError) || error.status !== 401) throw error;
    try {
      await refreshBrowserSession();
    } catch {
      throw error;
    }
    return operation();
  }
}

/** A 401 after refresh (or on a public endpoint) means there is no session. */
export function isUnauthorized(error: unknown): boolean {
  return error instanceof ApiError && error.status === 401;
}

/** A 403 `reauthentication_required` asks for a recent-auth step-up. */
export function isReauthenticationRequired(error: unknown): boolean {
  return (
    error instanceof ApiError &&
    error.status === 403 &&
    error.code === "reauthentication_required"
  );
}
