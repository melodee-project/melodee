import { ApiError } from "../../api/client";

interface GoogleCredentialResponse {
  credential: string;
}

interface GoogleIdConfiguration {
  client_id: string;
  callback: (response: GoogleCredentialResponse) => void;
  nonce?: string;
  ux_mode?: "popup" | "redirect";
  auto_select?: boolean;
  cancel_on_tap_outside?: boolean;
  context?: "signin" | "signup" | "use";
}

interface GoogleAccountsId {
  initialize: (configuration: GoogleIdConfiguration) => void;
  prompt: () => void;
  cancel: () => void;
}

declare global {
  interface Window {
    google?:
      | {
          accounts?: {
            id?: GoogleAccountsId;
          };
        }
      | undefined;
    __melodeeGsiPromise?: Promise<void> | undefined;
  }
}

const GIS_SCRIPT_URL = "https://accounts.google.com/gsi/client";
const GIS_TIMEOUT_MS = 10_000;
const TOKEN_TIMEOUT_MS = 120_000;

/** Public Google OAuth client id compiled into this Auth UI build. Never a secret. */
export function googleClientId(): string {
  const value = import.meta.env.VITE_GOOGLE_CLIENT_ID;
  return typeof value === "string" ? value.trim() : "";
}

export function isGoogleLinkingConfigured(): boolean {
  return googleClientId().length > 0;
}

function loadScript(): Promise<void> {
  if (window.google?.accounts?.id) return Promise.resolve();
  if (window.__melodeeGsiPromise) return window.__melodeeGsiPromise;
  const promise = new Promise<void>((resolve, reject) => {
    const script = document.createElement("script");
    script.src = GIS_SCRIPT_URL;
    script.async = true;
    script.defer = true;
    const timer = window.setTimeout(() => {
      script.remove();
      reject(
        new ApiError({
          kind: "network",
          status: 0,
          code: "google_script_timeout",
        }),
      );
    }, GIS_TIMEOUT_MS);
    script.addEventListener("load", () => {
      window.clearTimeout(timer);
      if (window.google?.accounts?.id) {
        resolve();
      } else {
        reject(
          new ApiError({
            kind: "contract",
            status: 0,
            code: "google_script_unavailable",
          }),
        );
      }
    });
    script.addEventListener("error", () => {
      window.clearTimeout(timer);
      script.remove();
      reject(
        new ApiError({
          kind: "network",
          status: 0,
          code: "google_script_unavailable",
        }),
      );
    });
    document.head.appendChild(script);
  });
  window.__melodeeGsiPromise = promise;
  return promise;
}

/**
 * Request a Google ID token for the authenticated account link flow. The nonce
 * is issued by the Melodee API and bound to this account; the API verifies the
 * token signature, issuer, audience, expiry and nonce. The browser never creates
 * an account or links by email address.
 *
 * The caller may abort the request; the GIS prompt is then cancelled.
 */
export async function requestGoogleIdToken(
  nonce: string,
  signal?: AbortSignal,
): Promise<string> {
  const clientId = googleClientId();
  if (!clientId) {
    throw new ApiError({
      kind: "contract",
      status: 0,
      code: "google_client_id_missing",
    });
  }
  if (signal?.aborted) {
    throw new DOMException("cancelled", "AbortError");
  }
  await loadScript();
  const accounts = window.google?.accounts?.id;
  if (!accounts) {
    throw new ApiError({
      kind: "contract",
      status: 0,
      code: "google_script_unavailable",
    });
  }
  return new Promise<string>((resolve, reject) => {
    let settled = false;
    const settle = (action: () => void) => {
      if (settled) return;
      settled = true;
      window.clearTimeout(timer);
      signal?.removeEventListener("abort", onAbort);
      action();
    };
    const onAbort = () => {
      try {
        accounts.cancel();
      } catch {
        // A cancelled prompt that is already gone is safe to ignore.
      }
      settle(() => reject(new DOMException("cancelled", "AbortError")));
    };
    const timer = window.setTimeout(() => {
      try {
        accounts.cancel();
      } catch {
        // Ignore cancellation races.
      }
      settle(() =>
        reject(
          new ApiError({
            kind: "network",
            status: 0,
            code: "google_token_timeout",
          }),
        ),
      );
    }, TOKEN_TIMEOUT_MS);
    signal?.addEventListener("abort", onAbort, { once: true });
    accounts.initialize({
      client_id: clientId,
      nonce,
      ux_mode: "popup",
      auto_select: false,
      cancel_on_tap_outside: true,
      callback: (response) => {
        if (typeof response.credential !== "string" || response.credential === "") {
          settle(() =>
            reject(
              new ApiError({
                kind: "contract",
                status: 0,
                code: "google_credential_missing",
              }),
            ),
          );
          return;
        }
        settle(() => resolve(response.credential));
      },
    });
    accounts.prompt();
  });
}

/** Test-only reset of the module-level script promise. */
export function resetGoogleIdentityServicesForTests(): void {
  window.__melodeeGsiPromise = undefined;
  window.google = undefined;
}
