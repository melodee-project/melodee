import { afterEach, describe, expect, it, vi } from "vitest";
import { screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { renderWithProviders } from "../../test/render";
import { expectNoUnexpectedDiagnostics } from "../../test/diagnostics";
import { CommunityRatingSharingDialog } from "./CommunityRatingSharingDialog";
import { jsonResponse, mockApi } from "./testSupport";

afterEach(() => {
  vi.unstubAllGlobals();
});

const sharing = (value: boolean, revision = 2) => ({
  shareRatingsWithCommunity: value,
  revision,
  updatedAtMillis: Date.UTC(2026, 11, 5, 12),
});

function renderDialog() {
  return renderWithProviders(
    <CommunityRatingSharingDialog opened onClose={() => undefined} />,
    { route: "/library/playlists" },
  );
}

describe("rating-sharing consent dialog", () => {
  it("starts unchecked and saves the authoritative value with the current revision", async () => {
    const { calls } = mockApi([
      {
        match: (url, init) =>
          (init?.method ?? "GET") === "GET" &&
          url === "/api/v1/listener/community-sharing",
        handle: () => jsonResponse(sharing(false, 2)),
      },
      {
        match: (url, init) =>
          init?.method === "PUT" && url === "/api/v1/listener/community-sharing",
        handle: () => jsonResponse(sharing(true, 3)),
      },
    ]);
    renderDialog();
    const checkbox = await screen.findByRole("checkbox", {
      name: /Share whether Tracks have ratings/i,
    });
    expect(checkbox).not.toBeChecked();
    await userEvent.click(checkbox);
    await userEvent.click(screen.getByRole("button", { name: "Save consent" }));
    await waitFor(() =>
      expect(calls.some((call) => call.init?.method === "PUT")).toBe(true),
    );
    const put = calls.find((call) => call.init?.method === "PUT");
    expect(put?.body).toEqual({ shareRatingsWithCommunity: true, revision: 2 });
    expect(
      await screen.findByText(/Rating existence is now shared/i),
    ).toBeInTheDocument();
    expectNoUnexpectedDiagnostics();
  });

  it("explains withdrawal and sends an explicit false value", async () => {
    const { calls } = mockApi([
      {
        match: (url, init) =>
          (init?.method ?? "GET") === "GET" && url.endsWith("/community-sharing"),
        handle: () => jsonResponse(sharing(true, 4)),
      },
      {
        match: (url, init) =>
          init?.method === "PUT" && url.endsWith("/community-sharing"),
        handle: () => jsonResponse(sharing(false, 5)),
      },
    ]);
    renderDialog();
    const checkbox = await screen.findByRole("checkbox", {
      name: /Share whether Tracks have ratings/i,
    });
    expect(checkbox).toBeChecked();
    await userEvent.click(checkbox);
    expect(
      await screen.findByText(/Withdrawal changes community results/i),
    ).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Save consent" }));
    await waitFor(() =>
      expect(calls.some((call) => call.init?.method === "PUT")).toBe(true),
    );
    expect(calls.find((call) => call.init?.method === "PUT")?.body).toEqual({
      shareRatingsWithCommunity: false,
      revision: 4,
    });
  });

  it("does not overwrite a newer revision and offers a re-read", async () => {
    let gets = 0;
    mockApi([
      {
        match: (url, init) =>
          (init?.method ?? "GET") === "GET" && url.endsWith("/community-sharing"),
        handle: () => {
          gets += 1;
          return jsonResponse(sharing(gets === 1 ? false : true, gets === 1 ? 2 : 5));
        },
      },
      {
        match: (url, init) =>
          init?.method === "PUT" && url.endsWith("/community-sharing"),
        handle: () =>
          jsonResponse(
            { error: { code: "revision_conflict", message: "changed" } },
            409,
          ),
      },
    ]);
    renderDialog();
    const checkbox = await screen.findByRole("checkbox", {
      name: /Share whether Tracks have ratings/i,
    });
    await userEvent.click(checkbox);
    await userEvent.click(screen.getByRole("button", { name: "Save consent" }));
    expect(
      await screen.findByText(/Your consent changed elsewhere/i),
    ).toBeInTheDocument();
    await userEvent.click(
      screen.getByRole("button", { name: "Re-read current values" }),
    );
    await waitFor(() => expect(gets).toBe(2));
    expect(
      await screen.findByRole("checkbox", {
        name: /Share whether Tracks have ratings/i,
      }),
    ).toBeChecked();
  });
});
