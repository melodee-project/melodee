import { describe, expect, it } from "vitest";
import { validateResponse } from "./validate";

describe("response contract validation", () => {
  it("accepts a valid TrackDetail response", () => {
    const failures = validateResponse("getTrack", 200, {
      id: "7f3f6a6e-70e2-4f2b-9d26-7b0f31bff66e",
      title: "Tidal Forms",
      favorite: false,
      genres: ["Ambient"],
      revision: 1,
      credits: [],
      memberships: [],
      membershipTotal: 0,
      membershipsTruncated: false,
    });
    expect(failures).toEqual([]);
  });

  it("rejects a missing required field instead of coercing it", () => {
    const failures = validateResponse("getTrack", 200, { id: "x" });
    expect(failures.length).toBeGreaterThan(0);
    expect(failures[0]?.path).toContain("title");
  });

  it("rejects a wrong value type", () => {
    const failures = validateResponse("getTrack", 200, {
      id: "x",
      title: 42,
      favorite: "no",
      genres: [],
    });
    expect(failures.some((failure) => failure.path === "$.title")).toBe(true);
  });

  it("accepts additional forward-compatible fields", () => {
    const failures = validateResponse("getTrack", 200, {
      id: "x",
      title: "Title",
      favorite: true,
      genres: [],
      revision: 1,
      credits: [],
      memberships: [],
      membershipTotal: 0,
      membershipsTruncated: false,
      futureField: { anything: true },
    });
    expect(failures).toEqual([]);
  });

  it("fails closed when no success schema is registered", () => {
    const failures = validateResponse("notAnOperation", 200, {});
    expect(failures[0]?.expected).toContain("none is registered");
  });

  it("validates the supplemental session schema", () => {
    expect(
      validateResponse("listSessions", 200, [
        {
          id: "s1",
          method: "passkey",
          issuedAtMillis: 1,
          rotateAtMillis: 2,
          absoluteExpiryMillis: 3,
          current: true,
        },
      ]),
    ).toEqual([]);
    expect(validateResponse("listSessions", 200, [{ id: 1 }]).length).toBeGreaterThan(
      0,
    );
  });
});
