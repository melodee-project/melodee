import { useEffect, useState } from "react";
import { getAdminAccountAvatar } from "../api/endpoints";
import { ApiError } from "../api/errors";
import { toInlineImage } from "../shared/inlineImage";
import { avatarInitials } from "../shared/avatar";
import { useAdminAccess } from "../features/access/access-context";
import { useCapabilities } from "../features/capabilities/CapabilitiesProvider";

/**
 * The signed-in account's custom avatar for the header user menu.
 *
 * `Principal` deliberately carries no artwork revision, so the avatar is read
 * from the existing account avatar route. The read is attempted only when the
 * principal holds `admin_accounts` (the route's published authorization); every
 * other operator sees accessible initials instead of a broken image. A missing
 * avatar (404) is a normal placeholder state and is silent; any other failure
 * also falls back to initials because the header must never break the shell.
 * The image is inlined as a `data:` URI to stay inside the Admin UI CSP.
 */
export function HeaderAvatar() {
  const access = useAdminAccess();
  const capabilities = useCapabilities();
  const principal = access.principal;
  const accountId = principal?.accountId ?? null;
  const canReadAvatar = capabilities.check("admin_accounts") === "granted";
  const key = accountId !== null && canReadAvatar ? accountId : null;
  const [avatar, setAvatar] = useState<{ key: string; src: string } | null>(null);

  useEffect(() => {
    if (key === null) return;
    let cancelled = false;
    let generation = 0;

    const load = () => {
      const current = ++generation;
      getAdminAccountAvatar(key)
        .then((blob) => toInlineImage(blob))
        .then((src) => {
          if (!cancelled && current === generation) setAvatar({ key, src });
        })
        .catch((error: unknown) => {
          if (cancelled || (error instanceof ApiError && error.kind === "aborted")) {
            return;
          }
          // A 404 means "no custom avatar"; any other failure is equally
          // non-fatal for the header. The placeholder initials are the fallback.
          if (current === generation) setAvatar(null);
        });
    };

    load();
    // Another tab or the account page can change the avatar; re-read when the
    // window regains focus so the header does not keep a stale image.
    const onFocus = () => {
      if (document.visibilityState === "visible") load();
    };
    window.addEventListener("focus", onFocus);
    return () => {
      cancelled = true;
      window.removeEventListener("focus", onFocus);
    };
  }, [key]);

  const src = avatar !== null && avatar.key === key ? avatar.src : null;

  if (src) {
    return (
      <img
        className="user-avatar-image"
        src={src}
        alt=""
        aria-hidden="true"
        data-testid="header-avatar-image"
      />
    );
  }
  return (
    <span
      className="user-avatar-initials"
      aria-hidden="true"
      title={principal?.displayName ?? "Signed-in account"}
      data-testid="header-avatar-initials"
    >
      {avatarInitials(principal?.displayName ?? "")}
    </span>
  );
}
