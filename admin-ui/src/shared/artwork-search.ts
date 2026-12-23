/**
 * Per-owner remembered artwork-search receipt.
 *
 * The stored value is only the public search-batch id, which the Admin UI uses
 * to keep an unresolved owner request visible across navigation until the
 * operator dismisses it. It contains no credential or media content.
 */

function storageKey(ownerKind: string, ownerId: string): string {
  return `melodee.artwork.search.${ownerKind}.${ownerId}`;
}

/** Read the remembered search id for one owner. */
export function readOwnerArtworkSearch(
  ownerKind: string,
  ownerId: string,
): string | null {
  try {
    return window.localStorage.getItem(storageKey(ownerKind, ownerId));
  } catch {
    return null;
  }
}

/** Remember the current search id for one owner. */
export function rememberOwnerArtworkSearch(
  ownerKind: string,
  ownerId: string,
  searchId: string,
): void {
  try {
    window.localStorage.setItem(storageKey(ownerKind, ownerId), searchId);
  } catch {
    // A restricted browser may refuse storage; the URL still carries the id.
  }
}

/** Forget the owner search receipt after operator dismissal. */
export function forgetOwnerArtworkSearch(ownerKind: string, ownerId: string): void {
  try {
    window.localStorage.removeItem(storageKey(ownerKind, ownerId));
  } catch {
    // Nothing to clear when storage is unavailable.
  }
}
