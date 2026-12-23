import { useMemo } from "react";
import { useOptionalSession } from "../features/session/SessionProvider";

export const FALLBACK_DEFAULT_PAGE_SIZE = 25;
export const FALLBACK_MAX_PAGE_SIZE = 100;

const STANDARD_PAGE_SIZES = [10, 25, 50, 100, 250, 500, 1000] as const;

export type PaginationConfig = {
  defaultPageSize: number;
  maxPageSize: number;
  pageSizeOptions: number[];
};

export function buildPageSizeOptions(
  defaultPageSize: number,
  maxPageSize: number,
): number[] {
  const safeMax = Math.max(1, Math.floor(maxPageSize));
  const safeDefault = Math.min(Math.max(1, Math.floor(defaultPageSize)), safeMax);
  const values = new Set<number>();
  for (const size of STANDARD_PAGE_SIZES) {
    if (size <= safeMax) values.add(size);
  }
  values.add(safeDefault);
  values.add(safeMax);
  return Array.from(values).sort((a, b) => a - b);
}

/**
 * Reads server-configured pagination bounds (`defaultPageSize`, `maxPageSize`)
 * from `/api/v1/capabilities` via `SessionProvider`, falling back cleanly to
 * the API defaults (25 / 100) when unauthenticated or in isolated unit tests.
 */
export function usePaginationConfig(): PaginationConfig {
  const session = useOptionalSession();
  const maxPageSize =
    session?.capabilities?.maxPageSize && session.capabilities.maxPageSize > 0
      ? session.capabilities.maxPageSize
      : FALLBACK_MAX_PAGE_SIZE;
  const rawDefault =
    session?.capabilities?.defaultPageSize && session.capabilities.defaultPageSize > 0
      ? session.capabilities.defaultPageSize
      : FALLBACK_DEFAULT_PAGE_SIZE;
  const defaultPageSize = Math.min(rawDefault, maxPageSize);
  return useMemo(
    () => ({
      defaultPageSize,
      maxPageSize,
      pageSizeOptions: buildPageSizeOptions(defaultPageSize, maxPageSize),
    }),
    [defaultPageSize, maxPageSize],
  );
}
