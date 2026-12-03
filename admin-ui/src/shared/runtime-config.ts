/**
 * Public, build-time administration configuration.
 *
 * Only non-secret values belong here. A deployment that does not set a value
 * gets the documented default; a malformed or out-of-range value falls back to
 * the default instead of producing an unsafe timer or a broken screen.
 */

/** Default dashboard auto-refresh interval: one minute. */
export const DEFAULT_DASHBOARD_REFRESH_SECONDS = 60;

/** Hard upper bound for the refresh interval (24 hours). */
export const MAX_DASHBOARD_REFRESH_SECONDS = 24 * 60 * 60;

/**
 * Parse the configured dashboard refresh interval.
 *
 * `0` explicitly disables automatic refresh. Negative, fractional, non-numeric
 * and over-limit values are rejected and resolve to the default.
 */
export function readDashboardRefreshSeconds(raw: unknown): number {
  if (raw === undefined || raw === null) return DEFAULT_DASHBOARD_REFRESH_SECONDS;
  const text = String(raw).trim();
  if (text === "") return DEFAULT_DASHBOARD_REFRESH_SECONDS;
  if (!/^\d+$/.test(text)) return DEFAULT_DASHBOARD_REFRESH_SECONDS;
  const seconds = Number(text);
  if (!Number.isSafeInteger(seconds)) return DEFAULT_DASHBOARD_REFRESH_SECONDS;
  if (seconds > MAX_DASHBOARD_REFRESH_SECONDS) {
    return DEFAULT_DASHBOARD_REFRESH_SECONDS;
  }
  return seconds;
}

/**
 * Dashboard autorefresh duration in seconds. Defaults to one minute and is
 * disabled only by the explicit value `0`.
 */
export const DASHBOARD_REFRESH_SECONDS = readDashboardRefreshSeconds(
  import.meta.env.VITE_DASHBOARD_REFRESH_SECONDS,
);
