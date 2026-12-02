import { describe, expect, it } from "vitest";
import {
  clearContinuation,
  consumeContinuation,
  isAdminContinuation,
  rememberContinuation,
  safeContinuation,
} from "./continuation";

describe("safe continuation", () => {
  it("accepts the exact allowlisted Auth UI routes", () => {
    for (const path of [
      "/auth/device",
      "/auth/account",
      "/auth/account/contacts",
      "/auth/account/identities",
      "/auth/account/passkeys",
      "/auth/account/sessions",
      "/auth/account/automation",
      "/auth/account/compatibility",
    ]) {
      expect(safeContinuation(path)).toBe(path);
    }
  });

  it("accepts allowlisted Admin UI routes with functional query state", () => {
    expect(safeContinuation("/admin/")).toBe("/admin/");
    expect(safeContinuation("/admin")).toBe("/admin/");
    expect(safeContinuation("/admin/library/tracks/abc?tab=quality")).toBe(
      "/admin/library/tracks/abc?tab=quality",
    );
    expect(safeContinuation("/admin/search?q=tidal%20forms&limit=50")).toBe(
      "/admin/search?q=tidal+forms&limit=50",
    );
  });

  it("removes tracking and unknown administration query parameters", () => {
    expect(
      safeContinuation("/admin/library/tracks?utm_source=mail&utm_campaign=x&q=tidal"),
    ).toBe("/admin/library/tracks?q=tidal");
    expect(safeContinuation("/admin/library/tracks?gclid=abc")).toBe(
      "/admin/library/tracks",
    );
    expect(
      safeContinuation("/admin/library/tracks?returnTo=https%3A%2F%2Fevil.example"),
    ).toBe("/admin/library/tracks");
  });

  it.each([
    "https://evil.example/auth/device",
    "//evil.example/auth/device",
    "/\\evil.example",
    "/auth/device?userCode=ABCD",
    "/auth/device#fragment",
    "/auth/account/../../etc/passwd",
    "/auth/account/unknown",
    "/admin/unknown",
    "/admin/auth/login",
    "/admin/api/v1/admin/accounts",
    "/admin/library?utm_source=x#fragment",
    "/admin/library%2F..%2Fauth",
    "/admin/../auth/login",
    "/admin/library/",
    "javascript:alert(1)",
    "",
    null,
  ])("rejects %s", (candidate) => {
    expect(safeContinuation(candidate)).toBeNull();
  });

  it("remembers and consumes only a validated destination", () => {
    rememberContinuation("/auth/device");
    expect(consumeContinuation()).toBe("/auth/device");
    expect(consumeContinuation()).toBe("/auth/account");

    rememberContinuation("/admin/library/tracks?q=tidal&utm_source=mail");
    expect(consumeContinuation()).toBe("/admin/library/tracks?q=tidal");
  });

  it("ignores hostile remembered values", () => {
    window.sessionStorage.setItem("melodee.auth.continuation", "https://evil.example");
    expect(consumeContinuation()).toBe("/auth/account");
    clearContinuation();
    expect(window.sessionStorage.getItem("melodee.auth.continuation")).toBeNull();
  });

  it("identifies cross-application administration destinations", () => {
    expect(isAdminContinuation("/admin/")).toBe(true);
    expect(isAdminContinuation("/admin/library/tracks")).toBe(true);
    expect(isAdminContinuation("/auth/account")).toBe(false);
    expect(isAdminContinuation("/administrator")).toBe(false);
  });
});
