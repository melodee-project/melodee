import { isAdminRoutePath, parseContinuation } from "../shared/continuation-contract";

const STORAGE_KEY = "melodee.auth.continuation";
const ADMIN_MOUNT = "/admin";

// Exact Auth UI routes. These are the only same-application destinations that
// may be remembered across a sign-in link or passkey ceremony.
const ALLOWED = new Set([
  "/auth/device",
  "/auth/account",
  "/auth/account/contacts",
  "/auth/account/identities",
  "/auth/account/passkeys",
  "/auth/account/sessions",
  "/auth/account/automation",
  "/auth/account/compatibility",
]);

/** True for an administration destination expressed with the `/admin` mount. */
function isAdminDestination(pathname: string): boolean {
  if (pathname === `${ADMIN_MOUNT}/`) return true;
  if (!pathname.startsWith(`${ADMIN_MOUNT}/`)) return false;
  return isAdminRoutePath(pathname.slice(ADMIN_MOUNT.length));
}

/**
 * Accept only a same-origin local route: an exact Auth UI route or an
 * allowlisted Admin UI path. The shared syntax, administration route families
 * and functional-query policy live in `continuation-contract.ts`, which is
 * byte-identical in both applications (see `scripts/check-cross-app.mjs`).
 *
 * Rejected: schemes, authorities, protocol-relative paths, backslashes,
 * control characters, fragments, traversal, percent-encoded path segments and
 * overlong values. Query strings are preserved only for known functional keys
 * on an Admin UI continuation and are sanitized of tracking parameters.
 */
export function safeContinuation(raw: string | null | undefined): string | null {
  const parsed = parseContinuation(raw);
  if (!parsed) return null;
  const hasQuery = typeof raw === "string" && raw.includes("?");

  // `/admin` is normalized to the application mount point.
  const pathname =
    parsed.pathname === ADMIN_MOUNT ? `${ADMIN_MOUNT}/` : parsed.pathname;
  const adminRoot = pathname === `${ADMIN_MOUNT}/`;
  const admin = adminRoot || isAdminDestination(pathname);

  if (pathname.length > 1 && pathname.endsWith("/") && !adminRoot) return null;
  if (!admin && !ALLOWED.has(pathname)) return null;
  if (!admin && hasQuery) return null;
  return `${pathname}${admin ? parsed.search : ""}`;
}

/** True when the destination belongs to the separately served Admin UI and
 * therefore needs a document navigation, not the Auth UI router. */
export function isAdminContinuation(path: string): boolean {
  return path === "/admin" || path.startsWith("/admin/");
}

/**
 * Remember only an allowlisted local route, never a code, token or account
 * value. Session storage is used because the emailed link opens a fresh document
 * in the same tab; it is not a credential store and is cleared on consumption.
 */
export function rememberContinuation(raw: string | null | undefined): void {
  const path = safeContinuation(raw);
  if (!path) return;
  try {
    window.sessionStorage.setItem(STORAGE_KEY, path);
  } catch {
    // Storage can be unavailable; the caller then falls back to /auth/device.
  }
}

export function consumeContinuation(): string {
  let stored: string | null = null;
  try {
    stored = window.sessionStorage.getItem(STORAGE_KEY);
    window.sessionStorage.removeItem(STORAGE_KEY);
  } catch {
    stored = null;
  }
  return safeContinuation(stored) ?? "/auth/account";
}

export function clearContinuation(): void {
  try {
    window.sessionStorage.removeItem(STORAGE_KEY);
  } catch {
    // Nothing to clear.
  }
}
