import { useEffect, useId, useRef, type CSSProperties, type ReactNode } from "react";

export type Column<T> = {
  key: string;
  header: ReactNode;
  render: (row: T) => ReactNode;
  numeric?: boolean;
  width?: string;
  srOnlyHeader?: boolean;
};

export type DataTableProps<T> = {
  rows: readonly T[];
  columns: ReadonlyArray<Column<T>>;
  rowKey: (row: T) => string;
  caption: string;
  selectedKey?: string | null;
  onSelect?: (row: T) => void;
  onOpen?: (row: T) => void;
  empty?: ReactNode;
  minWidth?: number;
  footer?: ReactNode;
  rowLabel?: (row: T) => string;
  /** Render a leading checkbox column for multi-row actions. */
  selectable?: boolean;
  /** Currently checked row keys. */
  selectedKeys?: ReadonlySet<string>;
  /** Toggle one row. */
  onToggleRow?: (row: T, checked: boolean) => void;
  /** Toggle every rendered row. */
  onToggleAll?: (checked: boolean) => void;
};

/**
 * High-density table with stable row keys, native table semantics, an optional
 * selected row and keyboard row behaviour. It never renders fixture checkbox
 * spans: selection is a real interactive row state. Wide tables scroll inside a
 * labelled region so the page itself does not overflow.
 */
export function DataTable<T>({
  rows,
  columns,
  rowKey,
  caption,
  selectedKey,
  onSelect,
  onOpen,
  empty,
  minWidth = 720,
  footer,
  rowLabel,
  selectable = false,
  selectedKeys,
  onToggleRow,
  onToggleAll,
}: DataTableProps<T>) {
  const captionId = useId();
  const selectAllRef = useRef<HTMLInputElement>(null);
  const checkedKeys = selectedKeys ?? new Set<string>();
  const allSelected =
    selectable && rows.length > 0 && rows.every((row) => checkedKeys.has(rowKey(row)));
  const someSelected = selectable && rows.some((row) => checkedKeys.has(rowKey(row)));

  useEffect(() => {
    if (selectAllRef.current) {
      selectAllRef.current.indeterminate = someSelected && !allSelected;
    }
  }, [someSelected, allSelected]);

  const selectedCount = selectable
    ? rows.filter((row) => checkedKeys.has(rowKey(row))).length
    : 0;
  return (
    <div className="data-table">
      <div
        className="table-scroll"
        role="region"
        aria-labelledby={captionId}
        tabIndex={0}
      >
        <table
          style={{ minWidth, "--table-min-width": `${minWidth}px` } as CSSProperties}
        >
          <caption id={captionId}>
            {caption}
            {selectedKey ? " · one row selected" : ""}
            {selectable && selectedCount > 0 ? ` · ${selectedCount} selected` : ""}
          </caption>
          <thead>
            <tr>
              {selectable ? (
                <th scope="col" className="selection-cell">
                  <input
                    ref={selectAllRef}
                    type="checkbox"
                    checked={allSelected}
                    onChange={(event) => onToggleAll?.(event.target.checked)}
                    aria-label="Select every row on this page"
                  />
                </th>
              ) : null}
              {columns.map((column) => (
                <th
                  key={column.key}
                  scope="col"
                  className={column.numeric ? "numeric" : undefined}
                  style={column.width ? { width: column.width } : undefined}
                >
                  {column.srOnlyHeader ? (
                    <span className="visually-hidden">{column.header}</span>
                  ) : (
                    column.header
                  )}
                </th>
              ))}
            </tr>
          </thead>
          <tbody>
            {rows.length === 0 ? (
              <tr>
                <td
                  colSpan={columns.length + (selectable ? 1 : 0)}
                  style={{ height: "auto", padding: 0 }}
                >
                  {empty}
                </td>
              </tr>
            ) : (
              rows.map((row) => {
                const key = rowKey(row);
                const selected = selectable
                  ? checkedKeys.has(key)
                  : selectedKey === key;
                const interactive = Boolean(onSelect || onOpen);
                return (
                  <tr
                    key={key}
                    className={
                      [
                        interactive ? "selectable" : "",
                        selected && selectable ? "checked-row" : "",
                      ]
                        .filter(Boolean)
                        .join(" ") || undefined
                    }
                    aria-selected={selectable || onSelect ? selected : undefined}
                    tabIndex={interactive ? 0 : undefined}
                    onClick={
                      onSelect
                        ? () => onSelect(row)
                        : onOpen
                          ? () => onOpen(row)
                          : undefined
                    }
                    onKeyDown={(event) => {
                      if (!interactive) return;
                      if (event.key === "Enter" && onOpen) {
                        event.preventDefault();
                        onOpen(row);
                      } else if (event.key === " " && onSelect) {
                        event.preventDefault();
                        onSelect(row);
                      } else if (event.key === "Enter" && !onOpen && onSelect) {
                        event.preventDefault();
                        onSelect(row);
                      }
                    }}
                    aria-label={rowLabel ? rowLabel(row) : undefined}
                  >
                    {selectable ? (
                      <td
                        className="selection-cell"
                        onClick={(event) => event.stopPropagation()}
                      >
                        <input
                          type="checkbox"
                          checked={selected}
                          onChange={(event) => onToggleRow?.(row, event.target.checked)}
                          aria-label={`Select ${rowLabel ? rowLabel(row) : caption} row`}
                        />
                      </td>
                    ) : null}
                    {columns.map((column) => (
                      <td
                        key={column.key}
                        className={column.numeric ? "numeric" : undefined}
                      >
                        {column.render(row)}
                      </td>
                    ))}
                  </tr>
                );
              })
            )}
          </tbody>
        </table>
      </div>
      {footer ? <div className="table-footer">{footer}</div> : null}
    </div>
  );
}

export function TableSkeleton({
  columns = 5,
  rows = 6,
}: {
  columns?: number;
  rows?: number;
}) {
  return (
    <div className="table-loading" role="status" aria-live="polite">
      <span className="visually-hidden">Loading table</span>
      {Array.from({ length: rows }, (_, rowIndex) => (
        <div
          className="skeleton-row"
          key={rowIndex}
          style={{ gridTemplateColumns: `repeat(${columns}, minmax(0, 1fr))` }}
        >
          {Array.from({ length: columns }, (_, columnIndex) => (
            <div
              className="skeleton"
              key={columnIndex}
              style={{ width: `${60 + ((rowIndex + columnIndex) % 4) * 10}%` }}
            />
          ))}
        </div>
      ))}
    </div>
  );
}
