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

export const DEFAULT_CONTRACT_DOCUMENT = {
  openapi: "3.1.0",
  info: { version: "1.0.1" },
  "x-melodee-api-major": "1",
};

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
    api?: { version?: string; major?: string | number };
  } = {},
): MockApi {
  const calls: ApiCall[] = [];
  const auth = capabilities(options.auth);
  const contract = {
    ...DEFAULT_CONTRACT_DOCUMENT,
    info: { version: options.api?.version ?? "1.0.1" },
    "x-melodee-api-major":
      options.api?.major ?? DEFAULT_CONTRACT_DOCUMENT["x-melodee-api-major"],
  };
  const fetchMock = vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
    const url = typeof input === "string" ? input : input.toString();
    if (url === "/api/v1/auth/capabilities") return jsonResponse(auth);
    if (url === "/api/v1/openapi.json") return jsonResponse(contract);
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
