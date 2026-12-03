import { NavLink } from "react-router";

const TABS = [
  { label: "Tracks", to: "/library/tracks" },
  { label: "Artists", to: "/library/artists" },
  { label: "Releases", to: "/library/releases" },
  { label: "Virtual Releases", to: "/library/releases/virtual" },
] as const;

/** Shared catalog sub-navigation. The design kit places these four views in a
 * single tab family so Track, Artist and Release browsing never presents
 * parallel, conflicting navigation state. */
export function CatalogTabs() {
  return (
    <nav className="tabs catalog-tabs" aria-label="Catalog views">
      {TABS.map((tab) => (
        <NavLink
          key={tab.to}
          to={tab.to}
          end
          className={({ isActive }) => `tab${isActive ? " active" : ""}`}
        >
          {tab.label}
        </NavLink>
      ))}
    </nav>
  );
}
