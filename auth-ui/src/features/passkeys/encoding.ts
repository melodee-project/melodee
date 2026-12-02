import { z } from "zod";
import { ApiError } from "../../api/client";

const B64URL = /^[A-Za-z0-9_-]+={0,2}$/;

const base64Url = z.string().min(1).max(4096).regex(B64URL);
const credentialDescriptor = z.object({
  type: z.literal("public-key"),
  id: base64Url,
  transports: z.array(z.string().min(1).max(32)).optional(),
});
const parameter = z.object({
  type: z.literal("public-key"),
  alg: z.number().int(),
});

export const registrationOptionsSchema = z.object({
  challenge: base64Url,
  rp: z.object({
    id: z.string().min(1).max(253),
    name: z.string().min(1).max(200),
  }),
  user: z.object({
    id: base64Url,
    name: z.string().min(1).max(320),
    displayName: z.string().min(1).max(200),
  }),
  pubKeyCredParams: z.array(parameter).min(1).max(20),
  excludeCredentials: z.array(credentialDescriptor).max(100).optional(),
  timeout: z.number().int().positive().max(600_000),
  authenticatorSelection: z.object({
    authenticatorAttachment: z.enum(["platform", "cross-platform"]).optional(),
    residentKey: z.enum(["discouraged", "preferred", "required"]).optional(),
    userVerification: z.enum(["discouraged", "preferred", "required"]),
  }),
  attestation: z.enum(["none", "indirect", "direct", "enterprise"]),
});

export const authenticationOptionsSchema = z.object({
  challenge: base64Url,
  rpId: z.string().min(1).max(253),
  timeout: z.number().int().positive().max(600_000),
  allowCredentials: z.array(credentialDescriptor).max(100).optional(),
  userVerification: z.enum(["discouraged", "preferred", "required"]),
});

export type RegistrationOptions = z.infer<typeof registrationOptionsSchema>;
export type AuthenticationOptions = z.infer<typeof authenticationOptionsSchema>;

const registrationResultSchema = z.object({
  id: z
    .string()
    .regex(
      /^[0-9a-f]{8}-[0-9a-f]{4}-[1-8][0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/i,
    ),
  credentialId: z.string().min(8).max(512),
  signCount: z.number().int().nonnegative(),
  backedUp: z.boolean(),
});
export type RegistrationResult = z.infer<typeof registrationResultSchema>;

export { registrationResultSchema };

export function isWebAuthnSupported(): boolean {
  return (
    typeof window !== "undefined" &&
    "PublicKeyCredential" in window &&
    typeof navigator.credentials?.create === "function" &&
    typeof navigator.credentials?.get === "function"
  );
}

export function b64urlToBytes(value: string): ArrayBuffer {
  const normalized = value.replace(/-/g, "+").replace(/_/g, "/");
  const padded = normalized.padEnd(
    normalized.length + ((4 - (normalized.length % 4)) % 4),
    "=",
  );
  let binary: string;
  try {
    binary = window.atob(padded);
  } catch {
    throw new ApiError({
      kind: "contract",
      status: 0,
      code: "invalid_base64url",
    });
  }
  const bytes = new Uint8Array(binary.length);
  for (let index = 0; index < binary.length; index += 1) {
    bytes[index] = binary.charCodeAt(index);
  }
  return bytes.buffer;
}

export function bytesToB64url(value: ArrayBuffer | Uint8Array): string {
  const bytes = value instanceof Uint8Array ? value : new Uint8Array(value);
  let binary = "";
  for (const byte of bytes) binary += String.fromCharCode(byte);
  return window
    .btoa(binary)
    .replace(/\+/g, "-")
    .replace(/\//g, "_")
    .replace(/=+$/g, "");
}

export function toCreationOptions(
  payload: RegistrationOptions,
): PublicKeyCredentialCreationOptions {
  const authenticatorSelection: AuthenticatorSelectionCriteria = {
    userVerification: payload.authenticatorSelection.userVerification,
  };
  if (payload.authenticatorSelection.authenticatorAttachment) {
    authenticatorSelection.authenticatorAttachment =
      payload.authenticatorSelection.authenticatorAttachment;
  }
  if (payload.authenticatorSelection.residentKey) {
    authenticatorSelection.residentKey = payload.authenticatorSelection.residentKey;
  }
  return {
    challenge: b64urlToBytes(payload.challenge),
    rp: payload.rp,
    user: {
      id: b64urlToBytes(payload.user.id),
      name: payload.user.name,
      displayName: payload.user.displayName,
    },
    pubKeyCredParams: payload.pubKeyCredParams,
    timeout: payload.timeout,
    attestation: payload.attestation,
    authenticatorSelection,
    ...(payload.excludeCredentials && payload.excludeCredentials.length > 0
      ? {
          excludeCredentials: payload.excludeCredentials.map((credential) => ({
            type: credential.type,
            id: b64urlToBytes(credential.id),
            ...(credential.transports
              ? { transports: credential.transports as AuthenticatorTransport[] }
              : {}),
          })),
        }
      : {}),
  };
}

export function toRequestOptions(
  payload: AuthenticationOptions,
): PublicKeyCredentialRequestOptions {
  return {
    challenge: b64urlToBytes(payload.challenge),
    rpId: payload.rpId,
    timeout: payload.timeout,
    userVerification: payload.userVerification,
    ...(payload.allowCredentials && payload.allowCredentials.length > 0
      ? {
          allowCredentials: payload.allowCredentials.map((credential) => ({
            type: credential.type,
            id: b64urlToBytes(credential.id),
            ...(credential.transports
              ? { transports: credential.transports as AuthenticatorTransport[] }
              : {}),
          })),
        }
      : {}),
  };
}

export interface RegistrationPayload {
  id: string;
  transports: string[];
  attestationObject: string;
  clientDataJSON: string;
}

export interface AuthenticationPayload {
  id: string;
  authenticatorData: string;
  signature: string;
  clientDataJSON: string;
  userHandle?: string;
}

export function serializeRegistrationCredential(
  credential: Credential | null,
): RegistrationPayload | null {
  if (!credential || credential.type !== "public-key") return null;
  const publicKey = credential as PublicKeyCredential;
  const response = publicKey.response as AuthenticatorAttestationResponse;
  if (!response || !("attestationObject" in response)) {
    throw new ApiError({ kind: "contract", status: 0, code: "unexpected_credential" });
  }
  return {
    id: bytesToB64url(b64urlToBytes(publicKey.id)),
    transports: response.getTransports?.() ?? [],
    attestationObject: bytesToB64url(response.attestationObject),
    clientDataJSON: bytesToB64url(response.clientDataJSON),
  };
}

export function serializeAssertionCredential(
  credential: Credential | null,
): AuthenticationPayload | null {
  if (!credential || credential.type !== "public-key") return null;
  const publicKey = credential as PublicKeyCredential;
  const response = publicKey.response as AuthenticatorAssertionResponse;
  if (!response || !("authenticatorData" in response)) {
    throw new ApiError({ kind: "contract", status: 0, code: "unexpected_credential" });
  }
  return {
    id: bytesToB64url(b64urlToBytes(publicKey.id)),
    authenticatorData: bytesToB64url(response.authenticatorData),
    signature: bytesToB64url(response.signature),
    clientDataJSON: bytesToB64url(response.clientDataJSON),
    ...(response.userHandle ? { userHandle: bytesToB64url(response.userHandle) } : {}),
  };
}
