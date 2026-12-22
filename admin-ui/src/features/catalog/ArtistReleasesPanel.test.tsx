import { afterEach, describe, expect, it, vi } from "vitest";
import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { renderWithProviders } from "../../test/render";
import * as endpoints from "../../api/endpoints";
import { ApiError } from "../../api/errors";
import type { ArtworkSearchDetail, Release } from "../../api/types";
import { ArtistReleasesPanel } from "./ArtistReleasesPanel";

function release(
  id: string,
  title: string,
  hasPrimaryArtwork: boolean | undefined,
): Release {
  return {
    id,
    title,
    kind: "real",
    classification: "studio",
    originalYear: 2001,
    revision: 1,
    hasPrimaryArtwork,
    mainArtist: { id: "artist-1", name: "Artist One" },
  };
}

function renderPanel(
  releases: Release[],
  options: {
    releaseCount?: number;
    cursor?: string | null;
    nextCursor?: string | null;
  } = {},
) {
  return renderWithProviders(
    <ArtistReleasesPanel
      releases={releases}
      releaseCount={options.releaseCount ?? releases.length}
      cursor={options.cursor ?? null}
      nextCursor={options.nextCursor ?? null}
      onCursorChange={() => undefined}
    />,
  );
}

describe("ArtistReleasesPanel", () => {
  it("shows release covers and marks only explicitly missing artwork", () => {
    renderPanel([
      release("release-1", "Covered", true),
      release("release-2", "No Cover", false),
    ]);

    expect(screen.getByText("1 of 2 without artwork")).toBeInTheDocument();
    expect(
      screen.getByRole("img", { name: "No Cover has no artwork" }),
    ).toBeInTheDocument();
    expect(screen.getAllByText("No artwork")).toHaveLength(1);
    expect(screen.getByText("Covered")).toBeInTheDocument();
  });

  it("filters the loaded page to releases missing artwork", async () => {
    const user = userEvent.setup();
    renderPanel([
      release("release-1", "Covered", true),
      release("release-2", "No Cover", false),
    ]);

    await user.click(screen.getByRole("button", { name: /Missing artwork/ }));

    expect(screen.getByText("No Cover")).toBeInTheDocument();
    expect(screen.queryByText("Covered")).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: /Missing artwork/ })).toHaveAttribute(
      "aria-pressed",
      "true",
    );
  });

  it("keeps the table view explicit about missing artwork", async () => {
    const user = userEvent.setup();
    renderPanel([
      release("release-1", "Covered", true),
      release("release-2", "No Cover", false),
    ]);

    await user.click(screen.getByRole("button", { name: "Table" }));

    const table = screen.getByRole("table");
    expect(within(table).getByText("Covered")).toBeInTheDocument();
    expect(within(table).getByText("Missing artwork")).toBeInTheDocument();
  });

  it("labels missing counts as page-local while more Releases exist", () => {
    renderPanel([release("release-1", "No Cover", false)], {
      releaseCount: 40,
      nextCursor: "release-next",
    });

    expect(screen.getByText("1 without artwork on this page")).toBeInTheDocument();
    expect(screen.getByText("Showing 1 of 40 Releases")).toBeInTheDocument();
    expect(
      screen.getByRole("button", { name: "Next Releases page" }),
    ).toBeInTheDocument();
  });

  it("does not treat an older response without artwork status as missing", () => {
    renderPanel([release("release-1", "Older response", undefined)]);

    expect(screen.getByText("Artwork status unavailable")).toBeInTheDocument();
    expect(
      screen.queryByRole("img", { name: /has no artwork/ }),
    ).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: /Missing artwork/ })).toBeDisabled();
  });

  afterEach(() => {
    vi.restoreAllMocks();
  });

  it("notifies the parent when the user changes pages", async () => {
    const user = userEvent.setup();
    const onCursorChange = vi.fn();
    renderWithProviders(
      <ArtistReleasesPanel
        releases={[release("release-1", "Covered", true)]}
        releaseCount={2}
        cursor={null}
        nextCursor="release-next"
        onCursorChange={onCursorChange}
      />,
    );

    await user.click(screen.getByRole("button", { name: "Next Releases page" }));

    expect(onCursorChange).toHaveBeenCalledWith("release-next");
  });

  it("warns clearly when an artwork search completes with disabled providers", async () => {
    vi.spyOn(endpoints, "getArtistArtworkSummary").mockResolvedValue({
      releaseCount: 1,
      missingCount: 1,
      manualCount: 0,
      lockedCount: 0,
      artistPortraitMissing: false,
      artistPortraitLocked: false,
    });
    const detail: ArtworkSearchDetail = {
      id: "batch-1",
      requestedBy: "account:admin",
      trigger: "manual",
      scopeKind: "artist_missing",
      artistId: "artist-1",
      purpose: "front",
      preview: false,
      status: "completed",
      totalTargets: 1,
      processed: 1,
      filled: 0,
      replaced: 0,
      unchanged: 0,
      skipped: 0,
      failed: 0,
      needsReview: 1,
      createdAtMillis: 1_700_000_000_000,
      enumerationComplete: true,
      lookupsComplete: true,
      ownerCounts: [],
      providerCounts: [],
      hasMore: false,
      targets: [
        {
          id: "target-1",
          ownerKind: "release",
          ownerId: "release-2",
          purpose: "front",
          intent: "fill",
          state: "needs_review",
          attempts: 1,
          outcomeCode: "artwork.provider.disabled",
        },
      ],
    };
    vi.spyOn(endpoints, "getArtworkSearch").mockResolvedValue(detail);

    renderWithProviders(
      <ArtistReleasesPanel
        artistId="artist-1"
        releases={[release("release-2", "No Cover", false)]}
        releaseCount={1}
        cursor={null}
        nextCursor={null}
        onCursorChange={() => undefined}
      />,
      { route: "/library/artists/artist-1?artworkBatch=batch-1" },
    );

    await waitFor(() => {
      expect(
        screen.getByText(/No external artwork providers are enabled on this server/i),
      ).toBeInTheDocument();
    });
    expect(screen.getByText(/MELODEE_ARTWORK_PROVIDERS/)).toBeInTheDocument();
  });

  it("surfaces polling errors for an active artwork search", async () => {
    vi.spyOn(endpoints, "getArtistArtworkSummary").mockResolvedValue({
      releaseCount: 1,
      missingCount: 1,
      manualCount: 0,
      lockedCount: 0,
      artistPortraitMissing: false,
      artistPortraitLocked: false,
    });
    vi.spyOn(endpoints, "getArtworkSearch").mockRejectedValue(
      new ApiError({
        kind: "http",
        status: 500,
        code: "internal_error",
      }),
    );

    renderWithProviders(
      <ArtistReleasesPanel
        artistId="artist-1"
        releases={[release("release-2", "No Cover", false)]}
        releaseCount={1}
        cursor={null}
        nextCursor={null}
        onCursorChange={() => undefined}
      />,
      { route: "/library/artists/artist-1?artworkBatch=batch-err" },
    );

    await waitFor(() => {
      expect(screen.getByRole("alert")).toBeInTheDocument();
    });
  });
});
