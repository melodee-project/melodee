import { vi } from "vitest";
import type { AuthCapabilities } from "../api/schemas";
import { jsonResponse } from "./http";

export const DEFAULT_AUTH_CAPABILITIES: AuthCapabilities = {
  magicLink: { enabled: true },
  recovery: { enabled: true },
  passkey: {
    enabled: true,
    rpId: "localhost",
    origin: "http://localhost:3000",
    protectedStorageWritable: true,
  },
  google: { enabled: true, browserReturnUrl: "/auth/account" },
  browserSessions: true,
  bootstrap: "complete",
};

export const DEFAULT_LIVENESS = {
  status: "ok",
  service: "melodee-api",
  version: "1.0.1",
};

export const DEFAULT_ACCOUNT_ID = "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa";

export const DEFAULT_PRINCIPAL = {
  accountId: DEFAULT_ACCOUNT_ID,
  displayName: "Melodee listener",
  status: "active",
  capabilities: [],
  automationScopes: null,
  authenticatedAtMillis: Date.UTC(2026, 10, 30, 12),
};

export type SessionOverride = "authenticated" | "anonymous" | "disabled";

type AuthOverrides = {
  magicLink?: { enabled?: boolean };
  recovery?: { enabled?: boolean };
  passkey?: Partial<AuthCapabilities["passkey"]>;
  google?: Partial<AuthCapabilities["google"]>;
  browserSessions?: boolean;
  bootstrap?: AuthCapabilities["bootstrap"];
};

export interface ApiCall {
  url: string;
  init: RequestInit | undefined;
}

export type ApiHandler = (
  url: string,
  init: RequestInit | undefined,
) => Response | Promise<Response> | undefined | Promise<Response | undefined>;

export interface MockApi {
  fetchMock: ReturnType<typeof vi.fn>;
  calls: ApiCall[];
}

function capabilities(auth?: AuthOverrides): AuthCapabilities {
  return {
    ...DEFAULT_AUTH_CAPABILITIES,
    ...auth,
    magicLink: { ...DEFAULT_AUTH_CAPABILITIES.magicLink, ...auth?.magicLink },
    recovery: { ...DEFAULT_AUTH_CAPABILITIES.recovery, ...auth?.recovery },
    passkey: { ...DEFAULT_AUTH_CAPABILITIES.passkey, ...auth?.passkey },
    google: { ...DEFAULT_AUTH_CAPABILITIES.google, ...auth?.google },
  };
}

/**
 * Install a deterministic API double. Capability discovery is always answered
 * first so page tests exercise the real capability gating; handlers see only
 * application endpoints and can assert on `calls`.
 */
export function mockApi(
  handler: ApiHandler,
  options: {
    auth?: AuthOverrides;
    api?: { version?: string };
    /** Simulate an unreachable public version probe. */
    failLiveness?: boolean;
    /**
     * Session check result for `GET /api/v1/auth/principal`, which the account
     * and device layouts use as their single session check. Defaults to a
     * signed-in ordinary account.
     */
    session?: SessionOverride;
    /** Override the authenticated principal fields returned by the session check. */
    principal?: {
      displayName?: string;
      capabilities?: string[];
      status?: "active" | "disabled";
    };
    /** Fail the first N principal checks with a transport error. */
    failPrincipalTimes?: number;
  } = {},
): MockApi {
  const calls: ApiCall[] = [];
  const auth = capabilities(options.auth);
  const liveness = {
    ...DEFAULT_LIVENESS,
    version: options.api?.version ?? DEFAULT_LIVENESS.version,
  };
  let principalChecks = 0;
  const fetchMock = vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
    const url = typeof input === "string" ? input : input.toString();
    if (url === "/api/v1/auth/capabilities") return jsonResponse(auth);
    if (url === "/api/v1/auth/principal") {
      if (options.session === "anonymous") return errorResponse(401, "unauthenticated");
      principalChecks += 1;
      if (
        options.failPrincipalTimes !== undefined &&
        principalChecks <= options.failPrincipalTimes
      ) {
        throw new TypeError("principal check unavailable");
      }
      return jsonResponse({
        ...DEFAULT_PRINCIPAL,
        ...options.principal,
        status: options.session === "disabled" ? "disabled" : "active",
      });
    }
    if (url === "/healthz") {
      if (options.failLiveness) throw new TypeError("network down");
      return jsonResponse(liveness);
    }
    calls.push({ url, init });
    const response = await handler(url, init);
    if (!response) throw new Error(`unexpected fetch: ${url}`);
    return response;
  });
  vi.stubGlobal("fetch", fetchMock);
  return { fetchMock, calls };
}

export function errorResponse(
  status: number,
  code: string,
  message = "server detail",
): Response {
  return jsonResponse({ error: { code, message } }, status);
}

export function apiCalls(mock: MockApi): ApiCall[] {
  return mock.calls;
}
