import { describe, expect, it } from "vitest";
import { adminContinuation, currentReturnTo, safeReturnTo } from "./return-to";

describe("safeReturnTo", () => {
  it("accepts an internal administration path with functional query state", () => {
    expect(safeReturnTo("/library/tracks/abc?tab=quality")).toBe(
      "/library/tracks/abc?tab=quality",
    );
    expect(safeReturnTo("/search?q=tidal%20forms&limit=50&cursor=abc")).toBe(
      "/search?q=tidal+forms&limit=50&cursor=abc",
    );
    expect(safeReturnTo("/operations/jobs?state=queued&active=true")).toBe(
      "/operations/jobs?state=queued&active=true",
    );
    expect(safeReturnTo("/")).toBe("/");
  });

  it("removes tracking and unknown parameters instead of forwarding them", () => {
    expect(
      safeReturnTo("/library/tracks?utm_source=mail&utm_medium=email&q=tidal"),
    ).toBe("/library/tracks?q=tidal");
    expect(safeReturnTo("/library/tracks?gclid=abc&q=tidal")).toBe(
      "/library/tracks?q=tidal",
    );
    expect(safeReturnTo("/library/tracks?utm_source=mail")).toBe("/library/tracks");
    expect(safeReturnTo("/library/tracks?returnTo=https%3A%2F%2Fevil.example")).toBe(
      "/library/tracks",
    );
  });

  it("rejects external, protocol-relative, control, fragment and encoded paths", () => {
    expect(safeReturnTo("https://evil.example/")).toBeNull();
    expect(safeReturnTo("//evil.example/path")).toBeNull();
    expect(safeReturnTo("/\\evil")).toBeNull();
    expect(safeReturnTo("/library/\u0000tracks")).toBeNull();
    expect(safeReturnTo("/auth/login")).toBeNull();
    expect(safeReturnTo("/admin/")).toBeNull();
    expect(safeReturnTo("/library/tracks#secret")).toBeNull();
    expect(safeReturnTo("/library%2F..%2Fauth")).toBeNull();
    expect(safeReturnTo("/library/../auth")).toBeNull();
    expect(safeReturnTo("/library/tracks/")).toBeNull();
    expect(safeReturnTo("")).toBeNull();
    expect(safeReturnTo(null)).toBeNull();
    expect(safeReturnTo("/" + "a".repeat(600))).toBeNull();
  });

  it("rejects destinations outside the administration allowlist", () => {
    expect(safeReturnTo("/etc/passwd")).toBeNull();
    expect(safeReturnTo("/libraryx")).toBeNull();
    expect(safeReturnTo("/reportsx?utm_source=x")).toBeNull();
    expect(safeReturnTo("/api/v1/admin/accounts")).toBeNull();
    expect(safeReturnTo("/healthz")).toBeNull();
    expect(safeReturnTo("/auth/account")).toBeNull();
  });

  it("drops an overlong query value instead of forwarding it", () => {
    expect(safeReturnTo(`/search?q=${"a".repeat(250)}`)).toBe("/search");
    expect(safeReturnTo(`/search?q=${"a".repeat(250)}&limit=50`)).toBe(
      "/search?limit=50",
    );
  });
});

describe("admin continuation", () => {
  it("maps an internal path to the application mount point", () => {
    expect(adminContinuation("/")).toBe("/admin/");
    expect(adminContinuation("/library/tracks/abc?tab=quality")).toBe(
      "/admin/library/tracks/abc?tab=quality",
    );
    expect(adminContinuation("https://evil.example")).toBe("/admin/");
    expect(adminContinuation("/auth/login")).toBe("/admin/");
  });

  it("derives a safe continuation from the current location", () => {
    expect(currentReturnTo("/library/tracks", "?utm_source=mail&q=tidal")).toBe(
      "/library/tracks?q=tidal",
    );
    expect(currentReturnTo("/not-a-route", "?returnTo=%2F")).toBe("/");
  });
});
