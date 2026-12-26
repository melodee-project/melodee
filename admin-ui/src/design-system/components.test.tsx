import { describe, expect, it, vi } from "vitest";
import { screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { renderWithProviders } from "../test/render";
import { DataTable } from "./DataTable";
import { StatusPill } from "./layout";
import { AsyncBoundary, EmptyState, ErrorState, ForbiddenState } from "./AsyncBoundary";
import {
  clearRecordedDiagnostics,
  expectNoUnexpectedDiagnostics,
} from "../test/diagnostics";
import { MetricGrid } from "./MetricGrid";
import { ApiError } from "../api/errors";

type Row = { id: string; title: string; state: string };

const rows: Row[] = [
  { id: "a1", title: "Tidal Forms", state: "available" },
  { id: "b2", title: "Blue District", state: "quarantined" },
];

describe("shared components", () => {
  it("renders a semantic table with a caption and selects a row by keyboard", async () => {
    const onSelect = vi.fn();
    const onOpen = vi.fn();
    renderWithProviders(
      <DataTable
        rows={rows}
        columns={[
          { key: "title", header: "Title", render: (row) => row.title },
          { key: "state", header: "State", render: (row) => row.state },
        ]}
        rowKey={(row) => row.id}
        caption="Tracks returned by the API"
        onSelect={onSelect}
        onOpen={onOpen}
      />,
    );
    const table = screen.getByRole("table", { name: /Tracks returned by the API/ });
    expect(within(table).getAllByRole("row")).toHaveLength(3);
    const first = within(table).getAllByRole("row")[1]!;
    first.focus();
    await userEvent.keyboard(" ");
    expect(onSelect).toHaveBeenCalledWith(rows[0]);
    await userEvent.keyboard("{Enter}");
    expect(onOpen).toHaveBeenCalledWith(rows[0]);
  });

  it("renders selection as a real row state", () => {
    renderWithProviders(
      <DataTable
        rows={rows}
        columns={[{ key: "title", header: "Title", render: (row) => row.title }]}
        rowKey={(row) => row.id}
        caption="Selected track"
        selectedKey="a1"
        onSelect={() => undefined}
      />,
    );
    const selected = screen.getByRole("row", { selected: true });
    expect(selected).toHaveTextContent("Tidal Forms");
  });

  it("renders status text, never colour alone", () => {
    renderWithProviders(
      <StatusPill tone="success" label="Healthy" tooltip="Liveness only" />,
    );
    expect(screen.getByText("Healthy")).toBeInTheDocument();
  });

  it("renders KPI values without inventing a metric", () => {
    const { container } = renderWithProviders(
      <MetricGrid
        metrics={[
          { label: "Tracks", value: "548,216", note: "Canonical Track identities" },
          {
            label: "Unknown",
            value: "—",
            note: "Not reported",
            unknown: true,
            icon: <span data-testid="kpi-glyph">i</span>,
          },
        ]}
      />,
    );
    expect(screen.getByText("Tracks")).toBeInTheDocument();
    expect(screen.getByText("548,216")).toBeInTheDocument();
    expect(screen.getByText("—")).toBeInTheDocument();
    expect(container.querySelectorAll(".kpi-icon")).toHaveLength(1);
    expect(screen.getByTestId("kpi-glyph")).toBeInTheDocument();
  });

  it("shows permission denial as a distinct state with the capability", () => {
    renderWithProviders(<ForbiddenState capability="admin_reports" />);
    expect(screen.getByText("Access restricted")).toBeInTheDocument();
    expect(screen.getByText("admin_reports")).toBeInTheDocument();
  });

  it("shows an empty state only when the caller reports empty", () => {
    renderWithProviders(
      <AsyncBoundary
        status="ready"
        error={null}
        data={[]}
        onRetry={() => undefined}
        isEmpty
        emptyTitle="No Tracks"
      >
        <div>never rendered</div>
      </AsyncBoundary>,
    );
    expect(screen.getByText("No Tracks")).toBeInTheDocument();
    expect(screen.queryByText("never rendered")).not.toBeInTheDocument();
  });

  it("retains last-good data and labels it stale on a failed refresh", () => {
    renderWithProviders(
      <AsyncBoundary
        status="error"
        error={new ApiError({ kind: "http", status: 503, code: "unavailable" })}
        data={{ track: "kept" }}
        onRetry={() => undefined}
        stale
        updatedAt={Date.now()}
      >
        <div>last good rows</div>
      </AsyncBoundary>,
    );
    expect(screen.getByText("last good rows")).toBeInTheDocument();
    expect(screen.getByRole("status")).toHaveTextContent(/last successful read/i);
  });

  it("renders block error content without invalid nesting", () => {
    renderWithProviders(
      <ErrorState
        error={
          new ApiError({
            kind: "http",
            status: 429,
            code: "rate_limited",
            requestId: "req-123",
          })
        }
        onRetry={() => undefined}
        stale
      />,
    );
    expect(screen.getByText(/Too many requests/)).toBeInTheDocument();
    expect(screen.getByText(/Request id: req-123/)).toBeInTheDocument();
    expect(screen.getByText(/retained and labeled stale/i)).toBeInTheDocument();
    expectNoUnexpectedDiagnostics();
  });

  it("fails a deliberately introduced invalid nesting diagnostic", () => {
    function InvalidNesting() {
      return (
        <p>
          <div data-testid="block-child">block</div>
        </p>
      );
    }
    renderWithProviders(<InvalidNesting />);
    expect(screen.getByTestId("block-child")).toBeInTheDocument();
    expect(() => expectNoUnexpectedDiagnostics()).toThrow(
      /cannot be a descendant of <p>/,
    );
    clearRecordedDiagnostics();
  });

  it("labels a rate-limited read as a cooldown without automatic retry", () => {
    renderWithProviders(
      <AsyncBoundary
        status="error"
        error={new ApiError({ kind: "http", status: 429, code: "rate_limited" })}
        data={null}
        onRetry={() => undefined}
      >
        <div />
      </AsyncBoundary>,
    );
    expect(screen.getByText(/Too many requests/)).toBeInTheDocument();
    expect(
      screen.queryByRole("button", { name: /Retry read/ }),
    ).not.toBeInTheDocument();
    expectNoUnexpectedDiagnostics();
  });

  it("renders an explicit empty state component", () => {
    renderWithProviders(
      <EmptyState title="No reviews">
        Nothing matched the current page filter.
      </EmptyState>,
    );
    expect(screen.getByText("No reviews")).toBeInTheDocument();
  });
});
