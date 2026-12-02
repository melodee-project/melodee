import { useEffect } from "react";

const SUFFIX = "Melodee Administration";

/** Set a route-specific document title. Call once per page. */
export function usePageTitle(title: string): void {
  useEffect(() => {
    document.title = `${title} · ${SUFFIX}`;
  }, [title]);
}
