import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { renderWithProviders } from "../../test/render";
import { CurationsReportPage } from "./CurationsReportPage";

const getAdminCurationOverview = vi.fn();
const getAdminCurationProgress = vi.fn();
const listAdminCurationViews = vi.fn();
const planAdminCurationAcquisitions = vi.fn();
const downloadCsvMock = vi.fn();

vi.mock("../../api/endpoints", async () => {
  const actual = await vi.importActual<Record<string, unknown>>("../../api/endpoints");
  return {
    ...actual,
    getAdminCurationOverview: (...args: unknown[]) => getAdminCurationOverview(...args),
    getAdminCurationProgress: (...args: unknown[]) => getAdminCurationProgress(...args),
    listAdminCurationViews: (...args: unknown[]) => listAdminCurationViews(...args),
    planAdminCurationAcquisitions: (...args: unknown[]) =>
      planAdminCurationAcquisitions(...args),
  };
});

vi.mock("../../shared/download", async () => {
  const actual = await vi.importActual<Record<string, unknown>>(
    "../../shared/download",
  );
  return {
    ...actual,
    downloadCsv: (...args: unknown[]) => downloadCsvMock(...args),
  };
});

beforeEach(() => {
  listAdminCurationViews.mockResolvedValue([]);
  getAdminCurationOverview.mockResolvedValue({
    activeCurations: 18,
    distinctReleases: 3362,
    fullySatisfied: 1513,
    outstanding: 1849,
    pendingIdentities: 0,
    completedCurations: 0,
    wanted: 0,
  });
  getAdminCurationProgress.mockResolvedValue({
    items: [
      {
        curationId: "c1",
        title: "Alpha List",
        editionId: "e1",
        day: "2026-12-25",
        targetCount: 100,
        availableCount: 90,
        partialCount: 2,
        missingCount: 8,
        unavailableCount: 0,
        wantedCount: 1,
      },
      {
        curationId: "c2",
        title: "Beta List",
        editionId: "e2",
        day: "2026-12-26",
        targetCount: 500,
        availableCount: 100,
        partialCount: 10,
        missingCount: 390,
        unavailableCount: 0,
        wantedCount: 15,
      },
      {
        curationId: "c3",
        title: "Gamma List",
        editionId: "e3",
        day: "2026-12-24",
        targetCount: 200,
        availableCount: 150,
        partialCount: 5,
        missingCount: 45,
        unavailableCount: 0,
        wantedCount: 3,
      },
    ],
    events: [
      {
        eventKind: "fulfilled",
        cause: "ingest",
        referenceId: "r1",
        artist: "The Smiths",
        title: "The Queen Is Dead",
        createdAt: "2026-12-26T01:00:00Z",
      },
      {
        eventKind: "wanted",
        cause: null,
        referenceId: "r2",
        artist: "Autechre",
        title: "Amber",
        createdAt: "2026-12-25T12:00:00Z",
      },
    ],
  });
});

afterEach(() => {
  vi.clearAllMocks();
});

describe("CurationsReportPage", () => {
  it("renders icons for every overview KPI card", async () => {
    const { container } = renderWithProviders(<CurationsReportPage />, {
      route: "/reports/curations",
    });

    expect(await screen.findByText("Active Curations")).toBeInTheDocument();
    expect(container.querySelectorAll(".kpi")).toHaveLength(7);
    expect(container.querySelectorAll(".kpi .kpi-icon svg")).toHaveLength(7);
  });

  it("sorts daily completion and recent fulfillment tables by column", async () => {
    renderWithProviders(<CurationsReportPage />, {
      route: "/reports/curations?report=progress",
    });

    const dailyTable = await screen.findByRole("table", {
      name: "Curation daily progress",
    });
    const missingButton = within(dailyTable).getByRole("button", { name: "Missing" });

    // Click Missing once -> descending (390, 45, 8).
    await userEvent.click(missingButton);
    let bodyRows = within(dailyTable).getAllByRole("row").slice(1);
    expect(bodyRows.map((r) => within(r).getAllByRole("cell")[1]?.textContent)).toEqual(
      ["Beta List", "Gamma List", "Alpha List"],
    );

    // Click Missing again -> ascending (8, 45, 390).
    await userEvent.click(missingButton);
    bodyRows = within(dailyTable).getAllByRole("row").slice(1);
    expect(bodyRows.map((r) => within(r).getAllByRole("cell")[1]?.textContent)).toEqual(
      ["Alpha List", "Gamma List", "Beta List"],
    );

    // Sort Recent fulfillment by Reference ascending (Autechre before The Smiths).
    const eventsTable = screen.getByRole("table", {
      name: "Recent fulfillment events",
    });
    await userEvent.click(
      within(eventsTable).getByRole("button", { name: "Reference" }),
    );
    const eventRows = within(eventsTable).getAllByRole("row").slice(1);
    expect(
      eventRows.map((r) => within(r).getAllByRole("cell")[2]?.textContent),
    ).toEqual(["Autechre — Amber", "The Smiths — The Queen Is Dead"]);
  });

  it("exports simulated planner recommendations to CSV", async () => {
    planAdminCurationAcquisitions.mockResolvedValue({
      strategy: "highest-acclaim",
      budget: 10,
      listsAdvanced: 2,
      listsCompleted: 0,
      requirementsSatisfied: 2,
      newArtists: 1,
      items: [
        {
          referenceId: "ref-1",
          artist: "Boards of Canada",
          title: "Music Has the Right to Children",
          score: "95.25",
          curationTitles: ["Top 100 Albums", "Best Electronic, Vol. 1"],
          completes: [],
        },
        {
          referenceId: "ref-2",
          artist: 'Artist "Quoted"',
          title: "Album, Deluxe",
          score: null,
          curationTitles: ["Staff Picks"],
          completes: [],
        },
      ],
    });

    renderWithProviders(<CurationsReportPage />, {
      route: "/reports/curations?report=planner",
    });

    const simulateButton = await screen.findByRole("button", {
      name: "Simulate plan",
    });
    const exportButton = screen.getByRole("button", { name: "Export CSV" });
    expect(exportButton).toBeDisabled();

    await userEvent.click(simulateButton);
    expect(await screen.findByText("Boards of Canada")).toBeInTheDocument();
    expect(exportButton).toBeEnabled();

    await userEvent.click(exportButton);
    expect(downloadCsvMock).toHaveBeenCalledWith(
      "curation-planner-highest-acclaim.csv",
      [
        "artist,release,acclaim,affected-curations",
        'Boards of Canada,Music Has the Right to Children,95.25,"Top 100 Albums, Best Electronic, Vol. 1"',
        '"Artist ""Quoted""","Album, Deluxe",—,Staff Picks',
      ].join("\n") + "\n",
    );
  });
});
