import { z } from "zod";
import { postDiscard, postJson, postNoContent } from "./client";
import { browserSessionSchema } from "./schemas";
import type { BrowserSession } from "./schemas";

const ENDPOINTS = {
  magicLink: "/api/v1/auth/magic-links",
  magicLinkConfirm: "/api/v1/auth/magic-links/confirm",
  recovery: "/api/v1/auth/recovery",
  recoveryConfirm: "/api/v1/auth/recovery/confirm",
  bootstrap: "/api/v1/auth/bootstrap",
  invitationAccept: "/api/v1/auth/invitations/accept",
  contactVerify: "/api/v1/auth/contacts/verify",
  googleNonce: "/api/v1/auth/google/nonce",
  googleLink: "/api/v1/auth/google/link",
} as const;

/** Same-origin navigation targets for the API-owned Google authorization flows. */
export const GOOGLE_SIGN_IN_START = "/api/v1/auth/google/sign-in/start";
export const GOOGLE_LINK_START = "/api/v1/auth/google/start";

/** Request a neutral sign-in link. The body is intentionally not interpreted. */
export async function requestMagicLink(email: string): Promise<void> {
  await postDiscard(ENDPOINTS.magicLink, { email });
}

/** Consume a magic link deliberately and receive the browser session metadata. */
export function confirmMagicLink(token: string): Promise<BrowserSession> {
  return postJson(ENDPOINTS.magicLinkConfirm, { token }, browserSessionSchema);
}

/** Request a neutral account-recovery link. */
export async function requestRecovery(email: string): Promise<void> {
  await postDiscard(ENDPOINTS.recovery, { email });
}

/**
 * Consume a recovery link deliberately. The API revokes every existing session
 * and issues a fresh browser session, so the UI must warn before this action.
 */
export function confirmRecovery(token: string): Promise<BrowserSession> {
  return postJson(ENDPOINTS.recoveryConfirm, { token }, browserSessionSchema);
}

/** Consume the operator-issued one-time bootstrap challenge exactly once. */
export function completeBootstrap(code: string): Promise<BrowserSession> {
  return postJson(ENDPOINTS.bootstrap, { code }, browserSessionSchema);
}

/**
 * Consume a one-time account-invitation token exactly once. The API returns the
 * same browser-session metadata as every other interactive sign-in method; the
 * UI must only call this after an explicit recipient action.
 */
export function acceptInvitation(token: string): Promise<BrowserSession> {
  return postJson(ENDPOINTS.invitationAccept, { token }, browserSessionSchema);
}

/** Confirm a contact-verification token from the delivered email link. */
export async function verifyContactToken(token: string): Promise<void> {
  await postNoContent(ENDPOINTS.contactVerify, { token });
}

const googleNonceSchema = z.object({
  nonce: z.string().min(16).max(2048),
  expiresAtMillis: z.number().int().positive(),
});
export type GoogleNonce = z.infer<typeof googleNonceSchema>;

export function createGoogleLinkNonce(): Promise<GoogleNonce> {
  return postJson(ENDPOINTS.googleNonce, {}, googleNonceSchema);
}

const linkedIdentitySchema = z.object({
  provider: z.string().min(1).max(64),
  issuer: z.string().min(1).max(2048),
  subject: z.string().min(1).max(2048),
});
export type LinkedIdentity = z.infer<typeof linkedIdentitySchema>;

/**
 * Link a Google identity using a verified Google ID token. The UI never creates
 * an account or links by email; the API verifies signature, issuer, audience and
 * the one-time nonce, and rejects an identity already linked elsewhere.
 */
export function linkGoogleIdentity(idToken: string): Promise<LinkedIdentity> {
  return postJson(ENDPOINTS.googleLink, { idToken }, linkedIdentitySchema);
}
