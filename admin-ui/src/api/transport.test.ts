import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { ApiError, describeApiError, isAborted, isUnauthorized } from "./errors";
import {
  deleteNoContent,
  getBlob,
  getJson,
  getText,
  patchJson,
  postBinary,
  postJson,
  postNoContent,
  putJson,
  getReadiness,
} from "./transport";
import { onSessionExpired } from "../shared/session-events";

// The response validators are generated from the contract and are exercised by
// the contract matrix tests; here they are a controllable stub so each transport
// branch can be forced deterministically.
const validateResponse = vi.fn();
vi.mock("./validate", () => ({
  validateResponse: (...args: unknown[]) => validateResponse(...args),
  describeValidationFailure: (failure: unknown) => {
    const f = failure as { path: string; expected: string };
    return `${f.path}: expected ${f.expected}`;
  },
}));

// The cross-tab refresh protocol has its own suite; here a refresh runs the
// operation directly so the transport's retry logic is what is under test.
vi.mock("../shared/session-protocol", () => ({
  sessionProtocol: {
    coordinateRefresh: (operation: () => Promise<unknown>) => operation(),
  },
}));

const jsonResponse = (
  body: unknown,
  status = 200,
  headers: Record<string, string> = {},
) =>
  // A null-body status (204) must not carry a body, not even the text "null".
  new Response(body === null ? null : JSON.stringify(body), {
    status,
    headers: { "Content-Type": "application/json", ...headers },
  });

const fetchMock = vi.fn();

function respondOnce(body: unknown, status = 200, headers?: Record<string, string>) {
  fetchMock.mockResolvedValueOnce(jsonResponse(body, status, headers));
}

beforeEach(() => {
  fetchMock.mockReset();
  vi.stubGlobal("fetch", fetchMock);
  validateResponse.mockReset();
  validateResponse.mockReturnValue([]);
  document.cookie = "melodee_csrf=; expires=Thu, 01 Jan 1970 00:00:00 GMT; path=/";
});

afterEach(() => {
  vi.unstubAllGlobals();
  document.cookie = "melodee_csrf=; expires=Thu, 01 Jan 1970 00:00:00 GMT; path=/";
});

describe("request construction", () => {
  it("sends same-origin credentialed requests with the documented hardening", async () => {
    respondOnce({ ok: true });
    await getJson("operation", "/api/v1/ping");
    const [url, init] = fetchMock.mock.calls[0] as [string, RequestInit];
    expect(url).toBe("/api/v1/ping");
    expect(init.credentials).toBe("include");
    expect(init.redirect).toBe("error");
    expect(init.cache).toBe("no-store");
    expect(init.referrerPolicy).toBe("no-referrer");
    expect((init.headers as Headers).get("Accept")).toBe("application/json");
    // A read never sends a CSRF token.
    expect((init.headers as Headers).get("X-CSRF-Token")).toBeNull();
  });

  it("attaches the double-submit CSRF token to every mutation and not to reads", async () => {
    document.cookie = "melodee_csrf=token-from-cookie; path=/";
    respondOnce({});
    respondOnce({});
    await getJson("operation", "/api/v1/items");
    await postJson("operation", "/api/v1/items", { name: "A" });
    const read = fetchMock.mock.calls[0]![1] as RequestInit;
    const write = fetchMock.mock.calls[1]![1] as RequestInit;
    expect((read.headers as Headers).get("X-CSRF-Token")).toBeNull();
    expect((write.headers as Headers).get("X-CSRF-Token")).toBe("token-from-cookie");
    expect((write.headers as Headers).get("Content-Type")).toBe("application/json");
    expect(write.body).toBe(JSON.stringify({ name: "A" }));
  });

  it("refuses any URL outside the same-origin /api prefix before fetching", async () => {
    for (const url of [
      "https://evil.example/api/v1/x",
      "//evil.example/api",
      "/api/\\evil",
      "/v1/x",
    ]) {
      await expect(getJson("operation", url)).rejects.toMatchObject({
        kind: "contract",
        code: "unsupported_endpoint",
      });
    }
    expect(fetchMock).not.toHaveBeenCalled();
  });

  it("allows the liveness endpoint used by the service-unavailable page", async () => {
    respondOnce({ status: "ok" });
    await expect(getJson("operation", "/healthz")).resolves.toEqual({ status: "ok" });
    expect(fetchMock).toHaveBeenCalledTimes(1);
  });
});

describe("error normalization", () => {
  it("maps an API error body to its stable code, status and request id", async () => {
    respondOnce({ error: { code: "reauthentication_required" } }, 403, {
      "x-request-id": "req-1",
    });
    const error = await getJson("operation", "/api/v1/x").catch((e: unknown) => e);
    expect(error).toBeInstanceOf(ApiError);
    expect(error).toMatchObject({
      kind: "http",
      status: 403,
      code: "reauthentication_required",
      detail: null,
      requestId: "req-1",
    });
  });

  it("preserves error.message as detail for HTTP 400 and deduplicates x-request-id while keeping 500 generic", async () => {
    respondOnce(
      {
        error: {
          code: "invalid_import",
          message:
            "invalid delimited input: no recognized Curation columns in header (Foo)",
        },
      },
      400,
      { "x-request-id": "req-dup, req-dup" },
    );
    const err400 = await getJson("operation", "/api/v1/x").catch((e: unknown) => e);
    expect(err400).toBeInstanceOf(ApiError);
    expect(err400).toMatchObject({
      kind: "http",
      status: 400,
      code: "invalid_import",
      detail: "invalid delimited input: no recognized Curation columns in header (Foo)",
      requestId: "req-dup",
    });
    expect(describeApiError(err400).detail).toBe(
      "invalid delimited input: no recognized Curation columns in header (Foo)",
    );

    respondOnce(
      {
        error: {
          code: "invalid_input",
          message: "the reviewed draft still has document diagnostics",
        },
      },
      422,
    );
    const err422 = await getJson("operation", "/api/v1/x").catch((e: unknown) => e);
    expect(describeApiError(err422).detail).toBe(
      "the reviewed draft still has document diagnostics",
    );

    respondOnce(
      { error: { code: "internal_error", message: "sensitive internal detail" } },
      500,
    );
    const err500 = await getJson("operation", "/api/v1/x").catch((e: unknown) => e);
    expect(describeApiError(err500).detail).not.toContain("sensitive internal detail");
  });

  it("falls back to http_<status> for non-JSON error bodies", async () => {
    fetchMock.mockResolvedValueOnce(
      new Response("<html>bad gateway</html>", { status: 502 }),
    );
    await expect(getJson("operation", "/api/v1/x")).rejects.toMatchObject({
      code: "http_502",
      status: 502,
    });
  });

  it("rejects a success response whose content type is not JSON", async () => {
    fetchMock.mockResolvedValueOnce(
      new Response("plain", { status: 200, headers: { "Content-Type": "text/plain" } }),
    );
    await expect(getJson("operation", "/api/v1/x")).rejects.toMatchObject({
      code: "unexpected_content_type",
    });
  });

  it("rejects a body that violates the registered contract schema", async () => {
    validateResponse.mockReturnValueOnce([{ path: "/id", expected: "string" }]);
    respondOnce({ id: 7 });
    const error = await getJson("operation", "/api/v1/x").catch((e: unknown) => e);
    expect(error).toMatchObject({
      kind: "contract",
      code: "unexpected_response",
      validation: ["/id: expected string"],
    });
    expect(validateResponse).toHaveBeenCalledWith("operation", 200, { id: 7 });
  });

  it("reports a network failure as network_error and an aborted call as aborted", async () => {
    fetchMock.mockRejectedValueOnce(new TypeError("fetch failed"));
    await expect(getJson("operation", "/api/v1/x")).rejects.toMatchObject({
      kind: "network",
      code: "network_error",
    });
    const controller = new AbortController();
    controller.abort();
    fetchMock.mockRejectedValueOnce(new DOMException("aborted", "AbortError"));
    const error = await getJson("operation", "/api/v1/x", controller.signal).catch(
      (e: unknown) => e,
    );
    expect(isAborted(error)).toBe(true);
  });

  it("ignores an over-long or missing request id", async () => {
    respondOnce({ error: { code: "x" } }, 500, { "x-request-id": "r".repeat(129) });
    const error = await getJson("operation", "/api/v1/x").catch((e: unknown) => e);
    expect((error as ApiError).requestId).toBeNull();
  });
});

describe("body-less and binary helpers", () => {
  it("accepts the documented no-content statuses for mutations", async () => {
    for (const status of [200, 201, 202, 204]) {
      respondOnce(null, status);
      await expect(postNoContent("/api/v1/x", { a: 1 })).resolves.toBeUndefined();
    }
    respondOnce(null, 203);
    await expect(postNoContent("/api/v1/x")).rejects.toMatchObject({
      code: "unexpected_response",
    });
    respondOnce(null, 202);
    await expect(deleteNoContent("/api/v1/x")).resolves.toBeUndefined();
    // A JSON-expecting helper does not accept a body-less success: that is a
    // contract failure, not a crash.
    respondOnce(null, 204);
    await expect(putJson("operation", "/api/v1/x", {})).rejects.toMatchObject({
      kind: "contract",
      code: "invalid_json",
    });
  });

  it("returns text for metrics and CSV reads", async () => {
    fetchMock.mockResolvedValueOnce(new Response("melodee_up 1\n", { status: 200 }));
    await expect(getText("/api/v1/metrics")).resolves.toBe("melodee_up 1\n");
  });

  it("sends a raw upload with its content type and reads an image blob", async () => {
    respondOnce({ id: "asset" });
    const file = new Blob([new Uint8Array([1, 2, 3])], { type: "image/png" });
    await postBinary("operation", "/api/v1/artwork", file, "image/png");
    const init = fetchMock.mock.calls[0]![1] as RequestInit;
    expect((init.headers as Headers).get("Content-Type")).toBe("image/png");
    expect(init.body).toBe(file);

    fetchMock.mockResolvedValueOnce(
      new Response(new Uint8Array([1]), { headers: { "Content-Type": "image/webp" } }),
    );
    await expect(getBlob("/api/v1/artwork/1")).resolves.toMatchObject({
      size: 1,
      type: "image/webp",
    });
    fetchMock.mockResolvedValueOnce(
      new Response("{}", { headers: { "Content-Type": "application/json" } }),
    );
    await expect(getBlob("/api/v1/artwork/1")).rejects.toMatchObject({
      code: "unexpected_content_type",
    });
  });

  it("sends PATCH with a JSON body", async () => {
    respondOnce({ ok: true });
    await patchJson("operation", "/api/v1/x", { title: "New" });
    const init = fetchMock.mock.calls[0]![1] as RequestInit;
    expect(init.method).toBe("PATCH");
    expect(init.body).toBe(JSON.stringify({ title: "New" }));
  });
});

describe("unauthorized handling", () => {
  it("refreshes once and retries the original request after a 401", async () => {
    respondOnce({ error: { code: "unauthenticated" } }, 401);
    fetchMock.mockResolvedValueOnce(
      new Response(JSON.stringify({ rotateAtMillis: 1, sessionExpiresMillis: 2 }), {
        status: 200,
        headers: { "Content-Type": "application/json" },
      }),
    );
    respondOnce({ id: "retry" });
    await expect(getJson("operation", "/api/v1/x")).resolves.toEqual({ id: "retry" });
    expect(fetchMock).toHaveBeenCalledTimes(3);
    expect((fetchMock.mock.calls[1] as [string, RequestInit])[0]).toBe(
      "/api/v1/auth/refresh",
    );
  });

  it("reports unauthenticated and notifies the shell only when the refresh itself is rejected", async () => {
    const expired = vi.fn();
    const unsubscribe = onSessionExpired(expired);
    respondOnce({ error: { code: "unauthenticated" } }, 401);
    fetchMock.mockResolvedValueOnce(
      jsonResponse({ error: { code: "unauthenticated" } }, 401),
    );
    const error = await getJson("operation", "/api/v1/x").catch((e: unknown) => e);
    expect(isUnauthorized(error)).toBe(true);
    expect(expired).toHaveBeenCalledTimes(1);
    unsubscribe();
  });

  it("does not claim signed-out when the refresh could not be reached", async () => {
    const expired = vi.fn();
    const unsubscribe = onSessionExpired(expired);
    respondOnce({ error: { code: "unauthenticated" } }, 401);
    fetchMock.mockRejectedValueOnce(new TypeError("offline"));
    await expect(getJson("operation", "/api/v1/x")).rejects.toMatchObject({
      code: "refresh_unavailable",
    });
    expect(expired).toHaveBeenCalledTimes(1);
    expect(fetchMock).toHaveBeenCalledTimes(2);
    unsubscribe();
  });

  it("does not refresh for a second 401 after the retry", async () => {
    respondOnce({ error: { code: "unauthenticated" } }, 401);
    fetchMock.mockResolvedValueOnce(
      jsonResponse({ rotateAtMillis: 1, sessionExpiresMillis: 2 }),
    );
    respondOnce({ error: { code: "unauthenticated" } }, 401);
    await expect(getJson("operation", "/api/v1/x")).rejects.toMatchObject({
      status: 401,
    });
    expect(fetchMock).toHaveBeenCalledTimes(3);
  });
});

describe("readiness", () => {
  it("returns the public readiness document for 200 and 503 and fails otherwise", async () => {
    fetchMock.mockResolvedValueOnce(
      jsonResponse({ status: "degraded", checks: { db: "down" } }, 503),
    );
    await expect(getReadiness()).resolves.toMatchObject({ status: "degraded" });
    fetchMock.mockResolvedValueOnce(jsonResponse({}, 500));
    await expect(getReadiness()).rejects.toThrow("readiness request failed (500)");
  });
});
