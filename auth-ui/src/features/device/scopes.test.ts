import { describe, expect, it } from "vitest";
import { describeScope, hasElevatedScope, unknownScopes } from "./scopes";

describe("device scope vocabulary", () => {
  it("describes every published device scope exactly once", () => {
    const published = [
      "catalog.read",
      "catalog.favorite.write",
      "playback.report",
      "reporting.read",
      "operations.read",
      "operations.write",
      "catalog.admin.read",
      "catalog.admin.write",
    ];
    for (const scope of published) {
      expect(describeScope(scope)?.id).toBe(scope);
      expect(describeScope(scope)?.description.length).toBeGreaterThan(10);
    }
    expect(unknownScopes(published)).toEqual([]);
  });

  it("distinguishes elevated scopes", () => {
    expect(hasElevatedScope(["catalog.read"])).toBe(false);
    expect(hasElevatedScope(["catalog.read", "operations.write"])).toBe(true);
  });

  it("fails safely for unknown scopes", () => {
    expect(describeScope("unknown.scope")).toBeNull();
    expect(unknownScopes(["catalog.read", "unknown.scope"])).toEqual(["unknown.scope"]);
  });
});
