const DASH = "—";

export function formatBytes(bytes: number | null | undefined): string {
  if (bytes === null || bytes === undefined || !Number.isFinite(bytes)) return DASH;
  if (bytes < 0) return DASH;
  const units = ["B", "KB", "MB", "GB", "TB", "PB"];
  let value = bytes;
  let unit = 0;
  while (value >= 1000 && unit < units.length - 1) {
    value /= 1000;
    unit += 1;
  }
  const digits = unit === 0 ? 0 : value >= 100 ? 0 : value >= 10 ? 1 : 2;
  return `${value.toLocaleString(undefined, {
    minimumFractionDigits: digits,
    maximumFractionDigits: digits,
  })} ${units[unit]}`;
}

/** Binary-unit byte formatting for server-configured limits (KiB/MiB/GiB). */
export function formatBinaryBytes(bytes: number | null | undefined): string {
  if (bytes === null || bytes === undefined || !Number.isFinite(bytes)) return DASH;
  if (bytes < 0) return DASH;
  const units = ["B", "KiB", "MiB", "GiB", "TiB", "PiB"];
  let value = bytes;
  let unit = 0;
  while (value >= 1024 && unit < units.length - 1) {
    value /= 1024;
    unit += 1;
  }
  const digits = unit === 0 ? 0 : value >= 100 ? 0 : value >= 10 ? 1 : 2;
  return `${value.toLocaleString(undefined, {
    minimumFractionDigits: 0,
    maximumFractionDigits: digits,
  })} ${units[unit]}`;
}

export function formatCount(value: number | null | undefined): string {
  if (value === null || value === undefined || !Number.isFinite(value)) return DASH;
  return value.toLocaleString();
}

export function formatInteger(value: number | null | undefined): string {
  if (value === null || value === undefined || !Number.isInteger(value)) return DASH;
  return String(value);
}

export function formatPercent(value: number | null | undefined): string {
  if (value === null || value === undefined || !Number.isFinite(value)) return DASH;
  return `${Math.round(value)}%`;
}

/** A bounded progress width. Values outside 0..100 are clamped for the bar only;
 * the text keeps the actual server value and never fabricates a bound. */
export function boundedPercent(value: number | null | undefined): number | null {
  if (value === null || value === undefined || !Number.isFinite(value)) return null;
  return Math.max(0, Math.min(100, value));
}

/** Duration from milliseconds. Returns null for an unknown duration. */
export function formatDuration(ms: number | null | undefined): string {
  if (ms === null || ms === undefined || !Number.isFinite(ms) || ms < 0) return DASH;
  const totalSeconds = Math.round(ms / 1000);
  const hours = Math.floor(totalSeconds / 3600);
  const minutes = Math.floor((totalSeconds % 3600) / 60);
  const seconds = totalSeconds % 60;
  if (hours > 0) {
    return `${hours}:${String(minutes).padStart(2, "0")}:${String(seconds).padStart(2, "0")}`;
  }
  return `${minutes}:${String(seconds).padStart(2, "0")}`;
}

/**
 * Human-readable time since a process start timestamp.
 *
 * The value is derived from the server-reported start time, never inferred from
 * the time this page was opened. Returns null when the start time is unknown.
 */
export function formatUptime(
  startedAtMillis: number | null | undefined,
  now: number = Date.now(),
): string | null {
  if (
    startedAtMillis === null ||
    startedAtMillis === undefined ||
    !Number.isFinite(startedAtMillis) ||
    startedAtMillis <= 0 ||
    !Number.isFinite(now)
  ) {
    return null;
  }
  const elapsed = Math.max(0, now - startedAtMillis);
  const totalSeconds = Math.floor(elapsed / 1000);
  if (totalSeconds < 60) return `${totalSeconds}s`;
  const days = Math.floor(totalSeconds / 86_400);
  const hours = Math.floor((totalSeconds % 86_400) / 3600);
  const minutes = Math.floor((totalSeconds % 3600) / 60);
  const parts: string[] = [];
  if (days > 0) parts.push(`${days}d`);
  if (hours > 0) parts.push(`${hours}h`);
  parts.push(`${minutes}m`);
  return parts.join(" ");
}

export function formatInterval(ms: number | null | undefined): string {
  if (ms === null || ms === undefined || !Number.isFinite(ms) || ms <= 0) return DASH;
  if (ms % 3_600_000 === 0) return `${ms / 3_600_000} h`;
  if (ms % 60_000 === 0) return `${ms / 60_000} min`;
  if (ms % 1000 === 0) return `${ms / 1000} s`;
  return `${ms} ms`;
}

const dateTime = new Intl.DateTimeFormat(undefined, {
  year: "numeric",
  month: "short",
  day: "2-digit",
  hour: "2-digit",
  minute: "2-digit",
  second: "2-digit",
  timeZoneName: "short",
});

const dateOnly = new Intl.DateTimeFormat(undefined, {
  year: "numeric",
  month: "short",
  day: "2-digit",
});

const timeOnly = new Intl.DateTimeFormat(undefined, {
  hour: "2-digit",
  minute: "2-digit",
  second: "2-digit",
});

const utcDateTime = new Intl.DateTimeFormat("en-GB", {
  year: "numeric",
  month: "2-digit",
  day: "2-digit",
  hour: "2-digit",
  minute: "2-digit",
  second: "2-digit",
  timeZone: "UTC",
  timeZoneName: "short",
  hour12: false,
});

function validDate(ms: number | null | undefined): Date | null {
  if (ms === null || ms === undefined || !Number.isFinite(ms)) return null;
  const date = new Date(ms);
  return Number.isNaN(date.getTime()) ? null : date;
}

export function formatDateTime(ms: number | null | undefined): string {
  const date = validDate(ms);
  return date ? dateTime.format(date) : DASH;
}

export function formatDate(ms: number | null | undefined): string {
  const date = validDate(ms);
  return date ? dateOnly.format(date) : DASH;
}

export function formatTime(ms: number | null | undefined): string {
  const date = validDate(ms);
  return date ? timeOnly.format(date) : DASH;
}

export function formatUtc(ms: number | null | undefined): string {
  const date = validDate(ms);
  return date ? utcDateTime.format(date) : DASH;
}

export function utcTitle(ms: number | null | undefined): string | undefined {
  const date = validDate(ms);
  return date ? utcDateTime.format(date) : undefined;
}

/** Parse an API timestamp represented as an ISO string. */
export function parseTimestamp(value: string | null | undefined): number | null {
  if (!value) return null;
  const ms = Date.parse(value);
  return Number.isNaN(ms) ? null : ms;
}

export function formatIsoDateTime(value: string | null | undefined): string {
  return formatDateTime(parseTimestamp(value));
}

export function humanizeToken(value: string | null | undefined): string {
  if (!value) return DASH;
  const spaced = value.replace(/[._-]+/g, " ").trim();
  if (spaced.length === 0) return DASH;
  if (spaced.toLowerCase() === "ep") return "EP";
  return spaced.charAt(0).toUpperCase() + spaced.slice(1);
}

/** Operator-facing label for internal job/schedule kinds that have a product
 * name distinct from their storage token. */
export function jobKindLabel(value: string | null | undefined): string {
  if (value === "artwork_search") return "Find missing artwork";
  if (value === "musicbrainz_sync") return "MusicBrainz database sync";
  return humanizeToken(value);
}

export function formatHttpUrl(url: string | null | undefined): string {
  if (!url) return DASH;
  return url;
}

export function shortId(value: string, head = 8): string {
  return value.length > head ? value.slice(0, head) : value;
}

export const EMPTY = DASH;
