import type { ApiError } from "../../api/client";
import type { DeviceApproval } from "../../api/endpoints";
import { unknownScopes } from "./scopes";

export type UserCode = string;

export interface DeviceSnapshot {
  readonly userCode: UserCode;
  readonly accountId: string;
  readonly clientId: string;
  readonly scopes: readonly string[];
  readonly expiresAtMs: number;
}

export type LookupFailure =
  | "network"
  | "unknown_code"
  | "expired_code"
  | "rate_limited"
  | "forbidden"
  | "server"
  | "contract"
  /** The reviewed client or scope set no longer matches the pending grant. */
  | "changed";

export type SignInReason = "session_required" | "recent_auth_required";

export type DecisionFailure =
  | "ambiguous"
  | "unknown_code"
  | "expired_code"
  | "rate_limited"
  | "rejected"
  /** The reviewed client or scope set no longer matches the pending grant. */
  | "changed";

export type DeviceState =
  | { phase: "entry"; code: string; failure: LookupFailure | null }
  | { phase: "lookingUp"; code: string }
  | {
      phase: "review";
      code: string;
      snapshot: DeviceSnapshot;
      consent: boolean;
      notice: DecisionFailure | null;
    }
  | {
      phase: "deciding";
      code: string;
      snapshot: DeviceSnapshot;
      decision: "approve" | "deny";
    }
  | { phase: "approved"; snapshot: DeviceSnapshot; grantedScopes: string[] }
  | { phase: "denied"; snapshot: DeviceSnapshot }
  | { phase: "signInRequired"; code: string; reason: SignInReason }
  | { phase: "ambiguous"; snapshot: DeviceSnapshot; decision: "approve" | "deny" };

export type DeviceAction =
  | { type: "setCode"; code: string }
  | { type: "lookupStart"; code: string; generation: number }
  | { type: "lookupSuccess"; generation: number; approval: DeviceApproval }
  | {
      type: "lookupFailure";
      generation: number;
      failure: LookupFailure;
    }
  | { type: "lookupSignIn"; generation: number; reason: SignInReason }
  | { type: "consent"; value: boolean }
  | { type: "decideStart"; decision: "approve" | "deny"; now: number }
  | { type: "decideSuccess"; decision: "approve" | "deny"; scopes: string[] }
  | { type: "decideSignIn"; reason: SignInReason }
  | { type: "decideFailure"; failure: DecisionFailure; now: number }
  | { type: "expire" }
  | { type: "reset" };

export interface DeviceEnvelope {
  readonly state: DeviceState;
  readonly generation: number;
}

export const initialDeviceEnvelope: DeviceEnvelope = {
  state: { phase: "entry", code: "", failure: null },
  generation: 0,
};

/**
 * Normalization mirrors the verified upstream `normalize_user_code`: strip every
 * non-ASCII-alphanumeric character and uppercase the rest. The UI never invents
 * a different lookup algorithm.
 */
export function normalizeUserCode(value: string): UserCode {
  return value.replace(/[^A-Za-z0-9]/g, "").toUpperCase();
}

/** Present an eight-character server code in its familiar grouped form. */
export function formatUserCode(code: UserCode): string {
  return code.length === 8 ? `${code.slice(0, 4)}-${code.slice(4)}` : code;
}

export function isExpired(snapshot: DeviceSnapshot, now: number): boolean {
  return !Number.isFinite(snapshot.expiresAtMs) || snapshot.expiresAtMs <= now;
}

function snapshotFrom(code: UserCode, approval: DeviceApproval): DeviceSnapshot {
  return {
    userCode: code,
    accountId: approval.accountId,
    clientId: approval.clientId,
    scopes: [...approval.scopes],
    expiresAtMs: approval.expiresAtMs,
  };
}

export function deviceReducer(
  envelope: DeviceEnvelope,
  action: DeviceAction,
): DeviceEnvelope {
  const { state, generation } = envelope;

  switch (action.type) {
    case "setCode": {
      // Any edit invalidates the reviewed snapshot and consent. An in-flight
      // lookup is ignored by the generation check in the component.
      const code = action.code;
      if (state.phase === "entry" && code === state.code) return envelope;
      return {
        state: { phase: "entry", code, failure: null },
        generation: generation + 1,
      };
    }
    case "lookupStart": {
      if (!action.code) return envelope;
      return {
        state: { phase: "lookingUp", code: action.code },
        generation: action.generation,
      };
    }
    case "lookupSuccess": {
      if (action.generation !== generation || state.phase !== "lookingUp") {
        return envelope;
      }
      return {
        state: {
          phase: "review",
          code: state.code,
          snapshot: snapshotFrom(state.code, action.approval),
          consent: false,
          notice: null,
        },
        generation,
      };
    }
    case "lookupFailure": {
      if (action.generation !== generation || state.phase !== "lookingUp") {
        return envelope;
      }
      return {
        state: { phase: "entry", code: state.code, failure: action.failure },
        generation,
      };
    }
    case "lookupSignIn": {
      if (action.generation !== generation || state.phase !== "lookingUp") {
        return envelope;
      }
      return {
        state: {
          phase: "signInRequired",
          code: state.code,
          reason: action.reason,
        },
        generation,
      };
    }
    case "consent": {
      if (state.phase !== "review") return envelope;
      return {
        state: { ...state, consent: action.value },
        generation,
      };
    }
    case "decideStart": {
      if (state.phase !== "review") return envelope;
      if (isExpired(state.snapshot, action.now)) {
        return {
          state: { phase: "entry", code: state.code, failure: "expired_code" },
          generation,
        };
      }
      if (
        action.decision === "approve" &&
        (!state.consent || unknownScopes(state.snapshot.scopes).length > 0)
      ) {
        return envelope;
      }
      return {
        state: {
          phase: "deciding",
          code: state.code,
          snapshot: state.snapshot,
          decision: action.decision,
        },
        generation,
      };
    }
    case "decideSuccess": {
      if (state.phase !== "deciding") return envelope;
      if (action.decision === "approve") {
        return {
          state: {
            phase: "approved",
            snapshot: state.snapshot,
            grantedScopes: [...action.scopes],
          },
          generation,
        };
      }
      return {
        state: { phase: "denied", snapshot: state.snapshot },
        generation,
      };
    }
    case "decideSignIn": {
      if (state.phase !== "deciding") return envelope;
      return {
        state: {
          phase: "signInRequired",
          code: state.code,
          reason: action.reason,
        },
        generation,
      };
    }
    case "decideFailure": {
      if (state.phase !== "deciding") return envelope;
      if (action.failure === "ambiguous") {
        return {
          state: {
            phase: "ambiguous",
            snapshot: state.snapshot,
            decision: state.decision,
          },
          generation,
        };
      }
      if (
        action.failure === "expired_code" ||
        action.failure === "unknown_code" ||
        action.failure === "changed"
      ) {
        return {
          state: {
            phase: "entry",
            code: state.code,
            failure: action.failure,
          },
          generation: generation + 1,
        };
      }
      return {
        state: {
          phase: "review",
          code: state.code,
          snapshot: state.snapshot,
          consent: false,
          notice: action.failure,
        },
        generation: generation + 1,
      };
    }
    case "expire": {
      if (state.phase !== "review") return envelope;
      return {
        state: { phase: "entry", code: state.code, failure: "expired_code" },
        generation: generation + 1,
      };
    }
    case "reset":
      return { state: { phase: "entry", code: "", failure: null }, generation };
    default:
      return envelope;
  }
}

/** Map an HTTP/transport failure into the state machine's closed vocabulary. */
export function lookupFailureFor(error: ApiError): LookupFailure {
  if (error.kind === "network") return "network";
  if (error.kind === "contract") return "contract";
  if (error.status === 429) return "rate_limited";
  if (error.status === 404 || error.code === "invalid_user_code") {
    return "unknown_code";
  }
  if (error.status === 403) return "forbidden";
  if (error.status >= 500) return "server";
  return "unknown_code";
}

export function decisionFailureFor(error: ApiError): DecisionFailure {
  if (error.kind === "network" || error.kind === "contract") return "ambiguous";
  if (error.status >= 500) return "ambiguous";
  if (error.status === 429) return "rate_limited";
  if (error.status === 404 || error.code === "invalid_user_code") {
    return "unknown_code";
  }
  if (error.status === 409 || error.code === "device_unavailable") {
    return "expired_code";
  }
  if (error.status === 422 || error.code === "invalid_device_request") {
    // The grant's client or scope set changed after the consent screen was
    // rendered. Force a fresh lookup instead of approving unseen values.
    return "changed";
  }
  return "rejected";
}
