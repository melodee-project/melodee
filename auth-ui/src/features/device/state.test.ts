import { describe, expect, it } from "vitest";
import { ApiError } from "../../api/client";
import {
  decisionFailureFor,
  deviceReducer,
  formatUserCode,
  normalizeUserCode,
} from "./state";
import type { DeviceApproval } from "../../api/endpoints";
import type { DeviceEnvelope, DeviceState } from "./state";

const NOW = 1_800_000_000_000;

function entry(code = ""): DeviceEnvelope {
  return { state: { phase: "entry", code, failure: null }, generation: 0 };
}

function approval(overrides: Partial<DeviceApproval> = {}): DeviceApproval {
  return {
    accountId: "11111111-1111-4111-8111-111111111111",
    clientId: "melodee-cli",
    scopes: ["catalog.read"],
    expiresAtMs: NOW + 600_000,
    ...overrides,
  };
}

function reviewed(): DeviceEnvelope {
  const started = deviceReducer(entry("abcd-efgh"), {
    type: "lookupStart",
    code: "ABCDEFGH",
    generation: 1,
  });
  return deviceReducer(started, {
    type: "lookupSuccess",
    generation: 1,
    approval: approval(),
  });
}

function state(envelope: DeviceEnvelope): DeviceState {
  return envelope.state;
}

describe("device code normalization", () => {
  it("matches the API normalization", () => {
    expect(normalizeUserCode(" abcd-efgh ")).toBe("ABCDEFGH");
    expect(normalizeUserCode("ab_cd efgh!")).toBe("ABCDEFGH");
    expect(formatUserCode("ABCDEFGH")).toBe("ABCD-EFGH");
  });
});

describe("device consent state machine", () => {
  it("creates an immutable reviewed snapshot", () => {
    const envelope = reviewed();
    const current = state(envelope);
    expect(current.phase).toBe("review");
    if (current.phase !== "review") return;
    expect(current.snapshot.userCode).toBe("ABCDEFGH");
    expect(current.snapshot.accountId).toBe(approval().accountId);
    expect(current.snapshot.expiresAtMs).toBe(NOW + 600_000);
    expect(current.consent).toBe(false);
  });

  it("resets consent and the snapshot when the code changes", () => {
    const consented = deviceReducer(reviewed(), {
      type: "consent",
      value: true,
    });
    const edited = deviceReducer(consented, {
      type: "setCode",
      code: "ZZZZ-ZZZZ",
    });
    expect(state(edited).phase).toBe("entry");
    expect(state(edited)).toMatchObject({ failure: null });
    if (state(edited).phase === "review") {
      throw new Error("review must be cleared");
    }
  });

  it("clears consent when a new lookup changes client, scopes or expiry", () => {
    const consented = deviceReducer(reviewed(), {
      type: "consent",
      value: true,
    });
    const started = deviceReducer(consented, {
      type: "lookupStart",
      code: "ABCDEFGH",
      generation: 2,
    });
    const changed = deviceReducer(started, {
      type: "lookupSuccess",
      generation: 2,
      approval: approval({
        clientId: "melodee-automation",
        scopes: ["providers.read"],
        expiresAtMs: NOW + 900_000,
      }),
    });
    const current = state(changed);
    expect(current.phase).toBe("review");
    if (current.phase !== "review") return;
    expect(current.consent).toBe(false);
    expect(current.snapshot.clientId).toBe("melodee-automation");
    expect(current.snapshot.scopes).toEqual(["providers.read"]);
    expect(current.snapshot.expiresAtMs).toBe(NOW + 900_000);
  });

  it("ignores out-of-order lookup responses", () => {
    const started = deviceReducer(entry("AAAA"), {
      type: "lookupStart",
      code: "AAAA",
      generation: 1,
    });
    const second = deviceReducer(started, {
      type: "lookupStart",
      code: "BBBB",
      generation: 2,
    });
    const stale = deviceReducer(second, {
      type: "lookupSuccess",
      generation: 1,
      approval: approval(),
    });
    const current = state(stale);
    expect(current.phase).toBe("lookingUp");
    if (current.phase === "lookingUp") {
      expect(current.code).toBe("BBBB");
    }
  });

  it("requires explicit consent for approval", () => {
    const current = reviewed();
    const blocked = deviceReducer(current, {
      type: "decideStart",
      decision: "approve",
      now: NOW,
    });
    expect(state(blocked).phase).toBe("review");
    const consented = deviceReducer(current, {
      type: "consent",
      value: true,
    });
    const allowed = deviceReducer(consented, {
      type: "decideStart",
      decision: "approve",
      now: NOW,
    });
    expect(state(allowed).phase).toBe("deciding");
  });

  it("blocks approval of unknown scopes even with consent", () => {
    const started = deviceReducer(entry("ABCD-EFGH"), {
      type: "lookupStart",
      code: "ABCDEFGH",
      generation: 1,
    });
    const unusual = deviceReducer(started, {
      type: "lookupSuccess",
      generation: 1,
      approval: approval({ scopes: ["catalog.read", "future.scope"] }),
    });
    const consented = deviceReducer(unusual, { type: "consent", value: true });
    const blocked = deviceReducer(consented, {
      type: "decideStart",
      decision: "approve",
      now: NOW,
    });
    expect(state(blocked).phase).toBe("review");
  });

  it("does not approve after local expiry", () => {
    const current = reviewed();
    const expired = deviceReducer(current, { type: "expire" });
    const currentState = state(expired);
    expect(currentState.phase).toBe("entry");
    if (currentState.phase === "entry") {
      expect(currentState.failure).toBe("expired_code");
    }
  });

  it("never claims success on an ambiguous decision", () => {
    const consented = deviceReducer(reviewed(), {
      type: "consent",
      value: true,
    });
    const deciding = deviceReducer(consented, {
      type: "decideStart",
      decision: "approve",
      now: NOW,
    });
    const failed = deviceReducer(deciding, {
      type: "decideFailure",
      failure: "ambiguous",
      now: NOW,
    });
    expect(state(failed).phase).toBe("ambiguous");
  });

  it("returns to review with consent cleared after a rejected retry", () => {
    const consented = deviceReducer(reviewed(), {
      type: "consent",
      value: true,
    });
    const deciding = deviceReducer(consented, {
      type: "decideStart",
      decision: "deny",
      now: NOW,
    });
    const failed = deviceReducer(deciding, {
      type: "decideFailure",
      failure: "rate_limited",
      now: NOW,
    });
    const current = state(failed);
    expect(current.phase).toBe("review");
    if (current.phase === "review") {
      expect(current.consent).toBe(false);
      expect(current.notice).toBe("rate_limited");
    }
  });

  it("marks sign-in as required without approving", () => {
    const current = reviewed();
    const decided = deviceReducer(current, {
      type: "consent",
      value: true,
    });
    const deciding = deviceReducer(decided, {
      type: "decideStart",
      decision: "approve",
      now: NOW,
    });
    const needs = deviceReducer(deciding, {
      type: "decideSignIn",
      reason: "recent_auth_required",
    });
    const currentState = state(needs);
    expect(currentState.phase).toBe("signInRequired");
    if (currentState.phase === "signInRequired") {
      expect(currentState.reason).toBe("recent_auth_required");
    }
  });
});

describe("device grant review binding", () => {
  it("returns to lookup when the reviewed client or scopes changed", () => {
    const consented = deviceReducer(reviewed(), {
      type: "consent",
      value: true,
    });
    const deciding = deviceReducer(consented, {
      type: "decideStart",
      decision: "approve",
      now: NOW,
    });
    const failed = deviceReducer(deciding, {
      type: "decideFailure",
      failure: "changed",
      now: NOW,
    });
    expect(state(failed)).toMatchObject({ phase: "entry", failure: "changed" });
  });

  it("maps the API's unprocessable review mismatch to a changed grant", () => {
    const error = new ApiError({
      kind: "http",
      status: 422,
      code: "invalid_device_request",
    });
    expect(decisionFailureFor(error)).toBe("changed");
  });
});
