import type { ApiError } from "../../api/client";

export function magicLinkRequestMessage(error: ApiError): string {
  if (error.kind === "network") {
    return "Could not reach Melodee. Check your connection and try again.";
  }
  if (error.status === 400) {
    return "Enter a valid email address.";
  }
  if (error.status === 429) {
    return "Too many sign-in requests. Wait a little while before trying again.";
  }
  return "Sign-in is temporarily unavailable. Try again later.";
}

export function confirmMessage(error: ApiError): string {
  if (error.kind === "network") {
    return "Could not reach Melodee to confirm the link. Check your connection; you may need a new link.";
  }
  if (error.status === 401 || error.status === 400) {
    return "This sign-in link is invalid, expired or already used. Request a new link.";
  }
  if (error.status === 409) {
    return "This sign-in link was already used. Request a new link.";
  }
  if (error.status === 429) {
    return "Too many attempts. Wait a little while before requesting a new link.";
  }
  return "The sign-in link could not be confirmed. Request a new link.";
}

export function recoveryRequestMessage(error: ApiError): string {
  if (error.kind === "network") {
    return "Could not reach Melodee. Check your connection and try again.";
  }
  if (error.status === 400) {
    return "Enter a valid email address.";
  }
  if (error.status === 429) {
    return "Too many recovery requests. Wait a little while before trying again.";
  }
  return "Account recovery is temporarily unavailable. Try again later.";
}

export function recoveryConfirmMessage(error: ApiError): string {
  if (error.kind === "network") {
    return "Could not reach Melodee to confirm recovery. Check your connection; you may need a new recovery link.";
  }
  if (error.status === 401 || error.status === 400) {
    return "This recovery link is invalid, expired or already used. Request a new link.";
  }
  if (error.status === 409) {
    return "This recovery link was already used. Request a new link.";
  }
  return "Account recovery could not be completed. Request a new link.";
}

export function bootstrapMessage(error: ApiError): string {
  if (error.kind === "network") {
    return "Could not reach Melodee. Check your connection and try again.";
  }
  if (error.status === 401 || error.status === 400) {
    return "That bootstrap challenge is not valid, has expired, or was already replaced. Run the local bootstrap command again if needed.";
  }
  if (error.status === 409) {
    return "This installation is already set up. Sign in with an existing method.";
  }
  if (error.status === 503) {
    return "The bootstrap account or email configuration is not available on this server.";
  }
  return "Bootstrap could not be completed. Check the server operator guidance.";
}

export function contactVerifyMessage(error: ApiError): string {
  if (error.kind === "network") {
    return "Could not reach Melodee to verify this address. Check your connection and try again.";
  }
  if (error.status === 401 || error.status === 400 || error.status === 409) {
    return "This verification link is invalid, expired or already used. Request a new verification email from your contacts page.";
  }
  return "The email address could not be verified. Request a new verification email.";
}

export function lookupFailureMessage(failure: string): string {
  switch (failure) {
    case "network":
      return "Could not reach Melodee. Check your connection and try again.";
    case "unknown_code":
      return "That device code is unknown or has expired. Check the code in your terminal and ask for a new one if needed.";
    case "expired_code":
      return "This device request has expired. Ask the CLI for a new code.";
    case "rate_limited":
      return "Too many device approval attempts. Wait 15 minutes before trying again.";
    case "forbidden":
      return "This browser does not have an interactive session. Sign in again and retry.";
    case "changed":
      return "This device request changed after you reviewed it, so it was not approved. Look it up again to see the current client and permissions.";
    case "contract":
      return "Melodee returned an unexpected response. This request was not approved here.";
    case "server":
    default:
      return "Melodee could not look up this request. Try again later.";
  }
}

export function decisionFailureMessage(failure: string): string {
  switch (failure) {
    case "rate_limited":
      return "Too many device approval attempts. Wait 15 minutes before trying again.";
    case "rejected":
      return "Melodee refused this decision. Look up the request again before retrying.";
    case "changed":
      return "This device request changed after you reviewed it, so it was not approved. Look it up again to see the current client and permissions.";
    default:
      return "The decision could not be completed. Look up the request again.";
  }
}

/** A neutral message for a generic account API failure. */
export function accountErrorMessage(error: ApiError): string {
  if (error.kind === "network") {
    return "Could not reach Melodee. Check your connection and try again.";
  }
  if (error.status === 401) {
    return "This browser no longer has an active Melodee session. Sign in again.";
  }
  if (error.status === 403) {
    return "This action needs a fresh sign-in or is not allowed for this account.";
  }
  if (error.status === 404) {
    return "That item no longer exists. Refresh the page.";
  }
  if (error.status === 409) {
    return "The server refused this change because it would remove your last usable sign-in method or conflict with an existing item.";
  }
  if (error.status === 422) {
    return "The server rejected these details. Check them and try again.";
  }
  if (error.status === 429) {
    return "Too many attempts. Wait a little while and try again.";
  }
  if (error.status >= 500) {
    return "Melodee is temporarily unavailable. Try again later.";
  }
  return "The request could not be completed. Try again.";
}
