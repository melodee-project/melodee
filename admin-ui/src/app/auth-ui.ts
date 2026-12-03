/** Same-origin paths for the separately served Melodee Auth UI. The admin UI
 * does not implement sign-in, device consent, credential step-up or bootstrap
 * credential handling. */
function safeBase(raw: string | undefined): string {
  const value = raw?.trim() || "/auth";
  if (!value.startsWith("/") || value.startsWith("//") || value.includes("\\"))
    return "/auth";
  if (/[\p{Cc}]/u.test(value)) return "/auth";
  if (value.length > 64) return "/auth";
  return value.replace(/\/+$/, "") || "/auth";
}

export const AUTH_UI_BASE = safeBase(import.meta.env.VITE_AUTH_UI_BASE);

export const authUi = {
  login: `${AUTH_UI_BASE}/login`,
  account: `${AUTH_UI_BASE}/account`,
  sessions: `${AUTH_UI_BASE}/account/sessions`,
  device: `${AUTH_UI_BASE}/device`,
  bootstrap: `${AUTH_UI_BASE}/bootstrap`,
} as const;

/** A sign-in entry that returns to exactly one validated admin destination. */
export function authLoginUrl(continuation: string, notice?: string): string {
  const params = new URLSearchParams();
  params.set("continue", continuation);
  if (notice) params.set(notice, "1");
  return `${authUi.login}?${params.toString()}`;
}

/** Sign-in entry that also asks the Auth UI for a recent-auth step-up.
 *
 * The Auth UI is the only place that handles credentials. A sensitive admin
 * action that the API rejects with `reauthentication_required` sends the
 * operator there with the exact same-origin admin continuation, then the
 * browser returns to that page with a fresh session. */
export function authReauthUrl(continuation: string): string {
  const params = new URLSearchParams();
  params.set("continue", continuation);
  params.set("reauth", "1");
  return `${authUi.login}?${params.toString()}`;
}

/** Bootstrap entry that returns to the intended admin page after setup. */
export function authBootstrapUrl(continuation: string): string {
  const params = new URLSearchParams();
  params.set("continue", continuation);
  return `${authUi.bootstrap}?${params.toString()}`;
}
