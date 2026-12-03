import { z } from "zod";
import { deleteJsonOrNull, deleteNoContent, getJson, postJson } from "./client";
import {
  acceptedSchema,
  automationTokenIssuedSchema,
  automationTokenSchema,
  compatibilityCredentialCreatedSchema,
  compatibilityCredentialListSchema,
  contactSchema,
  identitySchema,
  revokedCountSchema,
  sessionSchema,
} from "./schemas";
import type {
  AccountSession,
  AutomationScope,
  AutomationToken,
  AutomationTokenIssued,
  CompatibilityCredential,
  CompatibilityCredentialCreated,
  CompatibilityProtocol,
  Contact,
  Identity,
} from "./schemas";

const ENDPOINTS = {
  contacts: "/api/v1/auth/contacts",
  contact: (id: string) => `/api/v1/auth/contacts/${encodeURIComponent(id)}`,
  identities: "/api/v1/auth/identities",
  identity: (id: string) => `/api/v1/auth/identities/${encodeURIComponent(id)}`,
  sessions: "/api/v1/auth/sessions",
  session: (id: string) => `/api/v1/auth/sessions/${encodeURIComponent(id)}`,
  automationTokens: "/api/v1/auth/automation-tokens",
  automationToken: (id: string) =>
    `/api/v1/auth/automation-tokens/${encodeURIComponent(id)}`,
  compatibilityCredentials: "/api/v1/auth/compatibility-credentials",
  compatibilityCredential: (id: string) =>
    `/api/v1/auth/compatibility-credentials/${encodeURIComponent(id)}`,
} as const;

// ---------------------------------------------------------------------------
// Verified contacts
// ---------------------------------------------------------------------------

export function listContacts(signal?: AbortSignal): Promise<Contact[]> {
  return getJson(ENDPOINTS.contacts, z.array(contactSchema), signal);
}

/** Enroll an additional contact. The API requires recent authentication. */
export async function enrollContact(email: string): Promise<void> {
  await postJson(ENDPOINTS.contacts, { email }, acceptedSchema);
}

/**
 * Retire one of this account's contacts. The API requires a recent
 * authentication, invalidates pending one-time links for the contact and refuses
 * to remove the last usable sign-in/recovery path.
 */
export function retireContact(id: string): Promise<void> {
  return deleteNoContent(ENDPOINTS.contact(id));
}

// ---------------------------------------------------------------------------
// Linked external identities
// ---------------------------------------------------------------------------

export function listIdentities(signal?: AbortSignal): Promise<Identity[]> {
  return getJson(ENDPOINTS.identities, z.array(identitySchema), signal);
}

/** Unlink an identity. The API enforces recent auth and last-usable-path. */
export function unlinkIdentity(id: string): Promise<void> {
  return deleteNoContent(ENDPOINTS.identity(id));
}

// ---------------------------------------------------------------------------
// Active interactive sessions
// ---------------------------------------------------------------------------

export function listSessions(signal?: AbortSignal): Promise<AccountSession[]> {
  return getJson(ENDPOINTS.sessions, z.array(sessionSchema), signal);
}

export function revokeSession(id: string): Promise<void> {
  return deleteNoContent(ENDPOINTS.session(id));
}

/**
 * `DELETE /api/v1/auth/sessions` revokes every other session family and returns
 * `{"revoked":n}` in the committed API source. Read the count when present; it is
 * informational and never used for authorization.
 */
export async function revokeOtherSessionFamilies(): Promise<number> {
  const body = await deleteJsonOrNull(ENDPOINTS.sessions, revokedCountSchema);
  return body?.revoked ?? 0;
}

// ---------------------------------------------------------------------------
// Scoped automation credentials
// ---------------------------------------------------------------------------

export function listAutomationTokens(signal?: AbortSignal): Promise<AutomationToken[]> {
  return getJson(ENDPOINTS.automationTokens, z.array(automationTokenSchema), signal);
}

export interface AutomationTokenRequest {
  name: string;
  purpose: string;
  expiresAtMillis: number;
  scopes: AutomationScope[];
}

export function issueAutomationToken(
  request: AutomationTokenRequest,
): Promise<AutomationTokenIssued> {
  return postJson(ENDPOINTS.automationTokens, request, automationTokenIssuedSchema);
}

export function revokeAutomationToken(id: string): Promise<void> {
  return deleteNoContent(ENDPOINTS.automationToken(id));
}

// ---------------------------------------------------------------------------
// OpenSubsonic / Jellyfin compatibility credentials
// ---------------------------------------------------------------------------

export async function listCompatibilityCredentials(
  protocol: CompatibilityProtocol | null,
  signal?: AbortSignal,
): Promise<CompatibilityCredential[]> {
  const query = protocol ? `?protocol=${encodeURIComponent(protocol)}` : "";
  const body = await getJson(
    `${ENDPOINTS.compatibilityCredentials}${query}`,
    compatibilityCredentialListSchema,
    signal,
  );
  return body.items;
}

export function createCompatibilityCredential(
  protocol: CompatibilityProtocol,
  label: string,
): Promise<CompatibilityCredentialCreated> {
  return postJson(
    ENDPOINTS.compatibilityCredentials,
    { protocol, label },
    compatibilityCredentialCreatedSchema,
  );
}

export function revokeCompatibilityCredential(id: string): Promise<void> {
  return deleteNoContent(ENDPOINTS.compatibilityCredential(id));
}

export type {
  AccountSession,
  AutomationScope,
  AutomationToken,
  AutomationTokenIssued,
  CompatibilityCredential,
  CompatibilityCredentialCreated,
  CompatibilityProtocol,
  Contact,
  Identity,
};
export { AUTOMATION_SCOPES } from "./schemas";
