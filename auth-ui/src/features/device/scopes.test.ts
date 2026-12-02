import { describe, expect, it } from "vitest";
import { AUTOMATION_SCOPES } from "../../api/schemas";
import {
  SUPPORTED_SCOPE_IDS,
  describeScope,
  hasElevatedScope,
  unknownScopes,
} from "./scopes";

describe("device scope vocabulary", () => {
  it("describes every published scope exactly once", () => {
    const published = [
      "catalog.read",
      "catalog.favorite.write",
      "playback.report",
      "reporting.read",
      "operations.read",
      "operations.write",
      "catalog.admin.read",
      "catalog.admin.write",
      "providers.read",
      "providers.write",
      "listener.read",
      "listener.write",
    ];
    for (const scope of published) {
      expect(describeScope(scope)?.id).toBe(scope);
      expect(describeScope(scope)?.description.length).toBeGreaterThan(10);
    }
    expect(unknownScopes(published)).toEqual([]);
  });

  it("stays in lockstep with the contract scope enum", () => {
    expect([...AUTOMATION_SCOPES]).toEqual([...SUPPORTED_SCOPE_IDS]);
    expect(SUPPORTED_SCOPE_IDS).toHaveLength(12);
  });

  it("distinguishes elevated scopes", () => {
    expect(hasElevatedScope(["catalog.read"])).toBe(false);
    expect(hasElevatedScope(["catalog.read", "operations.write"])).toBe(true);
    expect(hasElevatedScope(["providers.read"])).toBe(true);
    expect(hasElevatedScope(["listener.write"])).toBe(false);
  });

  it("fails safely for unknown scopes", () => {
    expect(describeScope("unknown.scope")).toBeNull();
    expect(unknownScopes(["catalog.read", "unknown.scope"])).toEqual(["unknown.scope"]);
  });
});
