let captured: { pathname: string; token: string | null } | null = null;

/**
 * Read a one-time token exactly once per document, immediately remove it from
 * the visible URL, and keep it only in module memory. The token is never put in
 * storage, navigation state or logs. A reload after removal intentionally loses
 * the token; the user must request a fresh link.
 *
 * The same helper is used for magic-link sign-in, account recovery and contact
 * verification; each lives on its own path.
 */
export function takeOneTimeToken(param = "token"): string | null {
  const pathname = window.location.pathname;
  if (captured?.pathname === pathname) return captured.token;
  const url = new URL(window.location.href);
  const token = url.searchParams.get(param);
  captured = { pathname, token };
  url.searchParams.delete(param);
  url.hash = "";
  const cleaned = `${url.pathname}${url.search}`;
  window.history.replaceState(window.history.state, "", cleaned);
  return token;
}

/** Test isolation only: simulate a new document load. */
export function resetOneTimeTokenCaptureForTests(): void {
  captured = null;
}
