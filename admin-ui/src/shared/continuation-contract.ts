/**
 * Shared Melodee continuation security contract.
 *
 * The Admin UI and the Auth UI both accept a post-sign-in continuation. That
 * allowlist and query policy are security-sensitive: a one-sided fix to one
 * application could silently open a redirect or drop a rejection the other
 * application still enforces. This file is intentionally duplicated
 * byte-for-byte in both applications (the repository deliberately has no shared
 * workspace package) and `scripts/check-cross-app.mjs` fails the build when the
 * copies differ. Never edit only one copy.
 *
 * This module owns only the rules that must be identical in both applications:
 * the syntax of an acceptable same-origin target, the administration route
 * families and the functional-query allowlist. Each application adds its own
 * mount point (`/admin`) and its own extra routes around these rules.
 */

export const MAX_CONTINUATION_LENGTH = 512;
export const MAX_PATH_LENGTH = 220;
export const MAX_QUERY_LENGTH = 300;
export const MAX_QUERY_VALUE_LENGTH = 200;

/** Top-level administration route families, relative to the Admin UI mount. */
export const ADMIN_ROUTE_FAMILIES = [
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

/** Query keys the administration pages actually read. Everything else,
 * including tracking parameters, is discarded so a sign-in redirect cannot
 * carry junk or a secret-looking value back into an application. */
export const FUNCTIONAL_QUERY_KEYS = [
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
] as const;

const FUNCTIONAL_QUERY_KEY_SET: ReadonlySet<string> = new Set(FUNCTIONAL_QUERY_KEYS);

const SEGMENT = /^[A-Za-z0-9._~-]+$/;

export interface ParsedContinuation {
  /** Raw same-origin pathname, without normalization. */
  pathname: string;
  /** Sanitized functional query including the leading `?`, or "". */
  search: string;
}

function hasControlCharacters(value: string): boolean {
  return /[\p{Cc}]/u.test(value);
}

/** Remove tracking parameters, unknown keys, overlong values and values that
 * could smuggle a control character across a proxy. */
export function sanitizeContinuationQuery(search: string): string {
  if (!search) return "";
  const input = new URLSearchParams(search);
  const output = new URLSearchParams();
  for (const [key, value] of input.entries()) {
    if (!FUNCTIONAL_QUERY_KEY_SET.has(key)) continue;
    if (value.length > MAX_QUERY_VALUE_LENGTH) continue;
    if (hasControlCharacters(value) || value.includes("\\")) continue;
    output.append(key, value);
  }
  const serialized = output.toString();
  return serialized ? `?${serialized}` : "";
}

/** True for an administration route family relative to the Admin UI mount
 * point (`/` is the administration root). */
export function isAdminRoutePath(pathname: string): boolean {
  if (pathname === "/") return true;
  return ADMIN_ROUTE_FAMILIES.some(
    (prefix) => pathname === prefix || pathname.startsWith(`${prefix}/`),
  );
}

/**
 * Parse an untrusted continuation into a same-origin pathname plus a sanitized
 * functional query. This is the rule set both applications must share; each
 * application then applies its own allowlist to `pathname`.
 *
 * Rejected here: non-local values, schemes, authorities, protocol-relative
 * paths, backslashes, control characters, fragments, whitespace around the
 * value, dot-segment traversal (literal or percent-encoded), empty/overlong
 * paths and overlong queries. Percent-encoding is rejected in the path because
 * no supported route segment needs it and it makes proxy normalization
 * ambiguous.
 */
export function parseContinuation(
  raw: string | null | undefined,
): ParsedContinuation | null {
  if (typeof raw !== "string" || !raw) return null;
  if (raw.length > MAX_CONTINUATION_LENGTH) return null;
  if (!raw.startsWith("/") || raw.startsWith("//")) return null;
  if (raw.includes("\\") || raw.includes("#")) return null;
  if (hasControlCharacters(raw)) return null;
  if (raw.trim() !== raw) return null;

  const queryIndex = raw.indexOf("?");
  const rawPath = queryIndex === -1 ? raw : raw.slice(0, queryIndex);
  if (!rawPath || rawPath.length > MAX_PATH_LENGTH) return null;
  if (rawPath.includes("%")) return null;

  const segments = rawPath === "/" ? [] : rawPath.split("/").slice(1);
  // A single trailing slash is syntactically parsed here; each application
  // rejects or canonicalizes it under its own allowlist rules.
  if (segments.length > 0 && segments[segments.length - 1] === "") segments.pop();
  if (segments.some((segment) => !SEGMENT.test(segment))) return null;
  if (segments.some((segment) => segment === "." || segment === "..")) return null;

  let url: URL;
  try {
    url = new URL(raw, window.location.origin);
  } catch {
    return null;
  }
  if (url.origin !== window.location.origin) return null;
  if (url.pathname !== rawPath) return null;
  if (url.hash) return null;

  const search = sanitizeContinuationQuery(url.search);
  if (search.length > MAX_QUERY_LENGTH) return null;
  return { pathname: rawPath, search };
}
