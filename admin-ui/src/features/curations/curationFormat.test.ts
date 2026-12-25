import { describe, expect, it } from "vitest";
import { formatAcclaim } from "./curationFormat";

describe("formatAcclaim", () => {
  it("rounds exact decimal strings half-up to two decimal places", () => {
    expect(formatAcclaim("128.639610")).toBe("128.64");
    expect(formatAcclaim("73.639610")).toBe("73.64");
    expect(formatAcclaim("99.995000")).toBe("100.00");
    expect(formatAcclaim("-1.235")).toBe("-1.24");
    expect(formatAcclaim("-0.001")).toBe("0.00");
    expect(formatAcclaim("42")).toBe("42.00");
    expect(formatAcclaim("0.999", 0)).toBe("1");
    expect(formatAcclaim(null)).toBe("—");
  });
});
