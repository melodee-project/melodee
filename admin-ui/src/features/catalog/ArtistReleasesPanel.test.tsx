import { describe, expect, it, vi } from "vitest";
import { screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { renderWithProviders } from "../../test/render";
import type { Release } from "../../api/types";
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
});
