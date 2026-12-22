import { useSession } from "../features/session/SessionProvider";

/**
 * The server-reported maximum source image size, when the server advertises
 * it. Older servers omit the capability; callers must then leave the upper
 * bound to the API instead of inventing a local constant.
 */
export function useMaxArtworkBytes(): number | null {
  const { capabilities } = useSession();
  const value = capabilities?.maxArtworkBytes;
  return typeof value === "number" && Number.isFinite(value) && value > 0
    ? value
    : null;
}
