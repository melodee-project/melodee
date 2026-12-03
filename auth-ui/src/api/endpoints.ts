import { z } from "zod";
import { getJson, postJson, postNoContent } from "./client";
import { uuid as uuidSchema } from "./schemas";

const deviceApprovalSchema = z.object({
  accountId: uuidSchema,
  clientId: z.string().min(1).max(200),
  scopes: z.array(z.string().min(1).max(200)).max(64),
  expiresAtMs: z.number().int().positive(),
});

const approvedSchema = z.object({
  scopes: z.array(z.string().min(1).max(200)).max(64),
});

export type DeviceApproval = z.infer<typeof deviceApprovalSchema>;

const ENDPOINTS = {
  deviceApproval: "/api/v1/auth/device/approval",
  deviceApprove: "/api/v1/auth/device/approve",
  deviceDeny: "/api/v1/auth/device/deny",
} as const;

export function lookupDevice(
  userCode: string,
  signal: AbortSignal,
): Promise<DeviceApproval> {
  const query = new URLSearchParams({ userCode });
  return getJson(
    `${ENDPOINTS.deviceApproval}?${query.toString()}`,
    deviceApprovalSchema,
    signal,
  );
}

/**
 * Approve exactly the reviewed grant. The API binds the approval to the client
 * and scope set the consent screen displayed; changing either after review is
 * rejected instead of silently granting the new values.
 */
export async function approveDevice(
  userCode: string,
  clientId: string,
  scopes: readonly string[],
): Promise<string[]> {
  const result = await postJson(
    ENDPOINTS.deviceApprove,
    { userCode, clientId, scopes: [...scopes] },
    approvedSchema,
  );
  return result.scopes;
}

export async function denyDevice(userCode: string): Promise<void> {
  await postNoContent(ENDPOINTS.deviceDeny, { userCode });
}
