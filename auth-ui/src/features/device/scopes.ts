export interface ScopeDescription {
  readonly id: string;
  readonly label: string;
  readonly description: string;
  readonly elevated: boolean;
}

const SCOPES: Readonly<Record<string, Omit<ScopeDescription, "id">>> = {
  "catalog.read": {
    label: "Read the music catalog",
    description: "Browse artists, releases, tracks and search results.",
    elevated: false,
  },
  "catalog.favorite.write": {
    label: "Change your favorites",
    description: "Add and remove your own favorite tracks.",
    elevated: false,
  },
  "playback.report": {
    label: "Report playback",
    description: "Submit listening and playback events for your account.",
    elevated: false,
  },
  "reporting.read": {
    label: "Read reports",
    description: "View reporting and statistics permitted for this account.",
    elevated: true,
  },
  "operations.read": {
    label: "View operations",
    description: "View jobs, schedules, storage and operational status.",
    elevated: true,
  },
  "operations.write": {
    label: "Manage operations",
    description: "Change jobs, schedules, storage and operational settings.",
    elevated: true,
  },
  "catalog.admin.read": {
    label: "View catalog administration",
    description: "View administrative catalog data, reviews and corrections.",
    elevated: true,
  },
  "catalog.admin.write": {
    label: "Change catalog administration",
    description: "Modify administrative catalog data, reviews and corrections.",
    elevated: true,
  },
};

export function describeScope(id: string): ScopeDescription | null {
  const entry = SCOPES[id];
  return entry ? { id, ...entry } : null;
}

export function describeScopes(ids: readonly string[]): ScopeDescription[] {
  return ids.flatMap((id) => {
    const entry = describeScope(id);
    return entry ? [entry] : [];
  });
}

export function unknownScopes(ids: readonly string[]): string[] {
  return ids.filter((id) => describeScope(id) === null);
}

export function hasElevatedScope(ids: readonly string[]): boolean {
  return describeScopes(ids).some((scope) => scope.elevated);
}
