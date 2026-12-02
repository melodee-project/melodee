/** Safe post-sign-in continuation for the administration application.
 *
 * The browser is redirected to the separately served Melodee Auth UI. That UI
 * accepts only a same-origin, allowlisted administration destination. The
 * shared rule set lives in `continuation-contract.ts` (byte-identical in both
 * applications and checked by `scripts/check-cross-app.mjs`); this module only
 * applies the Admin UI mount point and exposes the helpers the application
 * uses.
 */

import { isAdminRoutePath, parseContinuation } from "./continuation-contract";

/** Accept only a same-origin local administration path.
 *
 * Rejected: external URLs, protocol-relative paths, backslashes, control
 * characters, fragments, traversal, percent-encoded path segments, unknown
 * route families and overlong values. Query strings are preserved for the
 * functional keys in the shared contract and sanitized of tracking parameters.
 */
export function safeReturnTo(raw: string | null | undefined): string | null {
  const parsed = parseContinuation(raw);
  if (!parsed) return null;
  if (!isAdminRoutePath(parsed.pathname)) return null;
  if (parsed.pathname.length > 1 && parsed.pathname.endsWith("/")) return null;
  return `${parsed.pathname}${parsed.search}`;
}

/** The current location, reduced to a safe administration continuation. */
export function currentReturnTo(pathname: string, search: string): string {
  const candidate = `${pathname}${search}`;
  return safeReturnTo(candidate) ?? "/";
}

/** Build the same-origin Auth UI continuation (`/admin/...`). The Admin UI is
 * mounted under `/admin/`; the Auth UI accepts that exact application prefix. */
export function adminContinuation(returnTo: string | null | undefined): string {
  const sanitized = safeReturnTo(returnTo) ?? "/";
  return sanitized === "/" ? "/admin/" : `/admin${sanitized}`;
}
