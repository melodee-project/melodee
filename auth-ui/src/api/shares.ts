import { getAnonymousJson } from "./client";
import { shareRecipientViewSchema } from "./schemas";
import type { ShareRecipientView } from "./schemas";

const SHARE_PREFIX = "/api/v1/public/shares/";

/**
 * Read one recipient page of a public share. The caller supplies the opaque
 * token from the recipient URL; it is never persisted or logged here. Requests
 * deliberately carry no credentials.
 */
export function getSharedView(
  token: string,
  cursor: string | null,
  signal?: AbortSignal,
): Promise<ShareRecipientView> {
  const query = new URLSearchParams({ limit: "50" });
  if (cursor) query.set("cursor", cursor);
  return getAnonymousJson(
    `${SHARE_PREFIX}${encodeURIComponent(token)}?${query.toString()}`,
    shareRecipientViewSchema,
    signal,
  );
}
