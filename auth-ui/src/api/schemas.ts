import { z } from "zod";

/**
 * Runtime validators for the small browser surface of the Melodee native API.
 *
 * The generated OpenAPI types in `schema.d.ts` are the contract reference; these
 * Zod schemas validate the exact response shapes the UI consumes at the network
 * boundary. Unknown response fields are ignored deliberately so additive MINOR
 * changes remain compatible, while missing required fields fail closed.
 */

export const UUID_PATTERN =
  /^[0-9a-f]{8}-[0-9a-f]{4}-[1-8][0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/i;

export const uuid = z.string().regex(UUID_PATTERN);
export const millis = z.number().int().nonnegative();
export const optionalMillis = z.number().int().nonnegative().nullable().optional();

export const browserSessionSchema = z.object({
  accountId: uuid,
  rotateAtMillis: millis,
  sessionExpiresAtMillis: millis,
});
export type BrowserSession = z.infer<typeof browserSessionSchema>;

export const methodCapabilitySchema = z.object({
  enabled: z.boolean(),
});

export const passkeyCapabilitySchema = z.object({
  enabled: z.boolean(),
  rpId: z.string().min(1).max(253).nullable().optional(),
  origin: z.string().min(1).max(2048).nullable().optional(),
  protectedStorageWritable: z.boolean(),
});

export const googleCapabilitySchema = z.object({
  enabled: z.boolean(),
  browserReturnUrl: z.string().min(1).max(2048).nullable().optional(),
});

export const authCapabilitiesSchema = z.object({
  magicLink: methodCapabilitySchema,
  recovery: methodCapabilitySchema,
  passkey: passkeyCapabilitySchema,
  google: googleCapabilitySchema,
  browserSessions: z.boolean(),
  bootstrap: z.enum(["uninitialized", "pending", "complete", "unknown"]),
});
export type AuthCapabilities = z.infer<typeof authCapabilitiesSchema>;

export const contractDocumentSchema = z.object({
  openapi: z.string().min(1).max(16),
  info: z.object({
    version: z.string().min(1).max(32),
  }),
  "x-melodee-api-major": z.union([z.string(), z.number()]).optional(),
});
export type ContractDocument = z.infer<typeof contractDocumentSchema>;

export const automationScopeSchema = z.enum([
  "catalog.read",
  "catalog.favorite.write",
  "playback.report",
  "reporting.read",
  "operations.read",
  "operations.write",
  "catalog.admin.read",
  "catalog.admin.write",
]);
export type AutomationScope = z.infer<typeof automationScopeSchema>;

export const contactSchema = z.object({
  id: uuid,
  email: z.string().min(3).max(320),
  verified: z.boolean(),
});
export type Contact = z.infer<typeof contactSchema>;

export const identitySchema = z.object({
  id: uuid,
  provider: z.string().min(1).max(64),
  issuer: z.string().min(1).max(2048),
  subject: z.string().min(1).max(2048),
  linkedAtMillis: millis,
});
export type Identity = z.infer<typeof identitySchema>;

export const sessionSchema = z.object({
  id: uuid,
  method: z.string().min(1).max(64),
  issuedAtMillis: millis,
  rotateAtMillis: millis,
  absoluteExpiryMillis: millis,
  current: z.boolean(),
});
export type AccountSession = z.infer<typeof sessionSchema>;

export const revokedCountSchema = z.object({
  revoked: z.number().int().nonnegative(),
});

export const passkeySchema = z.object({
  id: uuid,
  label: z.string().max(100).nullable().optional(),
  createdAtMillis: millis,
  lastUsedAtMillis: optionalMillis,
  signCount: z.number().int().nonnegative(),
  transports: z.string().max(256).nullable(),
  backedUp: z.boolean(),
});
export type PasskeySummary = z.infer<typeof passkeySchema>;

export const automationTokenSchema = z.object({
  id: uuid,
  name: z.string().min(1).max(200),
  purpose: z.string().min(1).max(500),
  scopes: z.array(automationScopeSchema).max(32),
  expiresAtMillis: millis,
  revoked: z.boolean(),
  lastUsedAtMillis: optionalMillis,
});
export type AutomationToken = z.infer<typeof automationTokenSchema>;

export const automationTokenIssuedSchema = z.object({
  id: uuid,
  token: z.string().min(16).max(512),
  scopes: z.array(automationScopeSchema).max(32),
  expiresAtMillis: millis,
});
export type AutomationTokenIssued = z.infer<typeof automationTokenIssuedSchema>;

export const compatibilityProtocolSchema = z.enum(["subsonic", "jellyfin"]);
export type CompatibilityProtocol = z.infer<typeof compatibilityProtocolSchema>;

export const compatibilityCredentialSchema = z.object({
  id: uuid,
  protocol: z.string().min(1).max(64),
  label: z.string().min(1).max(100),
  createdAtMillis: millis,
  lastUsedMillis: optionalMillis,
  revoked: z.boolean(),
});
export type CompatibilityCredential = z.infer<typeof compatibilityCredentialSchema>;

export const compatibilityCredentialListSchema = z.object({
  items: z.array(compatibilityCredentialSchema),
});

export const compatibilityCredentialCreatedSchema = z.object({
  id: uuid,
  protocol: z.string().min(1).max(64),
  label: z.string().min(1).max(100),
  username: z.string().min(1).max(320),
  secret: z.string().min(16).max(512),
  createdAtMillis: millis,
});
export type CompatibilityCredentialCreated = z.infer<
  typeof compatibilityCredentialCreatedSchema
>;

export const stepUpResultSchema = z.object({
  authenticatedAtMillis: z.number().int().positive(),
  userVerified: z.boolean(),
});
export type StepUpResult = z.infer<typeof stepUpResultSchema>;

export const acceptedSchema = z.object({
  status: z.string().min(1).max(64),
});

/** Parse a strict MAJOR.MINOR.PATCH version. */
export function parseContractVersion(
  value: string,
): { major: number; minor: number; patch: number } | null {
  const match = /^(\d+)\.(\d+)\.(\d+)$/.exec(value.trim());
  if (!match?.[1] || !match[2] || !match[3]) return null;
  const major = Number.parseInt(match[1], 10);
  const minor = Number.parseInt(match[2], 10);
  const patch = Number.parseInt(match[3], 10);
  if (![major, minor, patch].every(Number.isSafeInteger)) return null;
  return { major, minor, patch };
}

/** Supported API contract: official 1.0.x baseline through the v1 major. */
export function isSupportedContract(version: string): boolean {
  const parsed = parseContractVersion(version);
  if (!parsed) return false;
  if (parsed.major !== 1) return false;
  return parsed.minor > 0 || parsed.patch >= 0;
}
