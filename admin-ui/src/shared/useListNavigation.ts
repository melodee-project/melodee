import { useCallback, useEffect, useRef, useState } from "react";
import { useSearchParams } from "react-router";
import { usePaginationConfig } from "./pagination";

export type ListNavigation = {
  params: URLSearchParams;
  limit: number;
  cursor: string | null;
  hasPrevious: boolean;
  next: (nextCursor: string) => void;
  previous: () => void;
  setFilter: (name: string, value: string | null) => void;
  /** Apply several filters in one commit. Cursor and Previous are always reset. */
  setFilters: (
    values: Record<string, string | null>,
    clearKeys?: readonly string[],
  ) => void;
  setLimit: (limit: number) => void;
  reset: (keys?: readonly string[]) => void;
};

/**
 * URL-backed cursor navigation for a server list. Filters reset the cursor and
 * the in-memory Previous stack, so a filter change can never reuse a cursor from
 * the previous result set. Only non-sensitive list state is placed in the URL.
 */
export function useListNavigation(defaultLimit?: number): ListNavigation {
  const { defaultPageSize, maxPageSize } = usePaginationConfig();
  const effectiveDefault = Math.min(
    Math.max(1, defaultLimit ?? defaultPageSize),
    maxPageSize,
  );
  const [params, setParams] = useSearchParams();
  const rawLimitParam = params.get("limit");
  const rawLimit = rawLimitParam !== null ? Number(rawLimitParam) : Number.NaN;
  const limit =
    Number.isInteger(rawLimit) && rawLimit >= 1 && rawLimit <= maxPageSize
      ? rawLimit
      : effectiveDefault;
  const cursor = params.get("cursor");
  const [stack, setStack] = useState<Array<string | null>>([]);
  // Two controls changed in the same tick must build on each other, not on the
  // pre-render URL snapshot. The ref records the latest committed search params
  // synchronously; the effect follows URL changes such as Back/Forward.
  const latestParams = useRef(params);
  useEffect(() => {
    latestParams.current = params;
  }, [params]);

  const commit = useCallback(
    (mutate: (next: URLSearchParams) => void, resetStack: boolean) => {
      const next = new URLSearchParams(latestParams.current);
      mutate(next);
      latestParams.current = next;
      setParams(next, { replace: false });
      if (resetStack) setStack([]);
    },
    [setParams],
  );

  const next = useCallback(
    (nextCursor: string) => {
      const previousCursor = cursor;
      commit((nextParams) => {
        nextParams.set("cursor", nextCursor);
        nextParams.set("limit", String(limit));
      }, false);
      setStack((current) => [...current, previousCursor]);
    },
    [commit, cursor, limit],
  );

  const previous = useCallback(() => {
    setStack((current) => {
      const copy = [...current];
      const target = copy.length > 0 ? copy.pop() : null;
      const nextParams = new URLSearchParams(latestParams.current);
      if (target) nextParams.set("cursor", target);
      else nextParams.delete("cursor");
      nextParams.set("limit", String(limit));
      latestParams.current = nextParams;
      setParams(nextParams, { replace: false });
      return copy;
    });
  }, [setParams, limit]);

  const setFilter = useCallback(
    (name: string, value: string | null) => {
      commit((nextParams) => {
        if (value === null || value === "") nextParams.delete(name);
        else nextParams.set(name, value);
        nextParams.delete("cursor");
      }, true);
    },
    [commit],
  );

  const setFilters = useCallback(
    (values: Record<string, string | null>, clearKeys: readonly string[] = []) => {
      commit((nextParams) => {
        for (const key of clearKeys) nextParams.delete(key);
        for (const [name, value] of Object.entries(values)) {
          if (value === null || value === "") nextParams.delete(name);
          else nextParams.set(name, value);
        }
        nextParams.delete("cursor");
      }, true);
    },
    [commit],
  );

  const setLimit = useCallback(
    (nextLimit: number) => {
      commit((nextParams) => {
        nextParams.set("limit", String(nextLimit));
        nextParams.delete("cursor");
      }, true);
    },
    [commit],
  );

  const reset = useCallback(
    (keys: readonly string[] = []) => {
      commit((nextParams) => {
        for (const key of keys) nextParams.delete(key);
        nextParams.delete("cursor");
      }, true);
    },
    [commit],
  );

  return {
    params,
    limit,
    cursor,
    hasPrevious: stack.length > 0,
    next,
    previous,
    setFilter,
    setFilters,
    setLimit,
    reset,
  };
}
