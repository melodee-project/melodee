import { describe, expect, it } from "vitest";
import vectors from "./continuation-vectors.json";
import { parseContinuation } from "./continuation-contract";
import { safeContinuation } from "../api/continuation";

/**
 * Shared rule vectors. The exact same JSON file is compiled into the Admin UI
 * and its tests; `scripts/check-cross-app.mjs` fails when the two copies or the
 * shared contract module differ, so a one-sided policy change cannot ship.
 */
describe("shared continuation contract", () => {
  it.each(vectors.parse)("parses $name", ({ input, expected }) => {
    expect(parseContinuation(input)).toEqual(expected);
  });

  it.each(vectors.authAdminContinuation)(
    "applies the Auth UI administration allowlist to $name",
    ({ input, expected }) => {
      expect(safeContinuation(`/admin${input}`)).toEqual(expected);
    },
  );

  it.each(vectors.authContinuation)(
    "applies the Auth UI account allowlist to $name",
    ({ input, expected }) => {
      expect(safeContinuation(input)).toEqual(expected);
    },
  );
});
