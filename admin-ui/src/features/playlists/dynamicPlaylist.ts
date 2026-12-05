import type {
  DynamicPlaylistCreate,
  DynamicPlaylistDefinition,
  DynamicPlaylistResultPolicy,
} from "../../api/types";

/** The two immutable management scopes. A copy selects a scope; an existing
 * definition can never change it. */
export type PlaylistScope = "catalog" | "personal";

export type ResultOrder = DynamicPlaylistResultPolicy["order"];

export const RESULT_ORDERS: ReadonlyArray<{
  value: ResultOrder;
  label: string;
  hint: string;
}> = [
  { value: "title_asc", label: "Title A–Z", hint: "Case-insensitive title order" },
  { value: "title_desc", label: "Title Z–A", hint: "Reverse title order" },
  {
    value: "random",
    label: "Random",
    hint: "Stable for one evaluation; refresh to reshuffle",
  },
  {
    value: "play_count_desc",
    label: "Most played",
    hint: "Qualified current-account play count",
  },
  {
    value: "last_played_desc",
    label: "Recently played",
    hint: "Most recent qualified play first",
  },
  {
    value: "rating_desc",
    label: "Highest rated",
    hint: "Current-account rating first",
  },
];

export const RESULT_ORDER_LABEL: Record<ResultOrder, string> = Object.fromEntries(
  RESULT_ORDERS.map((order) => [order.value, order.label]),
) as Record<ResultOrder, string>;

export const MAX_TRACKS_MIN = 1;
export const MAX_TRACKS_MAX = 1_000;
export const DEFAULT_MAX_TRACKS = 100;
export const MAX_IMPORT_BYTES = 256 * 1024;
export const MQL_MAX_LENGTH = 2_000;

export type PlaylistDraft = {
  title: string;
  description: string;
  visibility: "private" | "public";
  isActive: boolean;
  mqlVersion: "mql/1";
  mqlQuery: string;
  resultPolicy: DynamicPlaylistResultPolicy;
};

/** Approved new-definition defaults: private, inactive, random order, 100 Tracks. */
export function defaultDraft(): PlaylistDraft {
  return {
    title: "",
    description: "",
    visibility: "private",
    isActive: false,
    mqlVersion: "mql/1",
    mqlQuery: "",
    resultPolicy: { order: "random", maxTracks: DEFAULT_MAX_TRACKS },
  };
}

export function draftFromDefinition(
  definition: DynamicPlaylistDefinition,
): PlaylistDraft {
  return {
    title: definition.title,
    description: definition.description ?? "",
    visibility: definition.visibility,
    isActive: definition.isActive,
    mqlVersion: "mql/1",
    mqlQuery: definition.mqlQuery ?? "",
    resultPolicy: definition.resultPolicy ?? {
      order: "random",
      maxTracks: DEFAULT_MAX_TRACKS,
    },
  };
}

/** Duplicate never inherits identity, owner, consent, artwork or source maps. */
export function copyDraftFromDefinition(
  definition: DynamicPlaylistDefinition,
): PlaylistDraft {
  const source = draftFromDefinition(definition);
  return {
    ...source,
    title: copyTitle(definition.title),
    visibility: "private",
    isActive: false,
  };
}

export function copyTitle(title: string): string {
  const prefix = "Copy of ";
  const bounded = Array.from(prefix + title)
    .slice(0, 200)
    .join("")
    .trim();
  return bounded;
}

export type TemplateKey = "favorites" | "rated" | "community" | "top_played";

export type PlaylistTemplate = {
  key: TemplateKey;
  label: string;
  mql: string;
  policy: DynamicPlaylistResultPolicy;
  visibility: "private" | "public";
  isActive: boolean;
  scopeNote: string;
};

/** Exact section 2.1 predicates. Only the synthetic top-played example also
 * fixes its ordering and private/inactive state; the other templates keep the
 * draft's visibility and lifecycle so a template never silently publishes or
 * activates a definition. */
export const PLAYLIST_TEMPLATES: ReadonlyArray<PlaylistTemplate> = [
  {
    key: "favorites",
    label: "My favorites",
    mql: "preference.favorite = true",
    policy: { order: "random", maxTracks: DEFAULT_MAX_TRACKS },
    visibility: "private",
    isActive: false,
    scopeNote:
      "Uses the current listener's favorite state, so the same public definition means different Tracks for each listener.",
  },
  {
    key: "rated",
    label: "My rated Tracks",
    mql: "preference.rating > 0",
    policy: { order: "random", maxTracks: DEFAULT_MAX_TRACKS },
    visibility: "private",
    isActive: false,
    scopeNote:
      "Uses the current listener's rating values; the values and counts stay private.",
  },
  {
    key: "community",
    label: "Community rated Tracks",
    mql: "community.has_rating = true",
    policy: { order: "random", maxTracks: DEFAULT_MAX_TRACKS },
    visibility: "private",
    isActive: false,
    scopeNote:
      "Uses only the existence of ratings from opted-in active accounts. No listener identity, value or count is exposed.",
  },
  {
    key: "top_played",
    label: "My top played Tracks",
    mql: "history.play_count > 0",
    policy: { order: "play_count_desc", maxTracks: DEFAULT_MAX_TRACKS },
    visibility: "private",
    isActive: false,
    scopeNote:
      "Counts qualified current-account plays only. This synthetic example stays private and inactive by default.",
  },
];

export function applyTemplate(
  draft: PlaylistDraft,
  template: PlaylistTemplate,
): PlaylistDraft {
  return {
    ...draft,
    mqlQuery: template.mql,
    resultPolicy: { ...template.policy },
    visibility: template.visibility,
    isActive: template.isActive,
  };
}

export function unicodeLength(value: string): number {
  return Array.from(value).length;
}

export type DraftFieldErrors = Partial<
  Record<"title" | "description" | "mqlQuery" | "maxTracks", string>
>;

/** Immediate local checks. Server MQL validation is deliberately separate. */
export function validateDraftLocal(draft: PlaylistDraft): DraftFieldErrors {
  const errors: DraftFieldErrors = {};
  const titleLength = unicodeLength(draft.title.trim());
  if (titleLength === 0) errors.title = "Enter a title.";
  else if (titleLength > 200) errors.title = "Use 200 characters or fewer.";
  if (unicodeLength(draft.description) > 2_000) {
    errors.description = "Use 2,000 characters or fewer.";
  }
  if (draft.mqlQuery.trim().length === 0) {
    errors.mqlQuery = "Enter an mql/1 predicate or choose a template.";
  } else if (unicodeLength(draft.mqlQuery) > MQL_MAX_LENGTH) {
    errors.mqlQuery = `Use ${MQL_MAX_LENGTH} characters or fewer.`;
  }
  const maxTracks = draft.resultPolicy.maxTracks;
  if (
    !Number.isInteger(maxTracks) ||
    maxTracks < MAX_TRACKS_MIN ||
    maxTracks > MAX_TRACKS_MAX
  ) {
    errors.maxTracks = `Enter a whole number from ${MAX_TRACKS_MIN} to ${MAX_TRACKS_MAX}.`;
  }
  return errors;
}

function boundedDescription(description: string): string | null {
  const trimmed = description.trim();
  return trimmed.length === 0 ? null : description;
}

export function createBody(draft: PlaylistDraft): DynamicPlaylistCreate {
  const description = boundedDescription(draft.description);
  return {
    title: draft.title.trim(),
    ...(description === null ? {} : { description }),
    visibility: draft.visibility,
    isActive: draft.isActive,
    mqlVersion: "mql/1",
    mqlQuery: draft.mqlQuery.trim(),
    resultPolicy: {
      order: draft.resultPolicy.order,
      maxTracks: draft.resultPolicy.maxTracks,
    },
  };
}

export function catalogUpdateBody(
  draft: PlaylistDraft,
  revision: number,
): DynamicPlaylistCreate & { revision: number } {
  const description = boundedDescription(draft.description);
  return {
    ...createBody(draft),
    // Catalog update is a complete replacement: an absent description keeps the
    // stored value, so an explicitly cleared field must be sent as null.
    ...(description === null ? { description: null } : { description }),
    revision,
  };
}

/** The legacy personal owner route is a partial patch. A blank field that the
 * stored definition did not have is omitted; an explicit clear is null. */
export function personalUpdateBody(
  draft: PlaylistDraft,
  revision: number,
  previous: { description: string | null },
): {
  revision: number;
  title: string;
  description?: string | null;
  visibility: "private" | "public";
  mqlQuery: string;
  resultPolicy: DynamicPlaylistResultPolicy;
} {
  const body: {
    revision: number;
    title: string;
    description?: string | null;
    visibility: "private" | "public";
    mqlQuery: string;
    resultPolicy: DynamicPlaylistResultPolicy;
  } = {
    revision,
    title: draft.title.trim(),
    visibility: draft.visibility,
    mqlQuery: draft.mqlQuery.trim(),
    resultPolicy: draft.resultPolicy,
  };
  if (draft.description.trim().length > 0) body.description = draft.description;
  else if ((previous.description ?? "").length > 0) body.description = null;
  return body;
}

export function policyLabel(policy: DynamicPlaylistResultPolicy | null): string {
  if (policy === null) return "Legacy result policy";
  return `${RESULT_ORDER_LABEL[policy.order]} · ${policy.maxTracks} Tracks`;
}

export function usesCommunityScope(mqlQuery: string | null | undefined): boolean {
  return /(?:^|[^\w.])community\./.test(mqlQuery ?? "");
}

export function hasExplicitPolicy(
  policy: DynamicPlaylistResultPolicy | null,
): policy is DynamicPlaylistResultPolicy {
  return policy !== null;
}

/** Convert one UTF-8 byte span (server diagnostics) to JS string offsets. The
 * walk is per code point so surrogate pairs, combining marks and non-Latin
 * text map to the containing character instead of splitting it. */
export function byteOffsetToCodeUnitIndex(text: string, byteOffset: number): number {
  if (!Number.isFinite(byteOffset) || byteOffset <= 0) return 0;
  const encoder = new TextEncoder();
  let bytes = 0;
  let index = 0;
  for (const character of text) {
    const width = encoder.encode(character).length;
    if (bytes + width > byteOffset) return index;
    bytes += width;
    index += character.length;
    if (bytes === byteOffset) return index;
  }
  return text.length;
}

export function utf8ByteLength(text: string): number {
  return new TextEncoder().encode(text).length;
}

export function diagnosticPosition(
  text: string,
  start: number,
  end: number,
): { start: number; end: number; line: number; column: number } {
  const startIndex = byteOffsetToCodeUnitIndex(text, start);
  const endIndex = Math.max(startIndex, byteOffsetToCodeUnitIndex(text, end));
  const prefix = text.slice(0, startIndex);
  const line = prefix.split("\n").length;
  const lastBreak = prefix.lastIndexOf("\n");
  const column = Array.from(prefix.slice(lastBreak + 1)).length + 1;
  return { start: startIndex, end: endIndex, line, column };
}

/** Bounded, sanitized ASCII-safe download stem. Control characters and path
 * separators never reach the suggested filename. */
export function sanitizeFilenameStem(
  title: string,
  fallback = "dynamic-playlist",
): string {
  const cleaned = title
    .replace(/[\p{Cc}\p{Cf}]/gu, " ")
    .replace(/[/\\:*?"<>|]/g, " ")
    .replace(/\s+/g, " ")
    .replace(/^\.+/, "")
    .trim();
  const bounded = Array.from(cleaned).slice(0, 100).join("").trim();
  const ascii = bounded
    .replace(/[^\x20-\x7e]/g, "")
    .replace(/\s+/g, " ")
    .trim();
  const stem = ascii.length > 0 ? ascii : fallback;
  return stem.replace(/[. ]+$/, "");
}

export function definitionFilename(title: string): string {
  return `${sanitizeFilenameStem(title)}.dynamic-playlist.json`;
}

export function snapshotFilename(title: string): string {
  return `${sanitizeFilenameStem(title)}.playlist-snapshot.json`;
}

/** An uploaded file's name is untrusted display text. Keep only the basename. */
export function displayBasename(name: string): string {
  const base = name.split(/[/\\]/).pop() ?? "";
  return base.replace(/[\p{Cc}\p{Cf}]/gu, "").slice(0, 120);
}

export type ParsedImport =
  { ok: true; document: Record<string, unknown> } | { ok: false; error: string };

export function parseImportText(text: string): ParsedImport {
  if (utf8ByteLength(text) > MAX_IMPORT_BYTES) {
    return {
      ok: false,
      error: "The definition is larger than the 256 KiB import limit.",
    };
  }
  if (text.trim().length === 0) {
    return { ok: false, error: "Paste a JSON definition or choose a file." };
  }
  let value: unknown;
  try {
    value = JSON.parse(text);
  } catch {
    return { ok: false, error: "The input is not valid JSON." };
  }
  if (typeof value !== "object" || value === null || Array.isArray(value)) {
    return { ok: false, error: "The definition document must be a JSON object." };
  }
  return { ok: true, document: value as Record<string, unknown> };
}

export type SnapshotDetection = {
  isSnapshot: boolean;
  title: string | null;
  explanation: string;
};

/** Recognizes an evaluated static artifact. It is deliberately not treated as
 * a dynamic definition: importing it as MQL would lose the captured Tracks. */
export function detectSnapshot(document: Record<string, unknown>): SnapshotDetection {
  const schema = typeof document.schema === "string" ? document.schema : "";
  const kind = typeof document.kind === "string" ? document.kind : "";
  const source =
    typeof document.source === "object" && document.source !== null
      ? (document.source as Record<string, unknown>)
      : null;
  const title =
    typeof document.title === "string"
      ? document.title
      : source && typeof source.id === "string"
        ? source.id
        : null;
  const isSnapshot =
    schema.startsWith("melodee-playlist-snapshot/") ||
    (kind === "static" && Array.isArray(document.entries));
  return {
    isSnapshot,
    title,
    explanation:
      "This is a static evaluated snapshot, not a dynamic definition. It captures ordered Tracks at one instant. " +
      "Use the documented CLI snapshot import to create a static playlist; this page does not create a dynamic definition from it.",
  };
}

export const MQL_OPERATOR_HELP: ReadonlyArray<{ syntax: string; meaning: string }> = [
  { syntax: "field = value", meaning: "Equality" },
  { syntax: "field != value", meaning: "Inequality" },
  { syntax: "field > value", meaning: "Greater than" },
  { syntax: "field >= value", meaning: "Greater than or equal" },
  { syntax: "field < value", meaning: "Less than" },
  { syntax: "field <= value", meaning: "Less than or equal" },
  { syntax: "a and b", meaning: "Both predicates must match" },
  { syntax: "a or b", meaning: "Either predicate matches" },
  { syntax: "not a", meaning: "Negate a predicate" },
  { syntax: "field in (a, b)", meaning: "Membership in a bounded list" },
];

export const MQL_EXAMPLES: ReadonlyArray<string> = [
  "preference.favorite = true",
  "preference.rating > 0",
  "community.has_rating = true",
  "history.play_count > 0",
  'genre = "jazz" and year >= 1970',
];

export function formatDurationMillis(millis: number | null | undefined): string {
  if (
    millis === null ||
    millis === undefined ||
    !Number.isFinite(millis) ||
    millis < 0
  ) {
    return "Unknown duration";
  }
  const totalSeconds = Math.round(millis / 1000);
  const hours = Math.floor(totalSeconds / 3600);
  const minutes = Math.floor((totalSeconds % 3600) / 60);
  const seconds = totalSeconds % 60;
  if (hours > 0) return `${hours}h ${minutes}m ${seconds}s`;
  if (minutes > 0) return `${minutes}m ${seconds}s`;
  return `${seconds}s`;
}

/** Duration coverage never converts unknown durations into known zero. */
export function durationCoverageLabel(
  resultCount: number,
  knownDurationMillis: number,
  unknownDurationCount: number,
): string {
  if (resultCount === 0) return "No evaluated Tracks";
  if (unknownDurationCount >= resultCount) {
    return `Duration unknown for all ${resultCount} evaluated Tracks`;
  }
  const known = `Known duration ${formatDurationMillis(knownDurationMillis)}`;
  return unknownDurationCount > 0
    ? `${known} · ${unknownDurationCount} Track${unknownDurationCount === 1 ? "" : "s"} with unknown duration`
    : `${known} · complete duration coverage`;
}

export function describeDraftDifferences(
  local: PlaylistDraft,
  server: PlaylistDraft,
): string[] {
  const differences: string[] = [];
  if (local.title.trim() !== server.title.trim()) differences.push("Title");
  if (local.description !== server.description) differences.push("Description");
  if (local.visibility !== server.visibility) differences.push("Visibility");
  if (local.isActive !== server.isActive) differences.push("Active state");
  if (local.mqlQuery.trim() !== server.mqlQuery.trim()) differences.push("MQL source");
  if (
    local.resultPolicy.order !== server.resultPolicy.order ||
    local.resultPolicy.maxTracks !== server.resultPolicy.maxTracks
  ) {
    differences.push("Result policy");
  }
  return differences;
}

/** Draft preview request. The server never accepts a listener account id. */
export function previewBody(draft: PlaylistDraft) {
  return {
    title: draft.title.trim(),
    ...(draft.description.trim().length > 0 ? { description: draft.description } : {}),
    visibility: draft.visibility,
    isActive: draft.isActive,
    mqlVersion: "mql/1" as const,
    mqlQuery: draft.mqlQuery.trim(),
    resultPolicy: {
      order: draft.resultPolicy.order,
      maxTracks: draft.resultPolicy.maxTracks,
    },
  };
}
