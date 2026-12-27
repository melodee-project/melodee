import { describe, expect, it } from "vitest";
import {
  activeGroup,
  activeLeaf,
  buildNavigation,
  NAV_GROUPS,
  pathRequirement,
  satisfiesRequirement,
  TOP_TABS,
} from "./navigation";
import type { AccountCapability } from "../api/types";
import type { CapabilityState } from "../features/access/access-context";

function capabilities(
  granted: AccountCapability[],
): Record<AccountCapability, CapabilityState> {
  const map = {} as Record<AccountCapability, CapabilityState>;
  for (const capability of [
    "admin_catalog",
    "admin_jobs",
    "admin_storage",
    "admin_accounts",
    "admin_providers",
    "admin_reports",
  ] as AccountCapability[]) {
    map[capability] = granted.includes(capability) ? "granted" : "denied";
  }
  return map;
}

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
    expect(activeLeaf("/reports/now-playing")?.label).toBe("Now Playing");
    expect(activeLeaf("/settings/profile")).toBeNull();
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

  it("keeps child navigation items in alphabetical order for every group", () => {
    for (const group of NAV_GROUPS) {
      const labels = group.leaves.map((leaf) => leaf.label);
      const sorted = [...labels].sort((a, b) =>
        a.localeCompare(b, "en", { sensitivity: "base" }),
      );
      expect(labels).toEqual(sorted);
    }
    const library = NAV_GROUPS.find((group) => group.key === "library");
    const libraryLabels = library?.leaves.map((leaf) => leaf.label) ?? [];
    expect(libraryLabels.indexOf("Curations")).toBeLessThan(
      libraryLabels.indexOf("Tracks"),
    );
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

describe("dynamic playlist route capability", () => {
  it("places Dynamic Playlists as a Library leaf requiring admin_catalog", () => {
    const library = NAV_GROUPS.find((group) => group.key === "library");
    const leaf = library?.leaves.find((item) => item.label === "Dynamic Playlists");
    expect(leaf?.to).toBe("/library/playlists");
    expect(leaf?.requires).toEqual(["admin_catalog"]);
    expect(activeGroup("/library/playlists")?.key).toBe("library");
    expect(activeGroup("/library/playlists/abc/edit")?.key).toBe("library");
    expect(activeLeaf("/library/playlists")?.label).toBe("Dynamic Playlists");
    expect(activeLeaf("/library/playlists/abc/edit")?.label).toBe("Dynamic Playlists");
  });

  it("requires admin_catalog for list, new, import, detail and edit deep links", () => {
    for (const path of [
      "/library/playlists",
      "/library/playlists/new",
      "/library/playlists/import",
      "/library/playlists/11111111-1111-4111-8111-111111111111",
      "/library/playlists/11111111-1111-4111-8111-111111111111/edit",
    ]) {
      const requirement = pathRequirement(path);
      expect(requirement.allOf).toContain("admin_catalog");
      expect(satisfiesRequirement(capabilities(["admin_catalog"]), requirement)).toBe(
        true,
      );
      expect(satisfiesRequirement(capabilities(["admin_reports"]), requirement)).toBe(
        false,
      );
    }
  });

  it("shows the Library leaf only with catalog authority", () => {
    const allowed = buildNavigation(capabilities(["admin_catalog"]));
    const denied = buildNavigation(capabilities(["admin_reports"]));
    expect(
      allowed.groups
        .flatMap((group) => group.leaves)
        .some((leaf) => leaf.label === "Dynamic Playlists"),
    ).toBe(true);
    expect(
      denied.groups
        .flatMap((group) => group.leaves)
        .some((leaf) => leaf.label === "Dynamic Playlists"),
    ).toBe(false);
  });
});
