import { useCallback, useState } from "react";
import { IconChevronLeft, IconChevronRight } from "@tabler/icons-react";
import { Button } from "./Button";
import { usePaginationConfig } from "../shared/pagination";

export type CursorState = {
  cursor: string | null;
  hasPrevious: boolean;
  next: (nextCursor: string) => void;
  previous: () => void;
  reset: () => void;
};

/** Cursor navigation with an in-memory stack for Previous. The API returns no
 * total, so the footer never implies one. Changing filters must call reset. */
export function useCursorStack(initialCursor: string | null = null): CursorState {
  const [cursor, setCursor] = useState<string | null>(initialCursor);
  const [stack, setStack] = useState<Array<string | null>>([]);

  const next = useCallback(
    (incoming: string) => {
      setStack((current) => [...current, cursor]);
      setCursor(incoming);
    },
    [cursor],
  );

  const previous = useCallback(() => {
    setStack((current) => {
      const copy = [...current];
      const last = copy.length > 0 ? copy.pop() : null;
      setCursor(last ?? null);
      return copy;
    });
  }, []);

  const reset = useCallback(() => {
    setStack([]);
    setCursor(null);
  }, []);

  return { cursor, hasPrevious: stack.length > 0, next, previous, reset };
}

export function CursorFooter({
  pageSize,
  onPageSize,
  hasPrevious,
  hasNext,
  onPrevious,
  onNext,
  busy,
  shown,
  totalKnown,
  coverage,
}: {
  pageSize: number;
  onPageSize: (size: number) => void;
  hasPrevious: boolean;
  hasNext: boolean;
  onPrevious: () => void;
  onNext: () => void;
  busy: boolean;
  shown: number;
  totalKnown?: number | null;
  coverage?: string;
}) {
  const { pageSizeOptions } = usePaginationConfig();
  const options = pageSizeOptions.includes(pageSize)
    ? pageSizeOptions
    : [...pageSizeOptions, pageSize].sort((a, b) => a - b);
  return (
    <>
      <div className="pager">
        <Button
          iconOnly
          icon={<IconChevronLeft size={14} />}
          aria-label="Previous page"
          onClick={onPrevious}
          disabled={!hasPrevious || busy}
        />
        <Button
          iconOnly
          icon={<IconChevronRight size={14} />}
          aria-label="Next page"
          onClick={onNext}
          disabled={!hasNext || busy}
        />
        <label className="row-between" style={{ gap: 6 }}>
          <span>Rows</span>
          <select
            aria-label="Rows per page"
            value={pageSize}
            onChange={(event) => onPageSize(Number(event.target.value))}
            style={{
              minHeight: 30,
              background: "var(--surface)",
              color: "var(--text)",
              border: "1px solid var(--border-control)",
              borderRadius: 6,
              padding: "2px 6px",
            }}
          >
            {options.map((size) => (
              <option key={size} value={size}>
                {size}
              </option>
            ))}
          </select>
        </label>
      </div>
      <div className="coverage">
        {shown} shown
        {totalKnown !== null && totalKnown !== undefined
          ? ` · ${totalKnown} reported`
          : " · no total reported"}
        {coverage ? ` · ${coverage}` : ""}
      </div>
    </>
  );
}
