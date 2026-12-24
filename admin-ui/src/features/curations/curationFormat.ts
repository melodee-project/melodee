import type { CurationEntry, CurationEntryPage } from "../../api/types";

export function formatAcclaim(score: string | null | undefined, decimals = 2): string {
  if (!score) return "—";
  const [whole = "0", fraction = ""] = score.split(".");
  const padded = `${fraction}${"0".repeat(decimals)}`.slice(0, decimals);
  return decimals > 0 ? `${whole}.${padded}` : whole;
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
