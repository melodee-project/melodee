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

/** Sign-in failure text. A 401 here is a rejected ceremony, not a lost session. */
export function passkeySignInErrorMessage(error: unknown): string {
  if (error instanceof ApiError) {
    if (error.kind === "network") {
      return "Could not reach Melodee. Check your connection and try again.";
    }
    if (error.status === 401 || error.status === 409) {
      return "Passkey sign-in could not be completed. The request may have expired or already been used. Try again, or sign in with email.";
    }
    if (error.status === 404 || error.status === 422) {
      return "This passkey was not accepted by Melodee. Try again, or sign in with email.";
    }
    if (error.status === 503) {
      return "Passkeys are not enabled on this Melodee instance.";
    }
    return "Passkey sign-in failed. Try again, or sign in with email.";
  }
  if (typeof DOMException !== "undefined" && error instanceof DOMException) {
    switch (error.name) {
      case "NotAllowedError":
        return "The passkey prompt was cancelled, timed out, or no passkey was available.";
      case "SecurityError":
        return "This browser cannot use a passkey for this Melodee origin.";
      case "AbortError":
      case "TimeoutError":
        return "The passkey prompt was cancelled or timed out.";
      default:
        return "The authenticator did not complete the passkey sign-in.";
    }
  }
  return "Passkey sign-in failed. Try again, or sign in with email.";
}
