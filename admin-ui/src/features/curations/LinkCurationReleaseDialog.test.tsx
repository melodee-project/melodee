import { afterEach, describe, expect, it, vi } from "vitest";
import { fireEvent, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { renderWithProviders } from "../../test/render";
import { LinkCurationReleaseDialog } from "./LinkCurationReleaseDialog";
import { jsonResponse, mockApi } from "../playlists/testSupport";

const REFERENCE_ID = "d65ee48c-0000-4000-8000-000000001200";
const RELEASE_ID = "44444444-4444-4444-8444-444444444444";
const PASTED_RELEASE_ID = "55555555-5555-4555-8555-555555555555";

describe("LinkCurationReleaseDialog", () => {
  afterEach(() => {
    vi.restoreAllMocks();
    vi.unstubAllGlobals();
  });

  it("pre-populates the search, displays catalog releases, and links the selected release", async () => {
    const user = userEvent.setup({ delay: null });
    const onLinked = vi.fn();
    const onClose = vi.fn();
    const { calls } = mockApi([
      {
        match: (url, init) =>
          (!init?.method || init.method === "GET") && url.startsWith("/api/v1/search?"),
        handle: () =>
          jsonResponse({
            artists: [],
            releases: [
              {
                id: RELEASE_ID,
                title: "The Parallax II: Future Sequence",
                mainArtist: {
                  id: "22222222-2222-4222-8222-222222222222",
                  name: "Between the Buried and Me",
                },
                originalYear: 2012,
                kind: "album",
                classification: "album",
                revision: 1,
              },
            ],
            tracks: [],
            nextCursors: {},
            counts: { artists: 0, releases: 1, tracks: 0 },
          }),
      },
      {
        match: (url, init) =>
          init?.method === "POST" &&
          url === `/api/v1/admin/curation-references/${REFERENCE_ID}/confirm-candidate`,
        handle: () => jsonResponse({ status: "confirmed" }),
      },
    ]);

    renderWithProviders(
      <LinkCurationReleaseDialog
        opened
        referenceId={REFERENCE_ID}
        referenceArtist="Between the Buried and Me"
        referenceTitle="The Parallax II - Future Sequence"
        referenceYear={2012}
        currentReleaseId={null}
        onClose={onClose}
        onLinked={onLinked}
      />,
    );

    const searchBox = await screen.findByLabelText(/Catalog Release search/i);
    expect(searchBox).toHaveValue("The Parallax II - Future Sequence");

    expect(
      await screen.findByText("The Parallax II: Future Sequence"),
    ).toBeInTheDocument();
    expect(screen.getByText("Between the Buried and Me")).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "Link" }));

    await waitFor(() => expect(onLinked).toHaveBeenCalledTimes(1));
    expect(onClose).toHaveBeenCalledTimes(1);
    const confirmCall = calls.find(
      (call) =>
        call.init?.method === "POST" &&
        call.url ===
          `/api/v1/admin/curation-references/${REFERENCE_ID}/confirm-candidate`,
    );
    expect(confirmCall?.body).toEqual({ candidateId: RELEASE_ID });
  });

  it("allows linking directly when a Release UUID is pasted into search", async () => {
    const user = userEvent.setup({ delay: null });
    const onLinked = vi.fn();
    const onClose = vi.fn();
    const { calls } = mockApi([
      {
        match: (url, init) =>
          (!init?.method || init.method === "GET") && url.startsWith("/api/v1/search?"),
        handle: () =>
          jsonResponse({
            artists: [],
            releases: [],
            tracks: [],
            nextCursors: {},
            counts: { artists: 0, releases: 0, tracks: 0 },
          }),
      },
      {
        match: (url, init) =>
          init?.method === "POST" &&
          url === `/api/v1/admin/curation-references/${REFERENCE_ID}/confirm-candidate`,
        handle: () => jsonResponse({ status: "confirmed" }),
      },
    ]);

    renderWithProviders(
      <LinkCurationReleaseDialog
        opened
        referenceId={REFERENCE_ID}
        referenceArtist="Opeth"
        referenceTitle="Deliverance & Damnation"
        referenceYear={2002}
        currentReleaseId={null}
        onClose={onClose}
        onLinked={onLinked}
      />,
    );

    const searchBox = await screen.findByLabelText(/Catalog Release search/i);
    fireEvent.change(searchBox, { target: { value: PASTED_RELEASE_ID } });

    const directButton = await screen.findByRole("button", {
      name: "Link by Release ID",
    });
    await user.click(directButton);

    await waitFor(() => expect(onLinked).toHaveBeenCalledTimes(1));
    expect(onClose).toHaveBeenCalledTimes(1);
    const confirmCall = calls.find(
      (call) =>
        call.init?.method === "POST" &&
        call.url ===
          `/api/v1/admin/curation-references/${REFERENCE_ID}/confirm-candidate`,
    );
    expect(confirmCall?.body).toEqual({ candidateId: PASTED_RELEASE_ID });
  });
});
