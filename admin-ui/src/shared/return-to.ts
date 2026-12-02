/** Safe post-sign-in continuation for the administration application.
 *
 * The browser is redirected to the separately served Melodee Auth UI. That UI
 * accepts only a same-origin, allowlisted administration destination. This
 * module is the single place that decides what may leave this application:
 * a known administration path plus only functional, non-secret query state.
 * Tracking parameters (`utm_*`, ad click ids, `ref`, ...) and unknown keys are
 * deliberately dropped rather than forwarded.
 */

const MAX_CONTINUATION_LENGTH = 512;
const MAX_PATH_LENGTH = 220;
const MAX_QUERY_LENGTH = 300;
const MAX_QUERY_VALUE_LENGTH = 200;

/** Top-level administration route families. Paths are matched by segment, so
 * `/libraryx` is not accepted as `/library`. */
const ADMIN_PATH_PREFIXES = [
  "/search",
  "/library",
  "/corrections",
  "/ingest",
  "/operations",
  "/storage",
  "/reports",
  "/access",
  "/integrations",
  "/system",
  "/settings",
] as const;

/** Query keys that pages actually read. Everything else, including tracking
 * parameters, is discarded so a sign-in redirect cannot carry junk or a
 * secret-looking value back into the application. */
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

function pathIsAllowlisted(pathname: string): boolean {
  if (pathname === "/") return true;
  return ADMIN_PATH_PREFIXES.some(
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

/** Accept only a same-origin local administration path.
 *
 * Rejected: external URLs, protocol-relative paths, backslashes, control
 * characters, fragments, traversal, percent-encoded path segments, unknown
 * route families and overlong values. Query strings are preserved for the
 * functional keys above and sanitized of tracking parameters.
 */
export function safeReturnTo(raw: string | null | undefined): string | null {
  if (!raw || raw.length > MAX_CONTINUATION_LENGTH) return null;
  if (!raw.startsWith("/") || raw.startsWith("//")) return null;
  if (raw.includes("\\") || raw.includes("#")) return null;
  if (hasControlCharacters(raw)) return null;
  if (raw.trim() !== raw) return null;

  const queryIndex = raw.indexOf("?");
  const rawPath = queryIndex === -1 ? raw : raw.slice(0, queryIndex);
  if (!rawPath || rawPath.length > MAX_PATH_LENGTH) return null;
  // Percent-encoding is never needed for an administration route segment. It
  // would also make dot-segment and slash smuggling ambiguous across proxies.
  if (rawPath.includes("%")) return null;
  if (rawPath.length > 1 && rawPath.endsWith("/")) return null;
  if (rawPath !== "/") {
    const segments = rawPath.split("/").slice(1);
    if (segments.some((segment) => !SEGMENT.test(segment))) return null;
    if (segments.some((segment) => segment === "." || segment === "..")) return null;
  }
  if (!pathIsAllowlisted(rawPath)) return null;

  let url: URL;
  try {
    url = new URL(raw, window.location.origin);
  } catch {
    return null;
  }
  if (url.origin !== window.location.origin) return null;
  if (url.pathname !== rawPath) return null;
  if (url.hash) return null;

  const query = sanitizeQuery(url.search);
  if (query.length > MAX_QUERY_LENGTH) return null;
  return `${url.pathname}${query}`;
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
