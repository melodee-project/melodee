import { describe, expect, it } from "vitest";
import { activeGroup, activeLeaf, NAV_GROUPS, TOP_TABS } from "./navigation";

describe("navigation", () => {
  it("marks the longest matching group, including corrections under Library", () => {
    expect(activeGroup("/")?.key).toBe("overview");
    expect(activeGroup("/library/tracks")?.key).toBe("library");
    expect(activeGroup("/corrections/reviews/abc")?.key).toBe("library");
    expect(activeGroup("/operations/schedules/new")?.key).toBe("ingest");
    expect(activeGroup("/access/accounts")?.key).toBe("access");
    expect(activeGroup("/integrations/providers")?.key).toBe("integrations");
    expect(activeGroup("/storage/assets")?.key).toBe("storage");
    expect(activeGroup("/reports/ingestion")?.key).toBe("reports");
    expect(activeGroup("/settings/notifications")?.key).toBe("system");
  });

  it("selects the most specific nested link", () => {
    expect(activeLeaf("/library/releases/virtual")?.label).toBe("Virtual Releases");
    expect(activeLeaf("/library/releases/123")?.label).toBe("Releases");
    expect(activeLeaf("/library/artwork/maintenance")).toBeNull();
    expect(activeLeaf("/integrations/credentials/abc")?.label).toBe(
      "Automation Credentials",
    );
  });

  it("does not treat a prefix fragment as a route match", () => {
    expect(activeGroup("/reportsx")).toBeNull();
    expect(activeGroup("/libraryx")).toBeNull();
  });

  it("matches the seven approved header tabs", () => {
    expect(TOP_TABS.map((tab) => tab.key)).toEqual([
      "dashboard",
      "library",
      "ingest",
      "devices",
      "access-api",
      "reports",
      "system",
    ]);
    expect(TOP_TABS.map((tab) => tab.label)).toEqual([
      "Dashboard",
      "Library",
      "Ingest",
      "Devices",
      "API",
      "Reports",
      "Settings",
    ]);
  });

  it("maps secondary sidebar groups to one owning header tab", () => {
    expect(NAV_GROUPS.find((group) => group.key === "access")?.top).toBe("devices");
    expect(NAV_GROUPS.find((group) => group.key === "integrations")?.top).toBe(
      "access-api",
    );
    expect(NAV_GROUPS.find((group) => group.key === "storage")?.top).toBe("system");
    expect(NAV_GROUPS.find((group) => group.key === "system")?.top).toBe("system");
  });
});

describe("product language", () => {
  it("labels the device and session tasks by outcome", () => {
    const labels = NAV_GROUPS.flatMap((group) => [
      group.label,
      ...group.leaves.map((leaf) => leaf.label),
    ]);
    expect(labels).toContain("Devices & Sessions");
    expect(labels).toContain("Approve a device");
    expect(labels).not.toContain("My Sessions");
    expect(labels).not.toContain("Device Consent");
  });
});
