import { z } from "zod";
import { getJson } from "./client";
import { uuid } from "./schemas";

/**
 * `GET /api/v1/auth/principal` — the one authenticated response that supplies
 * the signed-in account identity, its effective capabilities and (for an
 * automation credential) its scopes. The account UI uses it as the single
 * session check; it is not an account-resource read.
 */
export const principalSchema = z.object({
  accountId: uuid,
  displayName: z.string().min(1).max(200),
  status: z.enum(["active", "disabled"]),
  capabilities: z.array(z.string().min(1).max(100)).max(64),
  automationScopes: z.array(z.string().min(1).max(100)).max(64).nullable(),
  authenticatedAtMillis: z.number().int().nonnegative().nullable(),
});

export type Principal = z.infer<typeof principalSchema>;

export function getAuthPrincipal(signal?: AbortSignal): Promise<Principal> {
  return getJson("/api/v1/auth/principal", principalSchema, signal);
}
