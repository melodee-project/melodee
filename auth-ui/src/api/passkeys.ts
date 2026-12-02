import { z } from "zod";
import { deleteNoContent, getJson, postJson, putJsonNoContent } from "./client";
import {
  authenticationOptionsSchema,
  registrationOptionsSchema,
  registrationResultSchema,
} from "../features/passkeys/encoding";
import type {
  AuthenticationOptions,
  AuthenticationPayload,
  RegistrationOptions,
  RegistrationPayload,
  RegistrationResult,
} from "../features/passkeys/encoding";
import { browserSessionSchema, passkeySchema, stepUpResultSchema } from "./schemas";
import type { BrowserSession, PasskeySummary, StepUpResult } from "./schemas";

const ENDPOINTS = {
  list: "/api/v1/auth/passkeys",
  registerStart: "/api/v1/auth/passkeys/register/start",
  registerFinish: "/api/v1/auth/passkeys/register/finish",
  signInStart: "/api/v1/auth/passkeys/sign-in/start",
  signInFinish: "/api/v1/auth/passkeys/sign-in/finish",
  stepUpStart: "/api/v1/auth/passkeys/step-up/start",
  stepUpFinish: "/api/v1/auth/passkeys/step-up/finish",
  passkey: (id: string) => `/api/v1/auth/passkeys/${encodeURIComponent(id)}`,
} as const;

export function listPasskeys(signal?: AbortSignal): Promise<PasskeySummary[]> {
  return getJson(ENDPOINTS.list, z.array(passkeySchema), signal);
}

export function startPasskeyRegistration(): Promise<RegistrationOptions> {
  return postJson(ENDPOINTS.registerStart, {}, registrationOptionsSchema);
}

export function finishPasskeyRegistration(
  payload: RegistrationPayload,
): Promise<RegistrationResult> {
  return postJson(ENDPOINTS.registerFinish, payload, registrationResultSchema);
}

/** Discoverable sign-in start. Sets the API's one-time HttpOnly flow cookie. */
export function startPasskeySignIn(
  signal?: AbortSignal,
): Promise<AuthenticationOptions> {
  return getJson(ENDPOINTS.signInStart, authenticationOptionsSchema, signal);
}

/** Finish sign-in. The browser receives only HttpOnly session/CSRF cookies. */
export function finishPasskeySignIn(
  payload: AuthenticationPayload,
): Promise<BrowserSession> {
  return postJson(ENDPOINTS.signInFinish, payload, browserSessionSchema);
}

export function startPasskeyStepUp(): Promise<AuthenticationOptions> {
  return postJson(ENDPOINTS.stepUpStart, {}, authenticationOptionsSchema);
}

export function finishPasskeyStepUp(
  payload: AuthenticationPayload,
): Promise<StepUpResult> {
  return postJson(ENDPOINTS.stepUpFinish, payload, stepUpResultSchema);
}

export function updatePasskeyLabel(id: string, label: string | null): Promise<void> {
  return putJsonNoContent(ENDPOINTS.passkey(id), { label });
}

export function revokePasskey(id: string): Promise<void> {
  return deleteNoContent(ENDPOINTS.passkey(id));
}

export type { AuthenticationPayload, RegistrationPayload, RegistrationResult };
export type { BrowserSession, PasskeySummary, StepUpResult };
