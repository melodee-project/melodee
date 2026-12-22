const UUID_RE = /[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}/i;
const WIKIDATA_RE = /\b(Q[1-9][0-9]{0,19})\b/i;

/**
 * Parse a MusicBrainz UUID or pasted MusicBrainz URL (artist, release or
 * release-group). Returns `""` for blank input (clearing the value), the
 * lowercase hyphenated UUID on match, or `null` when invalid.
 */
export function parseMusicBrainzId(input: string): string | null {
  const trimmed = input.trim();
  if (!trimmed) return "";
  if (new RegExp(`^${UUID_RE.source}$`, "i").test(trimmed)) {
    return trimmed.toLowerCase();
  }
  const urlMatch = trimmed.match(
    new RegExp(
      `^https?://(?:www\\.)?musicbrainz\\.org/(?:artist|release|release-group)/(${UUID_RE.source})(?:[/?#].*)?$`,
      "i",
    ),
  );
  if (urlMatch?.[1]) {
    return urlMatch[1].toLowerCase();
  }
  return null;
}

/**
 * Parse a Wikidata QID (`Q12345`) or pasted Wikidata URL. Returns `""` for
 * blank input (clearing the value), uppercase `Q...` on match, or `null` when
 * invalid.
 */
export function parseWikidataId(input: string): string | null {
  const trimmed = input.trim();
  if (!trimmed) return "";
  if (/^Q[1-9][0-9]{0,19}$/i.test(trimmed)) {
    return trimmed.toUpperCase();
  }
  const urlMatch = trimmed.match(
    new RegExp(
      `^https?://(?:www\\.)?wikidata\\.org/(?:wiki|entity)/(${WIKIDATA_RE.source})(?:[/?#].*)?$`,
      "i",
    ),
  );
  if (urlMatch?.[1]) {
    return urlMatch[1].toUpperCase();
  }
  return null;
}

export function musicbrainzSearchUrl(
  type: "artist" | "release",
  query: string,
): string {
  const params = new URLSearchParams({ query, type });
  return `https://musicbrainz.org/search?${params.toString()}`;
}

export function wikidataSearchUrl(query: string): string {
  const params = new URLSearchParams({ search: query });
  return `https://www.wikidata.org/w/index.php?${params.toString()}`;
}
