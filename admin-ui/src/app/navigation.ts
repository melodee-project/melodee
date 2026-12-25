import {
  IconActivity,
  IconAdjustments,
  IconApi,
  IconArrowsExchange,
  IconBell,
  IconCalendar,
  IconChartBar,
  IconDatabase,
  IconDeviceDesktop,
  IconFileText,
  IconFolder,
  IconLayoutDashboard,
  IconMusic,
  IconPhoto,
  IconPlugConnected,
  IconSearch,
  IconServer,
  IconSettings,
  IconShieldCheck,
  IconUpload,
  IconUsers,
} from "@tabler/icons-react";
import type { ComponentType } from "react";
import type { AccountCapability } from "../api/types";
import type { CapabilityState } from "../features/access/access-context";

export type NavLeaf = {
  label: string;
  to: string;
  /** External links point at the separately served Melodee Auth UI. */
  external?: boolean;
  match?: readonly string[];
  /** Additional effective capabilities required to show this leaf. */
  requires?: readonly AccountCapability[];
};

export type NavGroup = {
  key: string;
  label: string;
  icon: ComponentType<{
    size?: number | string;
    className?: string;
    "aria-hidden"?: boolean;
  }>;
  to: string;
  top: TopKey;
  match: readonly string[];
  leaves: readonly NavLeaf[];
  /** Effective capabilities that must all be granted to show this group. */
  requires?: readonly AccountCapability[];
  /** Top-navigation label when the group owns its top slot. */
  topLabel?: string;
};

export type TopKey =
  | "dashboard"
  | "library"
  | "ingest"
  | "devices"
  | "access-api"
  | "storage"
  | "reports"
  | "system";

/**
 * Header tabs mirror the approved Operations design: seven high-level areas.
 * Secondary groups (Users & Access, API & Integrations, Storage, System) stay in
 * the sidebar and map to the tab that owns them, so the header and sidebar
 * never present two competing navigation states.
 */
export const TOP_TABS: ReadonlyArray<{
  key: TopKey;
  label: string;
  to: string;
  icon: ComponentType<{ size?: number | string; "aria-hidden"?: boolean }>;
}> = [
  { key: "dashboard", label: "Dashboard", to: "/", icon: IconLayoutDashboard },
  { key: "library", label: "Library", to: "/library/tracks", icon: IconMusic },
  { key: "ingest", label: "Ingest", to: "/operations/jobs", icon: IconUpload },
  { key: "devices", label: "Devices", to: "/access/devices", icon: IconDeviceDesktop },
  { key: "access-api", label: "API", to: "/integrations/automation", icon: IconApi },
  { key: "reports", label: "Reports", to: "/reports/catalog", icon: IconChartBar },
  { key: "system", label: "Settings", to: "/system/status", icon: IconSettings },
];

export const NAV_GROUPS: readonly NavGroup[] = [
  {
    key: "overview",
    label: "Overview",
    icon: IconLayoutDashboard,
    to: "/",
    top: "dashboard",
    match: ["/"],
    leaves: [],
  },
  {
    key: "library",
    label: "Library",
    icon: IconMusic,
    to: "/library/tracks",
    top: "library",
    match: ["/library", "/corrections"],
    requires: ["admin_catalog"],
    leaves: [
      { label: "Tracks", to: "/library/tracks", match: ["/library/tracks"] },
      { label: "Artists", to: "/library/artists", match: ["/library/artists"] },
      {
        label: "Artist merges",
        to: "/library/artist-merges",
        match: ["/library/artist-merges"],
      },
      { label: "Releases", to: "/library/releases", match: ["/library/releases"] },
      {
        label: "Curations",
        to: "/library/curations",
        match: ["/library/curations"],
      },
      {
        label: "Release merges",
        to: "/library/release-merges",
        match: ["/library/release-merges"],
      },
      { label: "Shares", to: "/library/shares", match: ["/library/shares"] },
      {
        label: "Dynamic Playlists",
        to: "/library/playlists",
        match: ["/library/playlists"],
        requires: ["admin_catalog"],
      },
      {
        label: "Virtual Releases",
        to: "/library/releases/virtual",
        match: ["/library/releases/virtual"],
      },
      { label: "Reviews", to: "/corrections/reviews", match: ["/corrections/reviews"] },
      {
        label: "Merge Tracks",
        to: "/corrections/merge",
        match: ["/corrections/merge"],
      },
      {
        label: "Correction Transfer",
        to: "/corrections/transfer",
        match: ["/corrections/transfer"],
      },
    ],
  },
  {
    key: "ingest",
    label: "Ingest / Jobs",
    icon: IconUpload,
    to: "/operations/jobs",
    top: "ingest",
    match: ["/ingest", "/operations"],
    requires: ["admin_jobs"],
    leaves: [
      {
        label: "Inbound",
        to: "/ingest/inbound",
        match: ["/ingest/inbound"],
        requires: ["admin_storage"],
      },
      {
        label: "Queue Ingest",
        to: "/ingest/new",
        match: ["/ingest/new"],
        requires: ["admin_storage"],
      },
      {
        label: "Normalize",
        to: "/ingest/normalize",
        match: ["/ingest/normalize"],
        requires: ["admin_storage"],
      },
      {
        label: "File Inspector",
        to: "/ingest/file-inspector",
        match: ["/ingest/file-inspector"],
        requires: ["admin_storage"],
      },
      { label: "Jobs", to: "/operations/jobs", match: ["/operations/jobs"] },
      {
        label: "Job Controls",
        to: "/operations/job-controls",
        match: ["/operations/job-controls"],
      },
      {
        label: "Schedules",
        to: "/operations/schedules",
        match: ["/operations/schedules"],
      },
    ],
  },
  {
    key: "devices",
    label: "Devices",
    icon: IconDeviceDesktop,
    to: "/access/devices",
    top: "devices",
    match: ["/access/devices"],
    leaves: [
      {
        label: "Devices & Sessions",
        to: "/access/devices",
        match: ["/access/devices"],
      },
      { label: "Approve a device", to: "/auth/device", external: true },
    ],
  },
  {
    key: "access",
    label: "Users & Access",
    icon: IconUsers,
    to: "/access/accounts",
    top: "devices",
    match: ["/access/accounts", "/access/compatibility", "/access/mail-diagnostics"],
    requires: ["admin_accounts"],
    leaves: [
      { label: "Accounts", to: "/access/accounts", match: ["/access/accounts"] },
      {
        label: "Compatibility Credentials",
        to: "/access/compatibility",
        match: ["/access/compatibility"],
      },
      {
        label: "Authentication Mail",
        to: "/access/mail-diagnostics",
        match: ["/access/mail-diagnostics"],
      },
    ],
  },
  {
    key: "integrations",
    label: "API & Integrations",
    icon: IconApi,
    to: "/integrations/automation",
    top: "access-api",
    match: ["/integrations"],
    leaves: [
      {
        label: "Automation Credentials",
        to: "/integrations/automation",
        match: ["/integrations/automation", "/integrations/credentials"],
      },
      {
        label: "Provider Circuits",
        to: "/integrations/providers",
        match: ["/integrations/providers"],
        requires: ["admin_providers"],
      },
      {
        label: "MusicBrainz Database",
        to: "/integrations/musicbrainz",
        match: ["/integrations/musicbrainz"],
        requires: ["admin_catalog"],
      },
    ],
  },
  {
    key: "storage",
    label: "Storage",
    icon: IconDatabase,
    to: "/storage/volumes",
    top: "system",
    match: ["/storage"],
    requires: ["admin_storage"],
    leaves: [
      { label: "Volumes", to: "/storage/volumes", match: ["/storage/volumes"] },
      { label: "Assets", to: "/storage/assets", match: ["/storage/assets"] },
    ],
  },
  {
    key: "reports",
    label: "Reports",
    icon: IconChartBar,
    to: "/reports/catalog",
    top: "reports",
    match: ["/reports"],
    requires: ["admin_reports"],
    leaves: [
      {
        label: "Statistics",
        to: "/reports/statistics",
        match: ["/reports/statistics"],
      },
      {
        label: "Now Playing",
        to: "/reports/now-playing",
        match: ["/reports/now-playing"],
      },
      { label: "Catalog", to: "/reports/catalog", match: ["/reports/catalog"] },
      {
        label: "Completeness",
        to: "/reports/completeness",
        match: ["/reports/completeness"],
      },
      {
        label: "Releases without artwork",
        to: "/reports/releases/missing-artwork",
        match: ["/reports/releases/missing-artwork"],
      },
      {
        label: "Artists without artwork",
        to: "/reports/artists/missing-artwork",
        match: ["/reports/artists/missing-artwork"],
      },
      { label: "Ingestion", to: "/reports/ingestion", match: ["/reports/ingestion"] },
      { label: "Storage", to: "/reports/storage", match: ["/reports/storage"] },
      { label: "Quality", to: "/reports/quality", match: ["/reports/quality"] },
      { label: "Providers", to: "/reports/providers", match: ["/reports/providers"] },
      { label: "Jobs", to: "/reports/jobs", match: ["/reports/jobs"] },
      { label: "Snapshots", to: "/reports/snapshots", match: ["/reports/snapshots"] },
      { label: "Acclaim", to: "/reports/acclaim", match: ["/reports/acclaim"] },
      {
        label: "Curation analysis",
        to: "/reports/curations",
        match: ["/reports/curations"],
      },
    ],
  },
  {
    key: "system",
    label: "System",
    icon: IconSettings,
    to: "/system/status",
    top: "system",
    match: ["/system", "/settings"],
    leaves: [
      { label: "Status", to: "/system/status", match: ["/system/status"] },
      {
        label: "Doctor",
        to: "/system/doctor",
        match: ["/system/doctor"],
        requires: ["admin_jobs"],
      },
      {
        label: "Configuration",
        to: "/system/configuration",
        match: ["/system/configuration"],
        requires: ["admin_jobs"],
      },
      {
        label: "View Logs",
        to: "/system/logs",
        match: ["/system/logs"],
        requires: ["admin_jobs"],
      },
      {
        label: "Notifications",
        to: "/system/notifications",
        match: ["/system/notifications"],
        requires: ["admin_jobs"],
      },
      {
        label: "Legacy Migration",
        to: "/system/legacy",
        match: ["/system/legacy"],
        requires: ["admin_catalog"],
      },
      {
        label: "User State Import",
        to: "/system/legacy/user-state",
        match: ["/system/legacy/user-state"],
        requires: ["admin_accounts"],
      },
      {
        label: "Appearance",
        to: "/settings/appearance",
        match: ["/settings/appearance"],
      },
      {
        label: "Notification Preferences",
        to: "/settings/notifications",
        match: ["/settings/notifications"],
      },
    ],
  },
];

export function matchPrefix(pathname: string, prefixes: readonly string[]): boolean {
  return prefixes.some((prefix) => {
    if (prefix === "/") return pathname === "/";
    return pathname === prefix || pathname.startsWith(`${prefix}/`);
  });
}

export function activeGroup(pathname: string): NavGroup | null {
  let best: NavGroup | null = null;
  let bestLength = -1;
  for (const group of NAV_GROUPS) {
    for (const prefix of group.match) {
      const matches =
        prefix === "/"
          ? pathname === "/"
          : pathname === prefix || pathname.startsWith(`${prefix}/`);
      if (matches && prefix.length > bestLength) {
        best = group;
        bestLength = prefix.length;
      }
    }
  }
  return best;
}

export function activeLeaf(pathname: string): NavLeaf | null {
  let best: NavLeaf | null = null;
  let bestLength = -1;
  for (const group of NAV_GROUPS) {
    for (const leaf of group.leaves) {
      for (const prefix of leaf.match ?? [leaf.to]) {
        const matches =
          prefix === "/"
            ? pathname === "/"
            : pathname === prefix || pathname.startsWith(`${prefix}/`);
        if (matches && prefix.length > bestLength) {
          best = leaf;
          bestLength = prefix.length;
        }
      }
    }
  }
  return best;
}

export const NAV_ICONS = {
  bell: IconBell,
  search: IconSearch,
  activity: IconActivity,
  server: IconServer,
  folder: IconFolder,
  photo: IconPhoto,
  calendar: IconCalendar,
  adjustments: IconAdjustments,
  shield: IconShieldCheck,
  exchange: IconArrowsExchange,
  file: IconFileText,
  plug: IconPlugConnected,
  media: IconMusic,
};

export interface VisibleNavigation {
  tops: ReadonlyArray<{
    key: TopKey;
    label: string;
    to: string;
    icon: ComponentType<{ size?: number | string; "aria-hidden"?: boolean }>;
  }>;
  groups: ReadonlyArray<NavGroup>;
}

function capabilityGranted(
  capabilities: Record<AccountCapability, CapabilityState>,
  capability: AccountCapability,
): boolean {
  return capabilities[capability] === "granted";
}

function hasAll(
  capabilities: Record<AccountCapability, CapabilityState>,
  required: readonly AccountCapability[] | undefined,
): boolean {
  return (required ?? []).every((capability) =>
    capabilityGranted(capabilities, capability),
  );
}

/**
 * Reduce the navigation to what the server-reported effective capabilities
 * allow. Hiding a control is presentation only: every request the server
 * receives is still authorized independently.
 */
export function buildNavigation(
  capabilities: Record<AccountCapability, CapabilityState>,
): VisibleNavigation {
  const groups: NavGroup[] = [];
  for (const group of NAV_GROUPS) {
    if (!hasAll(capabilities, group.requires)) continue;
    const leaves = group.leaves.filter((leaf) => hasAll(capabilities, leaf.requires));
    groups.push({ ...group, leaves });
  }
  const tops: Array<{
    key: TopKey;
    label: string;
    to: string;
    icon: ComponentType<{ size?: number | string; "aria-hidden"?: boolean }>;
  }> = [];
  for (const tab of TOP_TABS) {
    const candidates = groups.filter((group) => group.top === tab.key);
    if (candidates.length === 0) continue;
    const primary = candidates.find((group) => group.to === tab.to) ?? candidates[0]!;
    tops.push({
      key: tab.key,
      label: primary.topLabel ?? tab.label,
      to: primary.to,
      icon: tab.icon,
    });
  }
  return { tops, groups };
}

export interface PathRequirement {
  /** Every listed capability must be granted for this page. */
  allOf: readonly AccountCapability[];
  groupLabel: string | null;
  leafLabel: string | null;
}

/**
 * The effective capabilities a direct route needs. Unknown routes have no
 * requirement so the normal not-found page can render.
 */
export function pathRequirement(pathname: string): PathRequirement {
  let bestGroup: { group: NavGroup; length: number } | null = null;
  for (const group of NAV_GROUPS) {
    for (const prefix of group.match) {
      if (!matchPrefix(pathname, [prefix])) continue;
      if (!bestGroup || prefix.length > bestGroup.length) {
        bestGroup = { group, length: prefix.length };
      }
    }
  }
  if (!bestGroup) return { allOf: [], groupLabel: null, leafLabel: null };

  let bestLeaf: { leaf: NavLeaf; length: number } | null = null;
  for (const leaf of bestGroup.group.leaves) {
    for (const prefix of leaf.match ?? [leaf.to]) {
      if (!matchPrefix(pathname, [prefix])) continue;
      if (!bestLeaf || prefix.length > bestLeaf.length) {
        bestLeaf = { leaf, length: prefix.length };
      }
    }
  }
  const leafRequires = bestLeaf?.leaf.requires ?? [];
  return {
    allOf: [...new Set([...(bestGroup.group.requires ?? []), ...leafRequires])],
    groupLabel: bestGroup.group.label,
    leafLabel: bestLeaf?.leaf.label ?? null,
  };
}

export function satisfiesRequirement(
  capabilities: Record<AccountCapability, CapabilityState>,
  requirement: PathRequirement,
): boolean {
  return hasAll(capabilities, requirement.allOf);
}
