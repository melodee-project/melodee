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

export type NavLeaf = {
  label: string;
  to: string;
  /** External links point at the separately served Melodee Auth UI. */
  external?: boolean;
  match?: readonly string[];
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

export const TOP_TABS: ReadonlyArray<{ key: TopKey; label: string; to: string }> = [
  { key: "dashboard", label: "Dashboard", to: "/" },
  { key: "library", label: "Library", to: "/library/tracks" },
  { key: "ingest", label: "Ingest", to: "/operations/jobs" },
  { key: "devices", label: "Devices", to: "/access/devices" },
  { key: "access-api", label: "Access", to: "/access/accounts" },
  { key: "storage", label: "Storage", to: "/storage/volumes" },
  { key: "reports", label: "Reports", to: "/reports/catalog" },
  { key: "system", label: "System", to: "/system/status" },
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
    leaves: [
      { label: "Tracks", to: "/library/tracks", match: ["/library/tracks"] },
      { label: "Artists", to: "/library/artists", match: ["/library/artists"] },
      { label: "Releases", to: "/library/releases", match: ["/library/releases"] },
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
    leaves: [
      { label: "Inbound", to: "/ingest/inbound", match: ["/ingest/inbound"] },
      { label: "Queue Ingest", to: "/ingest/new", match: ["/ingest/new"] },
      { label: "Normalize", to: "/ingest/normalize", match: ["/ingest/normalize"] },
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
      { label: "My Sessions", to: "/access/devices", match: ["/access/devices"] },
      { label: "Device Consent", to: "/auth/device", external: true },
    ],
  },
  {
    key: "access",
    label: "Users & Access",
    icon: IconUsers,
    to: "/access/accounts",
    top: "access-api",
    match: ["/access/accounts", "/access/compatibility"],
    leaves: [
      { label: "Accounts", to: "/access/accounts", match: ["/access/accounts"] },
      {
        label: "Compatibility Credentials",
        to: "/access/compatibility",
        match: ["/access/compatibility"],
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
      },
    ],
  },
  {
    key: "storage",
    label: "Storage",
    icon: IconDatabase,
    to: "/storage/volumes",
    top: "storage",
    match: ["/storage"],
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
    leaves: [
      { label: "Catalog", to: "/reports/catalog", match: ["/reports/catalog"] },
      { label: "Ingestion", to: "/reports/ingestion", match: ["/reports/ingestion"] },
      { label: "Storage", to: "/reports/storage", match: ["/reports/storage"] },
      { label: "Quality", to: "/reports/quality", match: ["/reports/quality"] },
      { label: "Providers", to: "/reports/providers", match: ["/reports/providers"] },
      { label: "Jobs", to: "/reports/jobs", match: ["/reports/jobs"] },
      { label: "Snapshots", to: "/reports/snapshots", match: ["/reports/snapshots"] },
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
        label: "Notifications",
        to: "/system/notifications",
        match: ["/system/notifications"],
      },
      { label: "Legacy Migration", to: "/system/legacy", match: ["/system/legacy"] },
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
