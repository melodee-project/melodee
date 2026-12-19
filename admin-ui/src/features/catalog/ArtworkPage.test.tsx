import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { Route, Routes } from "react-router";
import { screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { renderWithProviders } from "../../test/render";
import { ArtworkPage } from "./ArtworkPage";

const uploadArtwork = vi.fn();
const listOwnerArtworks = vi.fn();
const getOwnerArtwork = vi.fn();
const getRelease = vi.fn();
const getArtworkVariant = vi.fn();
const fetchProviderArtwork = vi.fn();

vi.mock("../../api/endpoints", () => ({
  artworkVariantBase: (id: string, revision: number) =>
    `/api/v1/artworks/${id}/${revision}`,
  fetchProviderArtwork: (...args: unknown[]) => fetchProviderArtwork(...args),
  getArtworkVariant: (...args: unknown[]) => getArtworkVariant(...args),
  getOwnerArtwork: (...args: unknown[]) => getOwnerArtwork(...args),
  getRelease: (...args: unknown[]) => getRelease(...args),
  listOwnerArtworks: (...args: unknown[]) => listOwnerArtworks(...args),
  uploadArtwork: (...args: unknown[]) => uploadArtwork(...args),
}));

vi.mock("../capabilities/CapabilitiesProvider", () => ({
  useCapabilities: () => ({ check: () => "granted" }),
}));

const ARTIST_ID = "11111111-1111-4111-8111-111111111111";

beforeEach(() => {
  listOwnerArtworks.mockResolvedValue({ items: [], nextCursor: null });
  uploadArtwork.mockResolvedValue({
    id: "22222222-2222-4222-8222-222222222222",
    revision: 1,
    width: 64,
    height: 64,
    sizes: [],
    basePath: "/api/v1/artworks/22222222-2222-4222-8222-222222222222/1",
  });
  fetchProviderArtwork.mockResolvedValue({
    id: "33333333-3333-4333-8333-333333333333",
    revision: 1,
    width: 64,
    height: 64,
    sizes: [],
    basePath: "/api/v1/artworks/33333333-3333-4333-8333-333333333333/1",
  });
});

afterEach(() => {
  vi.clearAllMocks();
});

describe("artwork upload", () => {
  it("accepts and uploads a WebP image with its matching content type", async () => {
    const user = userEvent.setup();
    renderWithProviders(
      <Routes>
        <Route path="/library/artwork/:ownerKind/:ownerId" element={<ArtworkPage />} />
      </Routes>,
      { route: `/library/artwork/artist/${ARTIST_ID}` },
    );
    expect(
      await screen.findByRole("heading", { level: 1, name: "Artwork Management" }),
    ).toBeInTheDocument();

    const input = screen.getByLabelText("Image file");
    expect(input).toHaveAttribute("accept", "image/jpeg,image/png,image/webp");
    const file = new File([new Uint8Array([1, 2, 3, 4])], "artist.webp", {
      type: "image/webp",
    });
    await user.upload(input, file);
    expect(screen.queryByText("File rejected")).not.toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "Upload artwork" }));
    expect(await screen.findByText("Artwork uploaded")).toBeInTheDocument();
    expect(uploadArtwork).toHaveBeenCalledWith(
      "artist",
      ARTIST_ID,
      expect.any(Blob),
      "image/webp",
    );
  });

  it("fetches a public HTTPS image URL and rejects a non-loopback HTTP URL", async () => {
    const user = userEvent.setup();
    renderWithProviders(
      <Routes>
        <Route path="/library/artwork/:ownerKind/:ownerId" element={<ArtworkPage />} />
      </Routes>,
      { route: `/library/artwork/artist/${ARTIST_ID}` },
    );
    await screen.findByRole("heading", { level: 1, name: "Artwork Management" });

    const input = screen.getByLabelText("Image URL");
    await user.type(input, "http://example.com/cover.jpg");
    await user.click(screen.getByRole("button", { name: "Fetch artwork" }));
    expect(screen.getByRole("alert")).toHaveTextContent(
      "Only public HTTPS image URLs are accepted",
    );
    expect(fetchProviderArtwork).not.toHaveBeenCalled();

    await user.clear(input);
    await user.type(input, "https://imgs.search.brave.com/example/cover.jpg");
    await user.click(screen.getByRole("button", { name: "Fetch artwork" }));
    expect(await screen.findByText("Artwork fetched")).toBeInTheDocument();
    expect(fetchProviderArtwork).toHaveBeenCalledWith(
      "artist",
      ARTIST_ID,
      "https://imgs.search.brave.com/example/cover.jpg",
    );
  });
});
