import { useEffect, useState } from "react";
import { NavLink } from "react-router";
import { Tooltip } from "@mantine/core";
import { IconBell } from "@tabler/icons-react";
import { listInbox } from "../api/endpoints";
import { ApiError } from "../api/errors";

const PAGE = 20;
const REFRESH_MS = 60_000;

/**
 * Header bell with the caller's unread in-app notification count.
 *
 * The inbox route is account-scoped and already authorized for the signed-in
 * session, so this is a protected read after the Admin UI boundary has confirmed
 * the session. A failure is silent: a notification badge must never obscure the
 * shell or turn an operational read into a page error.
 */
export function NotificationBell() {
  const [unread, setUnread] = useState(0);
  const [capped, setCapped] = useState(false);

  useEffect(() => {
    let cancelled = false;
    let controller: AbortController | null = null;

    const load = () => {
      controller?.abort();
      const current = new AbortController();
      controller = current;
      listInbox(PAGE, true, current.signal)
        .then((page) => {
          if (cancelled || current.signal.aborted) return;
          setUnread(page.items.length);
          setCapped(page.items.length >= PAGE);
        })
        .catch((error: unknown) => {
          if (cancelled || (error instanceof ApiError && error.kind === "aborted")) {
            return;
          }
          // The shell stays usable when the inbox read fails; the next poll or
          // focus read retries.
        });
    };

    load();
    const timer = window.setInterval(() => {
      if (document.visibilityState === "visible") load();
    }, REFRESH_MS);
    const onFocus = () => {
      if (document.visibilityState === "visible") load();
    };
    window.addEventListener("focus", onFocus);
    return () => {
      cancelled = true;
      controller?.abort();
      window.clearInterval(timer);
      window.removeEventListener("focus", onFocus);
    };
  }, []);

  // WCAG 2.5.3 "Label in Name": the visible badge count is the link's visible
  // text, so it must appear in the accessible name. axe's label-content-name
  // check strips parenthetical text before comparing, so the count is rendered
  // as a comma-separated token rather than inside parentheses.
  const countLabel = capped ? `${PAGE}+` : String(unread);
  const label =
    unread === 0
      ? "Notifications and preferences"
      : `Notifications and preferences, ${countLabel} unread`;

  return (
    <Tooltip label={label}>
      <NavLink
        to="/settings/notifications"
        className="btn icon ghost notification-bell"
        aria-label={label}
      >
        <IconBell size={18} aria-hidden="true" />
        {unread > 0 ? (
          <span className="notification-badge" aria-hidden="true">
            {capped ? `${PAGE}+` : unread}
          </span>
        ) : null}
      </NavLink>
    </Tooltip>
  );
}
