import { describe, expect, it } from "vitest";
import {
  DEFAULT_DASHBOARD_REFRESH_SECONDS,
  MAX_DASHBOARD_REFRESH_SECONDS,
  readDashboardRefreshSeconds,
} from "./runtime-config";

describe("dashboard refresh configuration", () => {
  it("defaults to one minute when unset", () => {
    expect(readDashboardRefreshSeconds(undefined)).toBe(60);
    expect(DEFAULT_DASHBOARD_REFRESH_SECONDS).toBe(60);
    expect(readDashboardRefreshSeconds("")).toBe(60);
    expect(readDashboardRefreshSeconds("   ")).toBe(60);
  });

  it("accepts a positive whole number of seconds", () => {
    expect(readDashboardRefreshSeconds("1")).toBe(1);
    expect(readDashboardRefreshSeconds("30")).toBe(30);
    expect(readDashboardRefreshSeconds("300")).toBe(300);
    expect(readDashboardRefreshSeconds(MAX_DASHBOARD_REFRESH_SECONDS)).toBe(
      MAX_DASHBOARD_REFRESH_SECONDS,
    );
  });

  it("treats zero as explicitly disabled", () => {
    expect(readDashboardRefreshSeconds("0")).toBe(0);
  });

  it("falls back to the default for malformed or out-of-range values", () => {
    expect(readDashboardRefreshSeconds("60s")).toBe(60);
    expect(readDashboardRefreshSeconds("1.5")).toBe(60);
    expect(readDashboardRefreshSeconds("-30")).toBe(60);
    expect(readDashboardRefreshSeconds("abc")).toBe(60);
    expect(readDashboardRefreshSeconds(String(MAX_DASHBOARD_REFRESH_SECONDS + 1))).toBe(
      60,
    );
  });
});
