import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { renderWithProviders } from "../../test/render";
import { ReviewsPage } from "./ReviewsPage";
import type { ReviewPage } from "../../api/types";

const listReviews = vi.fn();
const getReview = vi.fn();

vi.mock("../../api/endpoints", () => ({
  listReviews: (...args: unknown[]) => listReviews(...args),
  getReview: (...args: unknown[]) => getReview(...args),
}));

function reviewPage(): ReviewPage {
  return {
    items: [
      {
        id: "11111111-1111-4111-8111-111111111111",
        operationId: "22222222-2222-4222-8222-222222222222",
        generation: 1,
        subject: "Tidal Forms / 01.flac",
        reasonCode: "required_field_missing",
        missingFields: ["track_title"],
        state: "open",
      },
      {
        id: "33333333-3333-4333-8333-333333333333",
        operationId: "44444444-4444-4444-8444-444444444444",
        generation: 2,
        subject: "Blue District / 04.flac",
        reasonCode: "ambiguous_match",
        missingFields: [],
        state: "open",
      },
      {
        id: "55555555-5555-4555-8555-555555555555",
        operationId: "66666666-6666-4666-8666-666666666666",
        generation: 3,
        subject: "Live at the Harbor",
        reasonCode: "release_classification",
        missingFields: [],
        state: "open",
      },
    ],
    reasonCounts: [
      { reasonCode: "required_field_missing", count: 4 },
      { reasonCode: "ambiguous_match", count: 2 },
      { reasonCode: "release_classification", count: 1 },
    ],
    openTotal: 7,
  };
}

beforeEach(() => {
  listReviews.mockResolvedValue(reviewPage());
  getReview.mockResolvedValue(null);
});

afterEach(() => {
  vi.clearAllMocks();
});

describe("review queue reason breakdown", () => {
  it("shows queue-wide counts and the open total above the page", async () => {
    renderWithProviders(<ReviewsPage />, { route: "/corrections/reviews" });

    const breakdown = await screen.findByRole("table", {
      name: /open review cases by reason across the whole queue/i,
    });
    expect(within(breakdown).getByText("Required field missing")).toBeInTheDocument();
    expect(within(breakdown).getByText("Ambiguous match")).toBeInTheDocument();
    expect(within(breakdown).getByText("Release classification")).toBeInTheDocument();
    expect(within(breakdown).getByText("4")).toBeInTheDocument();
    expect(within(breakdown).getByText("2")).toBeInTheDocument();
    expect(within(breakdown).getByText("1")).toBeInTheDocument();
    expect(within(breakdown).getByText("All open reviews")).toBeInTheDocument();
    expect(within(breakdown).getByText("7")).toBeInTheDocument();
    expect(
      screen.getByText(/all open cases · independent of this page/i),
    ).toBeInTheDocument();
  });

  it("keeps the breakdown queue-wide while the page-only filter narrows rows", async () => {
    renderWithProviders(<ReviewsPage />, { route: "/corrections/reviews" });

    const breakdown = await screen.findByRole("table", {
      name: /open review cases by reason across the whole queue/i,
    });
    const pageTable = await screen.findByRole("table", {
      name: /ingestion review cases on this page/i,
    });
    expect(within(pageTable).getAllByRole("row")).toHaveLength(4);

    const filter = screen.getByRole("textbox", {
      name: /filter reviews on this page/i,
    });
    await userEvent.type(filter, "Blue District");

    await waitFor(() => expect(within(pageTable).getAllByRole("row")).toHaveLength(2));
    expect(within(pageTable).getByText("Blue District / 04.flac")).toBeInTheDocument();
    expect(
      within(pageTable).queryByText("Tidal Forms / 01.flac"),
    ).not.toBeInTheDocument();
    // The global breakdown is unaffected by the page-only filter.
    expect(within(breakdown).getByText("All open reviews")).toBeInTheDocument();
    expect(within(breakdown).getByText("7")).toBeInTheDocument();
  });
});
