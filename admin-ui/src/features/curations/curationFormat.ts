import type { CurationEntry, CurationEntryPage } from "../../api/types";

export function formatAcclaim(score: string | null | undefined, decimals = 2): string {
  if (!score) return "—";
  const trimmed = score.trim();
  if (!trimmed) return "—";
  const negative = trimmed.startsWith("-");
  const unsigned = negative ? trimmed.slice(1) : trimmed;
  const parts = unsigned.split(".");
  if (parts.length > 2) return trimmed;
  const [rawWhole = "0", rawFraction = ""] = parts;
  if (!/^\d+$/.test(rawWhole) || (rawFraction !== "" && !/^\d+$/.test(rawFraction))) {
    return trimmed;
  }
  const safeDecimals = Math.max(0, Math.floor(decimals));
  const fracDigits =
    safeDecimals > 0
      ? `${rawFraction}${"0".repeat(safeDecimals)}`.slice(0, safeDecimals)
      : "";
  const combined = `${rawWhole}${fracDigits}`.split("").map((digit) => Number(digit));
  const roundDigit =
    rawFraction.length > safeDecimals ? Number(rawFraction[safeDecimals]) : 0;
  let carry = roundDigit >= 5 ? 1 : 0;
  for (let i = combined.length - 1; i >= 0 && carry > 0; i -= 1) {
    const sum = (combined[i] ?? 0) + carry;
    if (sum >= 10) {
      combined[i] = 0;
      carry = 1;
    } else {
      combined[i] = sum;
      carry = 0;
    }
  }
  if (carry > 0) {
    combined.unshift(1);
  }
  const isZero = combined.every((digit) => digit === 0);
  const sign = negative && !isZero ? "-" : "";
  if (safeDecimals === 0) {
    const whole = combined.join("") || "0";
    return `${sign}${whole}`;
  }
  const splitAt = combined.length - safeDecimals;
  const whole = combined.slice(0, splitAt).join("") || "0";
  const fraction = combined.slice(splitAt).join("");
  return `${sign}${whole}.${fraction}`;
}

export function formatAcclaimMicros(scoreMicros: string | null | undefined): string {
  if (!scoreMicros) return "—";
  const negative = scoreMicros.startsWith("-");
  const raw = negative ? scoreMicros.slice(1) : scoreMicros;
  const padded = raw.padStart(7, "0");
  const whole = padded.slice(0, -6);
  const fraction = padded.slice(-6);
  return `${negative ? "-" : ""}${whole}.${fraction}`;
}

export function entryDisplayRank(entry: CurationEntry): string {
  if (entry.rank !== null && entry.rank !== undefined) return `#${entry.rank}`;
  if (entry.tier) return entry.tier;
  return "—";
}

export function curationCompletion(page: CurationEntryPage | null): string {
  if (!page) return "—";
  return `${page.counts.inLibrary} / ${page.counts.all}`;
}

export function matchStateLabel(value: string): string {
  switch (value) {
    case "confirmed":
      return "Confirmed";
    case "auto_linked":
      return "Auto-linked";
    case "unresolved":
      return "Unresolved";
    case "ambiguous":
      return "Ambiguous";
    case "combined_review":
      return "Combined review";
    case "excluded":
      return "Excluded";
    default:
      return value;
  }
}

export function collectionLabel(value: string): string {
  switch (value) {
    case "in_library":
      return "In library";
    case "partial":
      return "Partial";
    case "missing":
      return "Missing";
    case "unavailable":
      return "Unavailable";
    case "unresolved":
      return "Unresolved";
    case "ambiguous":
      return "Ambiguous";
    default:
      return value;
  }
}

export function preferenceLabel(value: string): string {
  switch (value) {
    case "wanted":
      return "Wanted";
    case "ignored":
      return "Ignored";
    default:
      return "Neutral";
  }
}
