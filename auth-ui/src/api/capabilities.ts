import { ApiError, getJson } from "./client";
import {
  authCapabilitiesSchema,
  isSupportedContract,
  serverLivenessSchema,
} from "./schemas";
import type { AuthCapabilities } from "./schemas";

const ENDPOINTS = {
  authCapabilities: "/api/v1/auth/capabilities",
  /**
   * Public liveness metadata. It carries only `status`, `service` and `version`,
   * and it is the smallest authoritative source for contract negotiation.
   */
  serverLiveness: "/healthz",
} as const;

export interface ServerCapabilities {
  auth: AuthCapabilities;
  contract: {
    version: string;
    major: number;
  };
}

let contractMetadataPromise: Promise<{
  version: string;
  major: number;
}> | null = null;

/**
 * Negotiate contract compatibility from the public liveness document.
 *
 * The 440 KB OpenAPI document remains publicly available (`/api/v1/openapi.json`)
 * for clients that deliberately want it, but the sign-in page must not download
 * it just to read a version string. `/healthz` reports the same release version
 * the API publishes as the OpenAPI `info.version`; both are derived from one
 * package version and the API gate fails on drift.
 */
async function loadContractMetadata(
  signal?: AbortSignal,
): Promise<{ version: string; major: number }> {
  if (!contractMetadataPromise) {
    contractMetadataPromise = getJson(
      ENDPOINTS.serverLiveness,
      serverLivenessSchema,
      signal,
    )
      .then((liveness) => {
        if (!isSupportedContract(liveness.version)) {
          throw new ApiError({
            kind: "contract",
            status: 0,
            code: "unsupported_api_contract",
          });
        }
        return { version: liveness.version, major: 1 };
      })
      .catch((error: unknown) => {
        contractMetadataPromise = null;
        throw error;
      });
  }
  return contractMetadataPromise;
}

/** Test isolation: forget the in-document contract cache. */
export function resetContractDocumentCacheForTests(): void {
  contractMetadataPromise = null;
}

/**
 * Load public capability discovery and verify the served release version before
 * offering any method. `/api/v1/auth/capabilities` is public; `/healthz` is public
 * and tiny. The authenticated `/api/v1/capabilities` operation is deliberately not
 * used from a public sign-in page.
 */
export async function loadServerCapabilities(
  signal?: AbortSignal,
): Promise<ServerCapabilities> {
  const [auth, contract] = await Promise.all([
    getJson(ENDPOINTS.authCapabilities, authCapabilitiesSchema, signal),
    loadContractMetadata(signal),
  ]);
  if (!auth.browserSessions) {
    throw new ApiError({
      kind: "contract",
      status: 0,
      code: "browser_sessions_unsupported",
    });
  }
  return { auth, contract };
}
