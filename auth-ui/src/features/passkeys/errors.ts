import { ApiError } from "../../api/client";

export function isReauthenticationRequired(error: unknown): boolean {
  return (
    error instanceof ApiError &&
    error.status === 403 &&
    error.code === "reauthentication_required"
  );
}

export function isLastUsablePath(error: unknown): boolean {
  return (
    error instanceof ApiError &&
    error.status === 409 &&
    error.code === "last_usable_path"
  );
}

export function passkeyErrorMessage(error: unknown): string {
  if (error instanceof ApiError) {
    if (error.kind === "network") {
      return "Could not reach Melodee. Check your connection and try again.";
    }
    if (error.status === 401) {
      return "This browser does not have an active Melodee session. Sign in again.";
    }
    if (isReauthenticationRequired(error)) {
      return "For your security, sign in again before changing passkeys.";
    }
    if (error.status === 403) {
      return "This account cannot manage passkeys in the current session.";
    }
    if (error.status === 503) {
      return "Passkeys are not enabled on this Melodee instance.";
    }
    if (isLastUsablePath(error)) {
      return "This is the last usable sign-in method. Add or verify another method before removing it.";
    }
    if (error.status === 409) {
      return "The passkey request expired, was already used, or conflicts with an existing passkey. Start again.";
    }
    if (error.status === 404) {
      return "That passkey no longer exists. Refresh the list.";
    }
    if (error.status === 422) {
      return "The passkey could not be verified. Try again or use another sign-in method.";
    }
    return "The passkey request failed. Try again.";
  }

  if (typeof DOMException !== "undefined" && error instanceof DOMException) {
    switch (error.name) {
      case "NotAllowedError":
        return "The passkey prompt was cancelled, timed out, or no authenticator was available.";
      case "InvalidStateError":
        return "This authenticator already has a passkey for Melodee.";
      case "NotSupportedError":
      case "SecurityError":
        return "This browser or authenticator cannot create a passkey for this Melodee origin.";
      case "AbortError":
      case "TimeoutError":
        return "The passkey prompt was cancelled or timed out.";
      default:
        return "The authenticator did not complete the passkey request.";
    }
  }

  return "The passkey request failed. Try again.";
}

/** How a passkey sign-in attempt failed, for actionable, non-enumerating copy. */
export type PasskeySignInFailureKind =
  | "cancelled"
  | "not_allowed"
  | "unsupported"
  | "network"
  | "server_unavailable"
  | "rejected";

export function passkeySignInFailureKind(error: unknown): PasskeySignInFailureKind {
  if (error instanceof ApiError) {
    if (error.kind === "network") return "network";
    if (error.status >= 500) return "server_unavailable";
    return "rejected";
  }
  if (typeof DOMException !== "undefined" && error instanceof DOMException) {
    switch (error.name) {
      case "AbortError":
      case "TimeoutError":
        return "cancelled";
      case "NotAllowedError":
        // Browsers deliberately merge dismissal, timeout and "no usable
        // authenticator" into one error, so the UI must not claim to know which
        // happened.
        return "not_allowed";
      case "NotSupportedError":
      case "SecurityError":
        return "unsupported";
      default:
        return "rejected";
    }
  }
  return "rejected";
}

/** Sign-in failure text. A 401 here is a rejected ceremony, not a lost session. */
export function passkeySignInErrorMessage(error: unknown): string {
  switch (passkeySignInFailureKind(error)) {
    case "cancelled":
      return "The passkey prompt was cancelled. Nothing was signed in.";
    case "not_allowed":
      return "The passkey prompt was cancelled, timed out, or no authenticator was available. Nothing was signed in.";
    case "unsupported":
      return "This browser or authenticator cannot use a passkey for this Melodee origin. Nothing was signed in.";
    case "network":
      return "Could not reach Melodee. Check your connection and try again. Nothing was signed in.";
    case "server_unavailable":
      return "Melodee could not complete passkey sign-in because the service is unavailable. Nothing was signed in. Wait a moment and try again.";
    case "rejected":
    default:
      return "Melodee did not accept this passkey. Nothing was signed in.";
  }
}

/**
 * Name only the methods the server currently reports enabled. A passkey failure
 * must never send a user toward a method this installation does not offer.
 */
export function passkeySignInAlternatives(
  error: unknown,
  auth:
    | {
        magicLink: { enabled: boolean };
        google: { enabled: boolean; browserReturnUrl?: string | null | undefined };
        recovery: { enabled: boolean };
      }
    | undefined,
): string {
  const methods: string[] = [];
  if (auth?.magicLink.enabled === true) methods.push("sign in with an emailed link");
  if (auth?.google.enabled === true && Boolean(auth.google.browserReturnUrl)) {
    methods.push("continue with Google");
  }
  if (auth?.recovery.enabled === true) {
    methods.push("recover your account with a verified email");
  }
  const alternative =
    methods.length === 0
      ? "No other browser sign-in method is enabled on this server."
      : methods.length === 1
        ? `You can also ${methods[0]}.`
        : `You can also ${methods.slice(0, -1).join(", ")} or ${methods.at(-1)}.`;
  if (passkeySignInFailureKind(error) === "unsupported") {
    return methods.length === 0
      ? alternative
      : `This device cannot use passkeys for Melodee. ${alternative}`;
  }
  return `You can retry the passkey prompt. ${alternative}`;
}
