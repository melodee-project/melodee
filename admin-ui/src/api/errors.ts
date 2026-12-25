/** Normalized API failure. Every user-facing error keeps a stable category, the
 * HTTP status and an optional sanitized request correlation id. */
export type ApiErrorKind = "http" | "network" | "contract" | "aborted";

export class ApiError extends Error {
  readonly kind: ApiErrorKind;
  readonly status: number;
  readonly code: string;
  readonly detail: string | null;
  readonly requestId: string | null;
  readonly validation: string[];

  constructor(options: {
    kind: ApiErrorKind;
    status: number;
    code: string;
    detail?: string | null;
    requestId?: string | null;
    validation?: string[];
    cause?: unknown;
  }) {
    super(options.code, { cause: options.cause });
    this.name = "ApiError";
    this.kind = options.kind;
    this.status = options.status;
    this.code = options.code;
    this.detail = options.detail ?? null;
    this.requestId = options.requestId ?? null;
    this.validation = options.validation ?? [];
  }
}

export const isApiError = (error: unknown): error is ApiError =>
  error instanceof ApiError;

export const isAborted = (error: unknown): boolean =>
  isApiError(error) && error.kind === "aborted";

export function isUnauthorized(error: unknown): boolean {
  return isApiError(error) && error.status === 401;
}

export function isForbidden(error: unknown): boolean {
  return isApiError(error) && error.status === 403;
}

export function isNotFound(error: unknown): boolean {
  return isApiError(error) && error.status === 404;
}

export function isConflict(error: unknown): boolean {
  return isApiError(error) && (error.status === 409 || error.status === 412);
}

export function isRateLimited(error: unknown): boolean {
  return isApiError(error) && error.status === 429;
}

export function isReauthenticationRequired(error: unknown): boolean {
  return (
    isApiError(error) &&
    error.status === 403 &&
    error.code === "reauthentication_required"
  );
}

/** A human explanation that never includes private paths, payloads or secrets. */
export function describeApiError(error: unknown): {
  title: string;
  detail: string;
  retryable: boolean;
} {
  if (!isApiError(error)) {
    return {
      title: "Unexpected application error",
      detail: "The view could not be rendered. Reload the page or report the problem.",
      retryable: false,
    };
  }
  switch (error.kind) {
    case "aborted":
      return {
        title: "Request cancelled",
        detail: "The read was superseded.",
        retryable: false,
      };
    case "network":
      return {
        title: "The API could not be reached",
        detail:
          "Check the network connection and reverse proxy, then retry. No mutation was sent.",
        retryable: true,
      };
    case "contract":
      return {
        title: "The API response did not match the pinned contract",
        detail:
          "This page refused to display an unexpected payload rather than guessing. " +
          "Report the request id and the contract version shown in System status.",
        retryable: true,
      };
    case "http":
      break;
  }
  switch (error.status) {
    case 400:
      return {
        title: "The request was rejected",
        detail: error.detail || "Review the request fields and try again.",
        retryable: false,
      };
    case 401:
      return {
        title: "Your session has expired",
        detail: "Sign in again through the Melodee Auth UI to continue.",
        retryable: false,
      };
    case 403:
      return {
        title: "This action is not permitted",
        detail:
          "The server denied the request. Your account may lack the required administrative " +
          "capability. The UI does not treat a hidden control as authorization.",
        retryable: false,
      };
    case 404:
      return {
        title: "Record not found",
        detail: "The record may have been removed, or the identifier is not valid.",
        retryable: false,
      };
    case 409:
    case 412:
      return {
        title: "The record changed while you were working",
        detail:
          "The server rejected a stale revision. Re-read the current values and compare them " +
          "with your draft before deciding again.",
        retryable: true,
      };
    case 422:
      return {
        title: "The server rejected the submitted values",
        detail: error.detail || "Correct the highlighted fields and submit again.",
        retryable: false,
      };
    case 429:
      return {
        title: "Too many requests",
        detail:
          "Wait for the indicated cooldown before retrying. Mutations are never retried automatically.",
        retryable: true,
      };
    default:
      return error.status >= 500
        ? {
            title: "The API failed to complete the request",
            detail: "No success is assumed. Retry a safe read explicitly.",
            retryable: true,
          }
        : {
            title: "The request failed",
            detail: "The server returned an unexpected status.",
            retryable: true,
          };
  }
}

/** A mutation timed out without a confirmed server outcome. The caller must
 * re-read affected data before deciding whether to reissue the action. */
export function isOutcomeUnknown(error: unknown): boolean {
  return (
    isApiError(error) && error.kind === "network" && error.code === "outcome_unknown"
  );
}
