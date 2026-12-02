import { describe, expect, it, beforeEach } from "vitest";
import { resetConfirmTokenCaptureForTests, takeConfirmToken } from "./confirm-token";

describe("confirm token capture", () => {
  beforeEach(() => {
    resetConfirmTokenCaptureForTests();
  });

  it("reads the token once and removes it from the visible URL", () => {
    window.history.replaceState(
      {},
      "",
      "/auth/magic-links/confirm?token=one-time-secret",
    );
    expect(takeConfirmToken()).toBe("one-time-secret");
    expect(window.location.pathname).toBe("/auth/magic-links/confirm");
    expect(window.location.search).toBe("");
    expect(window.location.href).not.toContain("one-time-secret");
    expect(takeConfirmToken()).toBe("one-time-secret");
  });

  it("loses the token after a simulated reload", () => {
    window.history.replaceState(
      {},
      "",
      "/auth/magic-links/confirm?token=one-time-secret",
    );
    expect(takeConfirmToken()).toBe("one-time-secret");
    resetConfirmTokenCaptureForTests();
    expect(takeConfirmToken()).toBeNull();
  });

  it("returns null when no token is present", () => {
    window.history.replaceState({}, "", "/auth/magic-links/confirm");
    expect(takeConfirmToken()).toBeNull();
  });
});
