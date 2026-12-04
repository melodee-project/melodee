import type { AccountCapability } from "../api/types";

/**
 * Non-secret account-provisioning draft.
 *
 * The draft is written to session storage only when the page hands the operator
 * to the dedicated Auth UI for a recent-auth step-up. It contains the display
 * name, the selected capability grants and the chosen invitation lifetime —
 * never a credential, token or enrollment secret. It is consumed exactly once
 * when the operator returns.
 */

export const INVITE_CAPABILITIES: readonly AccountCapability[] = [
  "admin_catalog",
  "admin_storage",
  "admin_reports",
  "admin_jobs",
  "admin_providers",
  "admin_accounts",
];

export const INVITE_LIFETIMES = [
  { value: "24", label: "1 day" },
  { value: "168", label: "7 days" },
  { value: "720", label: "30 days" },
] as const;

export const DEFAULT_INVITE_EXPIRES_IN_HOURS = "168";

const INVITE_DRAFT_KEY = "melodee.admin.account-invite.draft";

export type InviteDraft = {
  displayName: string;
  capabilities: AccountCapability[];
  expiresInHours: string;
};

function isDraftExpiry(value: string): boolean {
  return INVITE_LIFETIMES.some((option) => option.value === value);
}

/**
 * Read a reauthentication draft without consuming it. The page clears it after
 * it has mounted, so React StrictMode's double render cannot lose the draft.
 */
export function readInviteDraft(): InviteDraft | null {
  try {
    const raw = window.sessionStorage.getItem(INVITE_DRAFT_KEY);
    if (!raw) return null;
    const parsed = JSON.parse(raw) as Partial<InviteDraft> & { handoff?: unknown };
    if (parsed.handoff !== true) return null;
    if (typeof parsed.displayName !== "string") return null;
    if (parsed.displayName.length > 200) return null;
    if (
      typeof parsed.expiresInHours !== "string" ||
      !isDraftExpiry(parsed.expiresInHours)
    ) {
      return null;
    }
    const capabilities = Array.isArray(parsed.capabilities)
      ? parsed.capabilities.filter((value): value is AccountCapability =>
          INVITE_CAPABILITIES.includes(value as AccountCapability),
        )
      : [];
    return {
      displayName: parsed.displayName,
      capabilities,
      expiresInHours: parsed.expiresInHours,
    };
  } catch {
    return null;
  }
}

/** Preserve the non-secret form values across the Auth UI handoff. */
export function saveInviteDraft(draft: InviteDraft): void {
  try {
    window.sessionStorage.setItem(
      INVITE_DRAFT_KEY,
      JSON.stringify({ ...draft, handoff: true }),
    );
  } catch {
    // A blocked session store still allows the Auth UI handoff; only the draft
    // convenience is lost, never a credential.
  }
}

export function clearInviteDraft(): void {
  try {
    window.sessionStorage.removeItem(INVITE_DRAFT_KEY);
  } catch {
    // Nothing to clear.
  }
}
