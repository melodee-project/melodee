const STORAGE_KEY = "melodee.auth.continuation";
const MAX_CONTINUATION_LENGTH = 512;
const MAX_PATH_LENGTH = 220;
const MAX_QUERY_LENGTH = 300;
const MAX_QUERY_VALUE_LENGTH = 200;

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

// The Admin UI is a separate bundle on the same origin. Its routes are
// allowlisted by application prefix, then by path segment below.
const ADMIN_PREFIXES = [
  "/admin/search",
  "/admin/library",
  "/admin/corrections",
  "/admin/ingest",
  "/admin/operations",
  "/admin/storage",
  "/admin/reports",
  "/admin/access",
  "/admin/integrations",
  "/admin/system",
  "/admin/settings",
] as const;

// Functional administration query state. Tracking parameters (`utm_*`, ad
// click ids, `ref`, ...) and unknown keys are intentionally not preserved.
const FUNCTIONAL_QUERY_KEYS = new Set([
  "action",
  "active",
  "availability",
  "cursor",
  "dir",
  "filter",
  "format",
  "integrity",
  "kind",
  "limit",
  "locked",
  "mergeId",
  "page",
  "preferred",
  "q",
  "quarantined",
  "schedule",
  "session",
  "sort",
  "source",
  "state",
  "tab",
  "track",
  "view",
  "volume",
]);

const SEGMENT = /^[A-Za-z0-9._~-]+$/;

function hasControlCharacters(value: string): boolean {
  return /[\p{Cc}]/u.test(value);
}

function adminPathIsAllowlisted(pathname: string): boolean {
  return ADMIN_PREFIXES.some(
    (prefix) => pathname === prefix || pathname.startsWith(`${prefix}/`),
  );
}

function sanitizeQuery(search: string): string {
  if (!search) return "";
  const input = new URLSearchParams(search);
  const output = new URLSearchParams();
  for (const [rawKey, rawValue] of input.entries()) {
    if (!FUNCTIONAL_QUERY_KEYS.has(rawKey)) continue;
    if (rawValue.length > MAX_QUERY_VALUE_LENGTH) continue;
    if (hasControlCharacters(rawValue) || rawValue.includes("\\")) continue;
    output.append(rawKey, rawValue);
  }
  const text = output.toString();
  return text ? `?${text}` : "";
}

/**
 * Accept only a same-origin local route: an exact Auth UI route or an
 * allowlisted Admin UI path.
 *
 * Rejected: schemes, authorities, protocol-relative paths, backslashes,
 * control characters, fragments, traversal, percent-encoded path segments and
 * overlong values. Query strings are preserved only for known functional keys
 * on an Admin UI continuation and are sanitized of tracking parameters.
 */
export function safeContinuation(raw: string | null | undefined): string | null {
  if (!raw || raw.length > MAX_CONTINUATION_LENGTH) return null;
  if (!raw.startsWith("/") || raw.startsWith("//")) return null;
  if (raw.includes("\\") || raw.includes("#")) return null;
  if (hasControlCharacters(raw)) return null;
  if (raw.trim() !== raw) return null;

  const queryIndex = raw.indexOf("?");
  const rawPath = queryIndex === -1 ? raw : raw.slice(0, queryIndex);
  if (!rawPath || rawPath.length > MAX_PATH_LENGTH) return null;
  if (rawPath.includes("%")) return null;
  if (rawPath !== "/admin/" && rawPath.length > 1 && rawPath.endsWith("/")) return null;
  if (rawPath !== "/admin/") {
    const segments = rawPath.split("/").slice(1);
    if (segments.some((segment) => !SEGMENT.test(segment))) return null;
    if (segments.some((segment) => segment === "." || segment === "..")) return null;
  }

  let url: URL;
  try {
    url = new URL(raw, window.location.origin);
  } catch {
    return null;
  }
  if (url.origin !== window.location.origin) return null;
  if (url.pathname !== rawPath) return null;
  if (url.hash) return null;

  // `/admin` is normalized to the application mount point.
  const pathname = rawPath === "/admin" ? "/admin/" : rawPath;
  const admin = pathname === "/admin/" || adminPathIsAllowlisted(pathname);
  if (!admin && !ALLOWED.has(pathname)) return null;
  if (!admin && url.search) return null;

  const query = admin ? sanitizeQuery(url.search) : "";
  if (query.length > MAX_QUERY_LENGTH) return null;
  return `${pathname}${query}`;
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
