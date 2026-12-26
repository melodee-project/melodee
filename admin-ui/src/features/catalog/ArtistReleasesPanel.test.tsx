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
    artistId?: string;
    releaseCount?: number;
    cursor?: string | null;
    nextCursor?: string | null;
    canDelete?: boolean;
    onReload?: () => void;
  } = {},
) {
  return renderWithProviders(
    <ArtistReleasesPanel
      artistId={options.artistId}
      releases={releases}
      releaseCount={options.releaseCount ?? releases.length}
      cursor={options.cursor ?? null}
      nextCursor={options.nextCursor ?? null}
      canDelete={options.canDelete}
      onReload={options.onReload}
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

  it("deletes all checked releases after typed confirmation", async () => {
    const user = userEvent.setup();
    const onReload = vi.fn();
    vi.spyOn(endpoints, "getArtistArtworkSummary").mockResolvedValue({
      releaseCount: 3,
      missingCount: 2,
      manualCount: 0,
      lockedCount: 0,
      artistPortraitMissing: false,
      artistPortraitLocked: false,
    });
    const deleteSpy = vi.spyOn(endpoints, "deleteAdminRelease").mockResolvedValue({
      releasesDeleted: 1,
      tracksDeleted: 5,
      tracksDetached: 0,
      membershipsDeleted: 5,
      creditsDeleted: 5,
      listenerRowsDeleted: 0,
      assetsDeleted: 5,
      artworkRowsDeleted: 0,
      redirectsDeleted: 0,
      mergeRowsDeleted: 0,
      sharesDeleted: 0,
      storageCleanupPending: 0,
    });

    renderPanel(
      [
        release("release-1", "Bootleg One", false),
        release("release-2", "Bootleg Two", false),
        release("release-3", "Keep Studio", false),
      ],
      { artistId: "artist-1", onReload },
    );

    await user.click(screen.getByRole("checkbox", { name: "Select Bootleg One" }));
    await user.click(screen.getByRole("checkbox", { name: "Select Bootleg Two" }));

    await user.click(screen.getByRole("button", { name: /Delete Selected \(2\)/ }));

    const dialog = screen.getByRole("dialog", { name: "Delete 2 selected Releases" });
    expect(within(dialog).getByText("Bootleg One")).toBeInTheDocument();
    expect(within(dialog).getByText("Bootleg Two")).toBeInTheDocument();
    expect(within(dialog).queryByText("Keep Studio")).not.toBeInTheDocument();

    await user.type(within(dialog).getByRole("textbox"), "DELETE");
    await user.click(within(dialog).getByRole("button", { name: "Delete 2 Releases" }));

    await waitFor(() => {
      expect(deleteSpy).toHaveBeenCalledTimes(2);
    });
    expect(deleteSpy).toHaveBeenCalledWith("release-1", true);
    expect(deleteSpy).toHaveBeenCalledWith("release-2", true);
    expect(onReload).toHaveBeenCalledTimes(1);
    await waitFor(() => {
      expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    });
    expect(
      screen.getByRole("checkbox", { name: "Select Bootleg One" }),
    ).not.toBeChecked();
    expect(
      screen.getByRole("checkbox", { name: "Select Bootleg Two" }),
    ).not.toBeChecked();
  });

  it("respects unchecking exclusive Track deletion in bulk delete dialog", async () => {
    const user = userEvent.setup();
    const deleteSpy = vi.spyOn(endpoints, "deleteAdminRelease").mockResolvedValue({
      releasesDeleted: 1,
      tracksDeleted: 0,
      tracksDetached: 0,
      membershipsDeleted: 2,
      creditsDeleted: 2,
      listenerRowsDeleted: 0,
      assetsDeleted: 0,
      artworkRowsDeleted: 0,
      redirectsDeleted: 0,
      mergeRowsDeleted: 0,
      sharesDeleted: 0,
      storageCleanupPending: 0,
    });

    renderPanel([release("release-1", "Bootleg One", false)]);

    await user.click(screen.getByRole("checkbox", { name: "Select Bootleg One" }));
    await user.click(screen.getByRole("button", { name: /Delete Selected \(1\)/ }));

    const dialog = screen.getByRole("dialog", { name: "Delete selected Release" });
    await user.click(
      within(dialog).getByRole("checkbox", {
        name: /Also delete each Release's exclusive Tracks/,
      }),
    );
    await user.type(within(dialog).getByRole("textbox"), "DELETE");
    await user.click(within(dialog).getByRole("button", { name: "Delete 1 Release" }));

    await waitFor(() => {
      expect(deleteSpy).toHaveBeenCalledWith("release-1", false);
    });
  });

  it("keeps failed Releases selected and open on partial bulk delete failure", async () => {
    const user = userEvent.setup();
    const onReload = vi.fn();
    vi.spyOn(endpoints, "deleteAdminRelease")
      .mockResolvedValueOnce({
        releasesDeleted: 1,
        tracksDeleted: 1,
        tracksDetached: 0,
        membershipsDeleted: 1,
        creditsDeleted: 1,
        listenerRowsDeleted: 0,
        assetsDeleted: 1,
        artworkRowsDeleted: 0,
        redirectsDeleted: 0,
        mergeRowsDeleted: 0,
        sharesDeleted: 0,
        storageCleanupPending: 0,
      })
      .mockRejectedValueOnce(
        new ApiError({
          kind: "http",
          status: 409,
          code: "conflict",
          detail: "Release changed during delete.",
        }),
      );

    renderPanel(
      [
        release("release-1", "Bootleg One", false),
        release("release-2", "Bootleg Two", false),
      ],
      { onReload },
    );

    await user.click(screen.getByRole("checkbox", { name: "Select Bootleg One" }));
    await user.click(screen.getByRole("checkbox", { name: "Select Bootleg Two" }));
    await user.click(screen.getByRole("button", { name: /Delete Selected \(2\)/ }));

    const dialog = screen.getByRole("dialog", { name: "Delete 2 selected Releases" });
    await user.type(within(dialog).getByRole("textbox"), "DELETE");
    await user.click(within(dialog).getByRole("button", { name: "Delete 2 Releases" }));

    await waitFor(() => {
      expect(screen.getByText(/Release changed during delete\./)).toBeInTheDocument();
    });
    expect(onReload).toHaveBeenCalledTimes(1);
    expect(
      screen.getByRole("checkbox", { name: "Select Bootleg One" }),
    ).not.toBeChecked();
    expect(screen.getByRole("checkbox", { name: "Select Bootleg Two" })).toBeChecked();
  });

  it("hides Delete Selected when canDelete is false", async () => {
    const user = userEvent.setup();
    renderPanel([release("release-1", "Bootleg One", false)], { canDelete: false });

    await user.click(screen.getByRole("checkbox", { name: "Select Bootleg One" }));

    expect(
      screen.queryByRole("button", { name: /Delete Selected/ }),
    ).not.toBeInTheDocument();
  });
});
