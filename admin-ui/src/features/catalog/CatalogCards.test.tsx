import { describe, expect, it } from "vitest";
import { screen } from "@testing-library/react";
import { renderWithProviders } from "../../test/render";
import { ArtistCard, ReleaseCard } from "./CatalogCards";

describe("catalog cards", () => {
  it("links an Artist card to the Artist detail", () => {
    renderWithProviders(
      <ArtistCard
        artist={{ id: "artist-1", name: "The Artist" }}
        to="/library/artists/artist-1"
      />,
    );
    const link = screen.getByRole("link", { name: "Open Artist The Artist" });
    expect(link).toHaveAttribute("href", "/library/artists/artist-1");
    expect(link).toHaveTextContent("The Artist");
  });

  it("shows Release metadata and reports runtime coverage", () => {
    renderWithProviders(
      <ReleaseCard
        release={{
          id: "release-1",
          title: "The Release",
          originalYear: 2024,
          mainArtist: { id: "artist-1", name: "The Artist" },
        }}
        trackCount={3}
        runtimeMs={180000}
        runtimeKnownTrackCount={2}
      />,
    );
    expect(screen.getByText("The Release")).toBeInTheDocument();
    expect(screen.getByText("The Artist")).toBeInTheDocument();
    expect(
      screen.getByText(/3 tracks · 2024 · 3:00 known · 2 of 3 tracks/),
    ).toBeInTheDocument();
  });
});
