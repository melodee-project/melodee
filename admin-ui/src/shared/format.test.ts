import { describe, expect, it } from "vitest";
import {
  boundedPercent,
  formatBinaryBytes,
  formatBytes,
  formatCount,
  formatDuration,
  formatInterval,
  humanizeToken,
  parseTimestamp,
  shortId,
} from "./format";

describe("format", () => {
  it("formats byte counts with explicit units and never substitutes zero", () => {
    expect(formatBytes(0)).toBe("0 B");
    expect(formatBytes(1500)).toBe("1.50 KB");
    expect(formatBytes(null)).toBe("—");
    expect(formatBytes(undefined)).toBe("—");
    expect(formatBytes(-1)).toBe("—");
  });

  it("formats server-configured binary limits with IEC units", () => {
    expect(formatBinaryBytes(52_428_800)).toBe("50 MiB");
    expect(formatBinaryBytes(1_500)).toBe("1.46 KiB");
    expect(formatBinaryBytes(null)).toBe("—");
  });

  it("formats counts and durations", () => {
    expect(formatCount(548216)).toMatch(/548[,.]216/);
    expect(formatCount(null)).toBe("—");
    expect(formatDuration(272000)).toBe("4:32");
    expect(formatDuration(3_723_000)).toBe("1:02:03");
    expect(formatDuration(null)).toBe("—");
  });

  it("formats intervals from actual milliseconds", () => {
    expect(formatInterval(3_600_000)).toBe("1 h");
    expect(formatInterval(90_000)).toBe("90 s");
    expect(formatInterval(0)).toBe("—");
  });

  it("bounds progress for the bar without changing the value model", () => {
    expect(boundedPercent(150)).toBe(100);
    expect(boundedPercent(-4)).toBe(0);
    expect(boundedPercent(null)).toBeNull();
  });

  it("humanizes known tokens while preserving unknown values", () => {
    expect(humanizeToken("import_state")).toBe("Import state");
    expect(humanizeToken("x-custom")).toBe("X custom");
    expect(humanizeToken("")).toBe("—");
  });

  it("parses timestamps and short ids safely", () => {
    expect(parseTimestamp("2026-11-30T00:00:00Z")).toBe(1795996800000);
    expect(parseTimestamp("not-a-date")).toBeNull();
    expect(shortId("0123456789abcdef")).toBe("01234567");
  });
});
