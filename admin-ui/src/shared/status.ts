export type StatusTone =
  "neutral" | "success" | "warning" | "danger" | "info" | "primary";

export type StatusPresentation = {
  tone: StatusTone;
  label: string;
  tooltip?: string;
};

const JOB_STATES: Record<string, StatusPresentation> = {
  queued: { tone: "neutral", label: "Queued", tooltip: "Server state: queued" },
  running: { tone: "info", label: "Running", tooltip: "Server state: running" },
  succeeded: {
    tone: "success",
    label: "Completed",
    tooltip: "Server state: succeeded",
  },
  failed: { tone: "danger", label: "Failed", tooltip: "Server state: failed" },
  cancelled: {
    tone: "neutral",
    label: "Cancelled",
    tooltip: "Server state: cancelled",
  },
};

const REVIEW_STATES: Record<string, StatusPresentation> = {
  open: { tone: "warning", label: "Open", tooltip: "Server state: open" },
  resolved: { tone: "success", label: "Resolved", tooltip: "Server state: resolved" },
  rejected: { tone: "neutral", label: "Rejected", tooltip: "Server state: rejected" },
};

const VOLUME_STATES: Record<string, StatusPresentation> = {
  active: { tone: "success", label: "Active", tooltip: "Server state: active" },
  locked: { tone: "warning", label: "Locked", tooltip: "Server state: locked" },
  missing: { tone: "danger", label: "Missing", tooltip: "Server state: missing" },
};

const ASSET_STATES: Record<string, StatusPresentation> = {
  available: {
    tone: "success",
    label: "Available",
    tooltip: "Server lifecycle: available",
  },
  staged: { tone: "warning", label: "Staged", tooltip: "Server lifecycle: staged" },
  published: {
    tone: "success",
    label: "Published",
    tooltip: "Server lifecycle: published",
  },
  verified: {
    tone: "success",
    label: "Verified",
    tooltip: "Server lifecycle: verified",
  },
  failed: { tone: "danger", label: "Failed", tooltip: "Server lifecycle: failed" },
  moving: { tone: "info", label: "Moving", tooltip: "Server lifecycle: moving" },
  retired: { tone: "neutral", label: "Retired", tooltip: "Server lifecycle: retired" },
  reclaiming: {
    tone: "info",
    label: "Reclaiming",
    tooltip: "Server lifecycle: reclaiming",
  },
  reclaimed: {
    tone: "neutral",
    label: "Reclaimed",
    tooltip: "Server lifecycle: reclaimed",
  },
  quarantined: {
    tone: "danger",
    label: "Quarantined",
    tooltip: "Server lifecycle: quarantined",
  },
  unavailable: {
    tone: "danger",
    label: "Unavailable",
    tooltip: "Server availability: unavailable",
  },
};

const DELIVERY_STATES: Record<string, StatusPresentation> = {
  queued: { tone: "neutral", label: "Queued", tooltip: "Server state: queued" },
  sending: { tone: "info", label: "Sending", tooltip: "Server state: sending" },
  sent: { tone: "success", label: "Sent", tooltip: "Server state: sent" },
  failed: { tone: "danger", label: "Failed", tooltip: "Server state: failed" },
  suppressed: {
    tone: "neutral",
    label: "Suppressed",
    tooltip: "Server state: suppressed",
  },
};

const ACCOUNT_STATES: Record<string, StatusPresentation> = {
  active: { tone: "success", label: "Active", tooltip: "Server state: active" },
  disabled: { tone: "neutral", label: "Disabled", tooltip: "Server state: disabled" },
};

const CIRCUIT_STATES: Record<string, StatusPresentation> = {
  closed: { tone: "success", label: "Closed", tooltip: "Circuit accepts requests" },
  open: { tone: "danger", label: "Open", tooltip: "Circuit paused requests" },
  half_open: {
    tone: "warning",
    label: "Half open",
    tooltip: "Circuit is probing recovery",
  },
};

/**
 * Map an actual server state to the approved status semantics. Unknown values
 * are never inferred: they render neutral with the actual value preserved and a
 * tooltip explaining that the value is unrecognized.
 */
export function jobStatus(state: string, cancelRequested = false): StatusPresentation {
  const base = JOB_STATES[state] ?? unknown(state);
  if (cancelRequested && (state === "running" || state === "queued")) {
    return {
      ...base,
      tone: "warning",
      label: `${base.label} · cancellation requested`,
      tooltip:
        "A cancellation was requested; the job is not terminal until the server reports it.",
    };
  }
  return base;
}

export const reviewStatus = (state: string): StatusPresentation =>
  REVIEW_STATES[state] ?? unknown(state);

export const volumeStatus = (state: string): StatusPresentation =>
  VOLUME_STATES[state] ?? unknown(state);

export const assetStatus = (state: string): StatusPresentation =>
  ASSET_STATES[state] ?? unknown(state);

export const deliveryStatus = (state: string): StatusPresentation =>
  DELIVERY_STATES[state] ?? unknown(state);

export const accountStatus = (state: string): StatusPresentation =>
  ACCOUNT_STATES[state] ?? unknown(state);

export function circuitStatus(
  openedUntilMs: number | null,
  now = Date.now(),
): StatusPresentation {
  if (openedUntilMs === null || openedUntilMs === undefined)
    return CIRCUIT_STATES.closed!;
  return openedUntilMs > now ? CIRCUIT_STATES.open! : CIRCUIT_STATES.half_open!;
}

export function severityTone(severity: string): StatusTone {
  switch (severity) {
    case "critical":
      return "danger";
    case "warning":
      return "warning";
    case "info":
      return "info";
    default:
      return "neutral";
  }
}

function unknown(value: string): StatusPresentation {
  return {
    tone: "neutral",
    label: value || "Unknown",
    tooltip: `Unrecognized server state "${value}". No status was inferred.`,
  };
}

export const JOB_KINDS = [
  "ingest",
  "probe",
  "normalize",
  "reconcile",
  "publish",
  "import_state",
  "reassess",
  "cleanup",
  "report",
  "artwork_search",
] as const;

export const RELEASE_CLASSIFICATIONS = [
  "studio",
  "ep",
  "single",
  "live",
  "compilation",
  "remix",
  "soundtrack",
  "original_cast",
  "classical",
  "spoken_word",
  "other",
] as const;

export const OVERLAP_POLICIES = ["coalesce", "skip", "queue"] as const;

export const ARTIST_KINDS = [
  "person",
  "group",
  "ensemble",
  "orchestra",
  "choir",
  "organization",
] as const;

export const CAPABILITY_LABELS: Record<string, string> = {
  admin_jobs: "Jobs & operations",
  admin_catalog: "Catalog & corrections",
  admin_storage: "Storage",
  admin_providers: "Providers",
  admin_reports: "Reports",
  admin_accounts: "Accounts",
};

export const CAPABILITY_NAMES = [
  "admin_jobs",
  "admin_catalog",
  "admin_storage",
  "admin_providers",
  "admin_reports",
  "admin_accounts",
] as const;

export const AUTOMATION_SCOPE_LABELS: Record<string, string> = {
  "catalog.read": "Catalog read",
  "catalog.favorite.write": "Favorites write",
  "playback.report": "Playback reporting",
  "reporting.read": "Reporting read",
  "operations.read": "Operations read",
  "operations.write": "Operations write",
  "catalog.admin.read": "Catalog administration read",
  "catalog.admin.write": "Catalog administration write",
};
