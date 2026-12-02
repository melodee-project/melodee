import { ApiError, getJson } from "./client";
import {
  authCapabilitiesSchema,
  contractDocumentSchema,
  isSupportedContract,
} from "./schemas";
import type { AuthCapabilities } from "./schemas";

const ENDPOINTS = {
  authCapabilities: "/api/v1/auth/capabilities",
  contractDocument: "/api/v1/openapi.json",
} as const;

export interface ServerCapabilities {
  auth: AuthCapabilities;
  contract: {
    version: string;
    major: number;
  };
}

let contractDocumentPromise: Promise<{
  version: string;
  major: number;
}> | null = null;

async function loadContractDocument(): Promise<{ version: string; major: number }> {
  if (!contractDocumentPromise) {
    contractDocumentPromise = getJson(
      ENDPOINTS.contractDocument,
      contractDocumentSchema,
    )
      .then((document) => {
        const rawMajor = document["x-melodee-api-major"] ?? "1";
        const major =
          typeof rawMajor === "number"
            ? rawMajor
            : Number.parseInt(String(rawMajor), 10);
        if (major !== 1 || !isSupportedContract(document.info.version)) {
          throw new ApiError({
            kind: "contract",
            status: 0,
            code: "unsupported_api_contract",
          });
        }
        return { version: document.info.version, major };
      })
      .catch((error: unknown) => {
        contractDocumentPromise = null;
        throw error;
      });
  }
  return contractDocumentPromise;
}

/** Test isolation: forget the in-document contract cache. */
export function resetContractDocumentCacheForTests(): void {
  contractDocumentPromise = null;
}

/**
 * Load public capability discovery and verify the published contract version
 * before offering any method. `/api/v1/auth/capabilities` is public; the served
 * OpenAPI document is also public and is the authoritative version signal. The
 * authenticated `/api/v1/capabilities` operation is deliberately not used from a
 * public sign-in page.
 */
export async function loadServerCapabilities(
  signal?: AbortSignal,
): Promise<ServerCapabilities> {
  const [auth, contract] = await Promise.all([
    getJson(ENDPOINTS.authCapabilities, authCapabilitiesSchema, signal),
    loadContractDocument(),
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
