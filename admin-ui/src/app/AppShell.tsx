import { Suspense, useEffect, useId, useRef, useState, type ReactNode } from "react";
import { NavLink, Outlet, useLocation, useNavigate } from "react-router";
import { Drawer, Menu, Modal, TextInput } from "@mantine/core";
import {
  IconCheck,
  IconDeviceLaptop,
  IconExternalLink,
  IconLogout,
  IconActivity,
  IconMenu2,
  IconMoon,
  IconPlus,
  IconSearch,
  IconShieldCheck,
  IconSun,
  IconUserCircle,
} from "@tabler/icons-react";
import { useAppearance } from "./AppearanceProvider";
import { useSession } from "../features/session/SessionProvider";
import { useCapabilities } from "../features/capabilities/CapabilitiesProvider";
import { useAdminAccess } from "../features/access/access-context";
import { AUTH_UI_BASE, authUi } from "./auth-ui";
import { HeaderAvatar } from "./HeaderAvatar";
import { avatarInitials } from "../shared/avatar";
import { NotificationBell } from "./NotificationBell";
import { LoadingBlock } from "../design-system/AsyncBoundary";
import { activeGroup, activeLeaf, buildNavigation } from "./navigation";

function useGlobalSearchShortcut(open: () => void) {
  useEffect(() => {
    const listener = (event: KeyboardEvent) => {
      if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "k") {
        event.preventDefault();
        open();
      }
    };
    window.addEventListener("keydown", listener);
    return () => window.removeEventListener("keydown", listener);
  }, [open]);
}

function GlobalSearchDialog({
  opened,
  onClose,
}: {
  opened: boolean;
  onClose: () => void;
}) {
  const navigate = useNavigate();
  const [query, setQuery] = useState("");

  const close = () => {
    setQuery("");
    onClose();
  };

  return (
    <Modal opened={opened} onClose={close} title="Search the catalog" size="lg">
      <form
        onSubmit={(event) => {
          event.preventDefault();
          const trimmed = query.trim();
          if (!trimmed) return;
          close();
          navigate(`/search?q=${encodeURIComponent(trimmed)}`);
        }}
      >
        <div className="field">
          <label htmlFor="global-search-input">
            Search Tracks, Artists and Releases
          </label>
          <TextInput
            id="global-search-input"
            data-autofocus
            value={query}
            onChange={(event) => setQuery(event.currentTarget.value)}
            placeholder="e.g. tidal forms"
            maxLength={200}
            aria-describedby="global-search-help"
            autoComplete="off"
          />
          <small id="global-search-help">
            This is global catalog search. It replaces the current list filter and
            navigates to a dedicated results page.
          </small>
        </div>
        <div className="dialog-actions">
          <button type="button" className="btn" onClick={close}>
            Cancel
          </button>
          <button type="submit" className="btn primary" disabled={!query.trim()}>
            <IconSearch size={15} aria-hidden="true" />
            Search
          </button>
        </div>
      </form>
    </Modal>
  );
}

function ThemeMenu() {
  const { mode, setMode } = useAppearance();
  const label =
    mode === "system" ? "System theme" : mode === "dark" ? "Dark theme" : "Light theme";
  return (
    <Menu position="bottom-end" width={190}>
      <Menu.Target>
        <button
          type="button"
          className="btn icon ghost"
          aria-label={`Appearance: ${label}`}
        >
          {mode === "system" ? (
            <IconDeviceLaptop size={18} aria-hidden="true" />
          ) : mode === "dark" ? (
            <IconMoon size={18} aria-hidden="true" />
          ) : (
            <IconSun size={18} aria-hidden="true" />
          )}
        </button>
      </Menu.Target>
      <Menu.Dropdown className="menu-surface">
        <Menu.Label className="menu-label">Appearance</Menu.Label>
        {(
          [
            { value: "system", label: "System", icon: <IconDeviceLaptop size={15} /> },
            { value: "light", label: "Light", icon: <IconSun size={15} /> },
            { value: "dark", label: "Dark", icon: <IconMoon size={15} /> },
          ] as const
        ).map((option) => (
          <Menu.Item
            key={option.value}
            className="menu-item"
            leftSection={option.icon}
            rightSection={mode === option.value ? <IconCheck size={14} /> : null}
            onClick={() => setMode(option.value)}
          >
            {option.label}
          </Menu.Item>
        ))}
      </Menu.Dropdown>
    </Menu>
  );
}

function UserMenu() {
  const session = useSession();
  const access = useAdminAccess();
  const navigate = useNavigate();
  const [signingOut, setSigningOut] = useState(false);
  // WCAG 2.5.3 "Label in Name": the avatar initials are the trigger's visible
  // text, so the accessible name must contain them.
  const initials = avatarInitials(access.principal?.displayName ?? "");
  return (
    <Menu position="bottom-end" width={230}>
      <Menu.Target>
        <button
          type="button"
          className="user-menu-trigger"
          aria-label={`Account and session menu, ${initials}`}
        >
          <HeaderAvatar />
        </button>
      </Menu.Target>
      <Menu.Dropdown className="menu-surface">
        <Menu.Label className="menu-label">
          {access.principal?.displayName ?? "Signed in"}
        </Menu.Label>
        <Menu.Item
          className="menu-item"
          leftSection={<IconUserCircle size={15} />}
          onClick={() => navigate("/settings/profile")}
        >
          My profile
        </Menu.Item>
        <Menu.Item
          className="menu-item"
          leftSection={<IconExternalLink size={15} />}
          component="a"
          href={authUi.account}
        >
          Account &amp; security
        </Menu.Item>
        <Menu.Item
          className="menu-item"
          leftSection={<IconCheck size={15} />}
          onClick={() => navigate("/settings/appearance")}
        >
          Appearance
        </Menu.Item>
        <div className="menu-separator" role="separator" />
        <Menu.Item
          className="menu-item"
          leftSection={<IconLogout size={15} />}
          onClick={async () => {
            setSigningOut(true);
            try {
              // The session boundary replaces this document with the Auth UI
              // as soon as local private state is cleared. When the server
              // revocation cannot be confirmed, the boundary renders the
              // standalone unconfirmed screen with a retry instead of claiming
              // a signed-out server state.
              await session.signOut();
            } finally {
              setSigningOut(false);
            }
          }}
          disabled={signingOut}
        >
          {signingOut ? "Signing out…" : "Sign out"}
        </Menu.Item>
        <Menu.Label className="menu-label">
          Secure session managed by Melodee
        </Menu.Label>
      </Menu.Dropdown>
    </Menu>
  );
}

function QuickActions() {
  const capabilities = useCapabilities();
  const importsDenied =
    capabilities.check("admin_storage") === "denied" ||
    capabilities.check("admin_jobs") === "denied";
  return (
    <div className="quick">
      <h3>Quick Actions</h3>
      {importsDenied ? (
        <span
          className="btn is-disabled"
          aria-disabled="true"
          title="Requires admin_storage and admin_jobs"
        >
          <IconPlus size={15} aria-hidden="true" />
          Import Music
        </span>
      ) : (
        <NavLink className="btn primary" to="/ingest/inbound">
          <IconPlus size={15} aria-hidden="true" />
          Import Music
        </NavLink>
      )}
      <a className="btn" href={authUi.device}>
        <IconShieldCheck size={15} aria-hidden="true" />
        Device Consent
      </a>
      <NavLink className="btn" to="/system/status">
        <IconActivity size={15} aria-hidden="true" />
        Check API Health
      </NavLink>
    </div>
  );
}

function ServerBox() {
  const { capabilities, state } = useSession();
  const tone = state === "authenticated" ? "online" : "";
  return (
    <div className="server">
      <strong>
        <span className={`dot ${tone}`} aria-hidden="true" />
        {state === "authenticated" ? "Session active" : "Session unknown"}
      </strong>
      {capabilities ? (
        <>
          <div className="muted">Melodee server {capabilities.serverVersion}</div>
        </>
      ) : (
        <div className="muted">Service details unavailable</div>
      )}
      <div style={{ marginTop: 7 }}>
        <NavLink to="/system/status">System status →</NavLink>
      </div>
    </div>
  );
}

function NavContent({ onNavigate }: { onNavigate?: () => void }) {
  const location = useLocation();
  const capabilities = useCapabilities();
  const navigation = buildNavigation(capabilities.state);
  const group = activeGroup(location.pathname);
  return (
    <>
      <nav className="side-nav" aria-label="Administration">
        {navigation.groups.map((item) => {
          const Icon = item.icon;
          const isActive = group?.key === item.key;
          return (
            <div key={item.key}>
              <NavLink
                to={item.to}
                end={item.to === "/"}
                className={isActive ? "active" : ""}
                aria-current={isActive ? "page" : undefined}
                title={item.label}
                onClick={onNavigate}
              >
                <Icon size={18} className="nav-icon" aria-hidden />
                <span>{item.label}</span>
              </NavLink>
              {isActive
                ? item.leaves.map((leaf) =>
                    leaf.external ? (
                      <a
                        key={leaf.to}
                        className="nested"
                        href={`${AUTH_UI_BASE}${leaf.to.replace(/^\/auth/, "")}`}
                      >
                        <span>{leaf.label}</span>
                      </a>
                    ) : (
                      <NavLink
                        key={leaf.to}
                        to={leaf.to}
                        end={leaf.to === item.to}
                        className={({ isActive: leafActive }) =>
                          `nested${leafActive ? " active" : ""}`
                        }
                        onClick={onNavigate}
                      >
                        <span>{leaf.label}</span>
                      </NavLink>
                    ),
                  )
                : null}
            </div>
          );
        })}
      </nav>
      <QuickActions />
      <ServerBox />
    </>
  );
}

export function AppShell({ children }: { children?: ReactNode } = {}) {
  const location = useLocation();
  const capabilities = useCapabilities();
  const navigation = buildNavigation(capabilities.state);
  const [drawerOpen, setDrawerOpen] = useState(false);
  const [searchOpen, setSearchOpen] = useState(false);
  const mainRef = useRef<HTMLElement>(null);
  const announceId = useId();
  const group = activeGroup(location.pathname);
  const leaf = activeLeaf(location.pathname);
  const topKey = group?.top ?? null;
  const announcement = leaf?.label ?? group?.label ?? "Page";
  useGlobalSearchShortcut(() => setSearchOpen(true));

  useEffect(() => {
    const frame = window.requestAnimationFrame(() => {
      mainRef.current?.focus({ preventScroll: true });
    });
    return () => window.cancelAnimationFrame(frame);
  }, [location.pathname]);

  return (
    <>
      <a className="skip-link" href="#main">
        Skip to main content
      </a>
      <header className="shell-header">
        <button
          type="button"
          className="btn icon ghost mobile-drawer"
          aria-label="Open administration navigation"
          aria-expanded={drawerOpen}
          onClick={() => setDrawerOpen(true)}
        >
          <IconMenu2 size={18} />
        </button>
        <NavLink className="brand" to="/">
          <img
            src={`${import.meta.env.BASE_URL}brand/melodee-circular-badge.webp`}
            alt=""
            width={37}
            height={37}
          />
          <div>
            <strong>melodee-admin-ui</strong>
            <small>Music Server Administration</small>
          </div>
        </NavLink>
        <nav className="topnav" aria-label="Primary">
          {navigation.tops.map((tab) => {
            const Icon = tab.icon;
            return (
              <NavLink
                key={tab.key}
                to={tab.to}
                end={tab.to === "/"}
                className={topKey === tab.key ? "active" : ""}
                aria-current={topKey === tab.key ? "page" : undefined}
              >
                <Icon size={16} aria-hidden />
                {tab.label}
              </NavLink>
            );
          })}
        </nav>
        <div className="header-search">
          <button
            type="button"
            onClick={() => setSearchOpen(true)}
            aria-label="Open global search"
          >
            <IconSearch size={15} aria-hidden="true" />
            <span>Search catalog…</span>
            <kbd>Ctrl K</kbd>
          </button>
        </div>
        <div className="head-right">
          <button
            type="button"
            className="btn icon ghost mobile-search"
            aria-label="Open global search"
            onClick={() => setSearchOpen(true)}
          >
            <IconSearch size={18} aria-hidden="true" />
          </button>
          {import.meta.env.VITE_ENVIRONMENT_LABEL ? (
            <span className="environment small">
              {import.meta.env.VITE_ENVIRONMENT_LABEL}
            </span>
          ) : null}
          <NotificationBell />
          <ThemeMenu />
          <UserMenu />
        </div>
      </header>
      <div className="layout">
        <aside className="sidebar">
          <NavContent />
        </aside>
        <main className="main" id="main" tabIndex={-1} ref={mainRef}>
          <div className="visually-hidden" aria-live="polite" id={announceId}>
            {announcement}
          </div>
          {children ?? (
            <Suspense fallback={<LoadingBlock label="Loading page" />}>
              <Outlet />
            </Suspense>
          )}
        </main>
      </div>
      <Drawer
        opened={drawerOpen}
        onClose={() => setDrawerOpen(false)}
        title="Administration"
        position="left"
        size={280}
        classNames={{ body: "nav-drawer-body" }}
        transitionProps={{ duration: 0 }}
        closeButtonProps={{ "aria-label": "Close navigation" }}
      >
        <NavContent onNavigate={() => setDrawerOpen(false)} />
      </Drawer>
      <GlobalSearchDialog opened={searchOpen} onClose={() => setSearchOpen(false)} />
    </>
  );
}
