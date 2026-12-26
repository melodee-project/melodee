import { afterEach, describe, expect, it, vi } from "vitest";
import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { renderWithProviders } from "../../test/render";
import * as endpoints from "../../api/endpoints";
import type { Curation } from "../../api/types";
import { CurationsPage } from "./CurationsPage";

function curationRow(
  overrides: Partial<Curation> & Pick<Curation, "id" | "title">,
): Curation {
  return {
    curationKey: overrides.id,
    classification: "editorial",
    ordering: "ranked",
    scoringEnabled: true,
    weight: "1.0",
    state: "active",
    revision: 1,
    updatedAt: "2026-12-25T10:00:00Z",
    sourceId: "source-1",
    sourceName: "Source Alpha",
    entryCount: 100,
    targetCount: 100,
    inLibrary: 50,
    partial: 0,
    missing: 50,
    unavailable: 0,
    unresolved: 0,
    ambiguous: 0,
    wanted: 1,
    ignored: 0,
    ...overrides,
  };
}

function rowTitles(table: HTMLElement): string[] {
  const rows = within(table).getAllByRole("row").slice(1);
  return rows.map((row) => {
    const link = within(row).getByRole("link");
    return link.textContent ?? "";
  });
}

describe("CurationsPage", () => {
  afterEach(() => {
    vi.restoreAllMocks();
  });

  it("sorts the Curations table across all columns", async () => {
    const user = userEvent.setup();
    vi.spyOn(endpoints, "listAdminCurations").mockResolvedValue([
      curationRow({
        id: "cur-2",
        title: "Beta Chart",
        sourceName: "Zeta Source",
        state: "draft",
        inLibrary: 20,
        targetCount: 100,
        missing: 80,
        wanted: 5,
        updatedAt: "2026-12-24T12:00:00Z",
      }),
      curationRow({
        id: "cur-3",
        title: "Gamma Chart",
        sourceName: "Alpha Source",
        state: "archived",
        inLibrary: 90,
        targetCount: 100,
        missing: 10,
        wanted: 2,
        updatedAt: "2026-12-26T12:00:00Z",
      }),
      curationRow({
        id: "cur-1",
        title: "Alpha Chart",
        sourceName: "Middle Source",
        state: "active",
        inLibrary: 50,
        targetCount: 100,
        missing: 50,
        wanted: 9,
        updatedAt: "2026-12-25T12:00:00Z",
      }),
    ]);

    renderWithProviders(<CurationsPage />);

    const table = await screen.findByRole("table");
    expect(rowTitles(table)).toEqual(["Beta Chart", "Gamma Chart", "Alpha Chart"]);

    // Title ascending, then descending
    await user.click(within(table).getByRole("button", { name: /^Curation/ }));
    await waitFor(() => {
      expect(rowTitles(table)).toEqual(["Alpha Chart", "Beta Chart", "Gamma Chart"]);
    });
    await user.click(within(table).getByRole("button", { name: /^Curation/ }));
    await waitFor(() => {
      expect(rowTitles(table)).toEqual(["Gamma Chart", "Beta Chart", "Alpha Chart"]);
    });

    // Source ascending
    await user.click(within(table).getByRole("button", { name: /^Source/ }));
    await waitFor(() => {
      expect(rowTitles(table)).toEqual(["Gamma Chart", "Alpha Chart", "Beta Chart"]);
    });

    // Completion descending (default), then ascending
    await user.click(within(table).getByRole("button", { name: /^Completion/ }));
    await waitFor(() => {
      expect(rowTitles(table)).toEqual(["Gamma Chart", "Alpha Chart", "Beta Chart"]);
    });
    await user.click(within(table).getByRole("button", { name: /^Completion/ }));
    await waitFor(() => {
      expect(rowTitles(table)).toEqual(["Beta Chart", "Alpha Chart", "Gamma Chart"]);
    });

    // Wanted descending (default)
    await user.click(within(table).getByRole("button", { name: /^Wanted/ }));
    await waitFor(() => {
      expect(rowTitles(table)).toEqual(["Alpha Chart", "Beta Chart", "Gamma Chart"]);
    });

    // Updated descending (default)
    await user.click(within(table).getByRole("button", { name: /^Updated/ }));
    await waitFor(() => {
      expect(rowTitles(table)).toEqual(["Gamma Chart", "Alpha Chart", "Beta Chart"]);
    });
  });
});
