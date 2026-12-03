import { describe, expect, it } from "vitest";
import { describeSignInReadiness } from "./readiness";
import type { SignInReadinessInput } from "./readiness";

const READY_ENVIRONMENT: SignInReadinessInput = {
  verifiedContacts: 0,
  passkeys: 0,
  identities: 0,
  emailEnabled: true,
  recoveryEnabled: true,
  passkeyEnabled: true,
  passkeyStorageWritable: true,
  googleBrowserEnabled: false,
};

function readiness(overrides: Partial<SignInReadinessInput> = {}) {
  return describeSignInReadiness({ ...READY_ENVIRONMENT, ...overrides });
}

describe("durable sign-in readiness", () => {
  it("treats a bootstrap session with no durable method as setup in progress", () => {
    const result = readiness();
    expect(result.phase).toBe("bootstrap_in_progress");
    expect(result.hasDurableMethod).toBe(false);
    expect(result.hasRecoveryPath).toBe(false);
    expect(result.mailPrerequisite).toMatch(/Add and verify an email address/i);
    expect(result.passkeyPrerequisite).toMatch(/Add a passkey/i);
  });

  it("warns that a passkey-only account has no recovery alternative", () => {
    const result = readiness({
      passkeys: 1,
      recoveryEnabled: false,
      emailEnabled: false,
    });
    expect(result.phase).toBe("durable_no_recovery");
    expect(result.passkeyOnly).toBe(true);
    expect(result.durableMethods).toEqual(["passkey sign-in"]);
    expect(result.hasRecoveryPath).toBe(false);
    expect(result.recoveryStatus).toMatch(/requires server email delivery/i);
    expect(result.mailPrerequisite).toMatch(/SMTP delivery/i);
  });

  it("becomes recoverable only with a proved email recovery path", () => {
    const result = readiness({ passkeys: 1, verifiedContacts: 1 });
    expect(result.phase).toBe("recoverable");
    expect(result.passkeyOnly).toBe(false);
    expect(result.hasRecoveryPath).toBe(true);
    expect(result.durableMethods).toEqual([
      "verified email sign-in",
      "passkey sign-in",
    ]);
    expect(result.mailPrerequisite).toBeNull();
    expect(result.passkeyPrerequisite).toBeNull();
  });

  it("does not count a verified contact as durable sign-in without email delivery", () => {
    const result = readiness({ verifiedContacts: 1, emailEnabled: false });
    expect(result.phase).toBe("bootstrap_in_progress");
    expect(result.hasDurableMethod).toBe(false);
    expect(result.emailStatus).toMatch(/no email delivery configured/i);
    expect(result.mailPrerequisite).toMatch(/operator configures SMTP/i);
  });

  it("explains the writable protected storage prerequisite for passkey enrollment", () => {
    const result = readiness({ passkeyStorageWritable: false });
    expect(result.passkeyStatus).toMatch(/enrollment is blocked/i);
    expect(result.passkeyPrerequisite).toMatch(/writable protected storage volume/i);
  });

  it("explains WebAuthn configuration when passkeys are disabled", () => {
    const result = readiness({ passkeyEnabled: false });
    expect(result.passkeyStatus).toMatch(/WebAuthn is not configured/i);
    expect(result.passkeyPrerequisite).toMatch(/relying-party ID/i);
  });

  it("counts a Google identity only when browser sign-in is configured", () => {
    expect(
      readiness({ identities: 1, googleBrowserEnabled: false }).hasDurableMethod,
    ).toBe(false);
    expect(
      readiness({ identities: 1, googleBrowserEnabled: true }).durableMethods,
    ).toEqual(["Google sign-in"]);
  });
});
