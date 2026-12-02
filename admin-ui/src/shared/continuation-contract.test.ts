import { describe, expect, it } from "vitest";
import vectors from "./continuation-vectors.json";
import { parseContinuation } from "./continuation-contract";
import { safeReturnTo } from "./return-to";

/**
 * Shared rule vectors. The exact same JSON file is compiled into the Auth UI
 * and its tests; `scripts/check-cross-app.mjs` fails when the two copies or the
 * shared contract module differ, so a one-sided policy change cannot ship.
 */
describe("shared continuation contract", () => {
  it.each(vectors.parse)("parses $name", ({ input, expected }) => {
    expect(parseContinuation(input)).toEqual(expected);
  });

  it.each(vectors.adminContinuation)(
    "applies the Admin UI allowlist to $name",
    ({ input, expected }) => {
      expect(safeReturnTo(input)).toEqual(expected);
    },
  );
});
