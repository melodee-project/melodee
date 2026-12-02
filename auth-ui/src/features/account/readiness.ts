/**
 * First-run durable sign-in and recovery readiness.
 *
 * The API reports installation bootstrap state and method availability, and the
 * account endpoints report which credentials actually exist. This module joins
 * those authoritative facts for display only; it never decides authorization,
 * recovery eligibility or whether a session may be issued.
 */

export interface SignInReadinessInput {
  readonly verifiedContacts: number;
  readonly passkeys: number;
  readonly identities: number;
  readonly emailEnabled: boolean;
  readonly recoveryEnabled: boolean;
  readonly passkeyEnabled: boolean;
  readonly passkeyStorageWritable: boolean;
  readonly googleBrowserEnabled: boolean;
}

export type SignInReadinessPhase =
  "bootstrap_in_progress" | "durable_no_recovery" | "recoverable";

export interface SignInReadiness {
  readonly phase: SignInReadinessPhase;
  readonly durableMethods: readonly string[];
  readonly hasDurableMethod: boolean;
  readonly hasRecoveryPath: boolean;
  readonly passkeyOnly: boolean;
  readonly emailStatus: string;
  readonly passkeyStatus: string;
  readonly recoveryStatus: string;
  /** Actionable server/operator prerequisites; null when the step is ready. */
  readonly mailPrerequisite: string | null;
  readonly passkeyPrerequisite: string | null;
}

function plural(count: number, singular: string, pluralForm: string): string {
  return `${count} ${count === 1 ? singular : pluralForm}`;
}

export function describeSignInReadiness(input: SignInReadinessInput): SignInReadiness {
  const emailDurable = input.emailEnabled && input.verifiedContacts > 0;
  const passkeyDurable = input.passkeyEnabled && input.passkeys > 0;
  const googleDurable = input.googleBrowserEnabled && input.identities > 0;

  const durableMethods: string[] = [];
  if (emailDurable) durableMethods.push("verified email sign-in");
  if (passkeyDurable) durableMethods.push("passkey sign-in");
  if (googleDurable) durableMethods.push("Google sign-in");

  const hasDurableMethod = durableMethods.length > 0;
  const hasRecoveryPath = input.recoveryEnabled && input.verifiedContacts > 0;
  const passkeyOnly =
    input.passkeys > 0 && input.verifiedContacts === 0 && input.identities === 0;

  const phase: SignInReadinessPhase = !hasDurableMethod
    ? "bootstrap_in_progress"
    : hasRecoveryPath
      ? "recoverable"
      : "durable_no_recovery";

  const mailPrerequisite = !input.emailEnabled
    ? "Email delivery is not configured. Until the operator configures SMTP delivery, email sign-in, verified email contacts and account recovery are unavailable."
    : input.verifiedContacts === 0
      ? "Add and verify an email address. Verification proves you control it and makes email sign-in and account recovery available."
      : null;

  const passkeyPrerequisite = !input.passkeyEnabled
    ? "WebAuthn is not configured for this server origin. The operator must configure the relying-party ID and serve the Auth UI from that exact HTTPS origin before passkeys can be enrolled."
    : !input.passkeyStorageWritable
      ? "New passkeys cannot be enrolled because the server has no writable protected storage volume. Ask the operator to register one. Existing passkeys still work."
      : input.passkeys === 0
        ? "Add a passkey as an independent sign-in method. Passkeys are not affected by email delivery outages."
        : null;

  const emailStatus = !input.emailEnabled
    ? "Unavailable: the server has no email delivery configured."
    : input.verifiedContacts === 0
      ? "No verified email address is enrolled."
      : `${plural(input.verifiedContacts, "verified address", "verified addresses")} can sign in.`;

  const passkeyStatus = !input.passkeyEnabled
    ? "Unavailable: WebAuthn is not configured for this server origin."
    : input.passkeys === 0
      ? input.passkeyStorageWritable
        ? "No passkey is registered."
        : "No passkey is registered, and enrollment is blocked by storage configuration."
      : `${plural(input.passkeys, "passkey", "passkeys")} registered.`;

  const recoveryStatus = hasRecoveryPath
    ? "Available through a verified contact."
    : !input.recoveryEnabled
      ? "Unavailable: account recovery also requires server email delivery, which is not configured."
      : "No verified email address is enrolled, so account recovery is not available.";

  return {
    phase,
    durableMethods,
    hasDurableMethod,
    hasRecoveryPath,
    passkeyOnly,
    emailStatus,
    passkeyStatus,
    recoveryStatus,
    mailPrerequisite,
    passkeyPrerequisite,
  };
}
