import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { Route, Routes } from "react-router";
import { screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { renderWithProviders } from "../../test/render";
import { ArtworkPage } from "./ArtworkPage";

const uploadArtwork = vi.fn();
const listOwnerArtworks = vi.fn();
const getOwnerArtwork = vi.fn();
const getOwnerIdentity = vi.fn();
const listArtworkExclusions = vi.fn();
const getRelease = vi.fn();
const getArtworkVariant = vi.fn();
const fetchProviderArtwork = vi.fn();

vi.mock("../../api/endpoints", () => ({
  artworkVariantBase: (id: string, revision: number) =>
    `/api/v1/artworks/${id}/${revision}`,
  fetchProviderArtwork: (...args: unknown[]) => fetchProviderArtwork(...args),
  getArtworkVariant: (...args: unknown[]) => getArtworkVariant(...args),
  getOwnerArtwork: (...args: unknown[]) => getOwnerArtwork(...args),
  getOwnerIdentity: (...args: unknown[]) => getOwnerIdentity(...args),
  listArtworkExclusions: (...args: unknown[]) => listArtworkExclusions(...args),
  getRelease: (...args: unknown[]) => getRelease(...args),
  listOwnerArtworks: (...args: unknown[]) => listOwnerArtworks(...args),
  uploadArtwork: (...args: unknown[]) => uploadArtwork(...args),
  ownerArtworkUrl: (kind: string, id: string) => `/api/v1/artworks/${kind}/${id}`,
  cancelArtworkSearch: vi.fn(),
  getArtworkAlternatives: vi.fn(),
  getArtworkSearch: vi.fn(),
  restoreArtwork: vi.fn(),
  revokeArtworkExclusion: vi.fn(),
  searchArtworkAlternatives: vi.fn(),
  selectArtworkAlternative: vi.fn(),
  submitArtworkSearch: vi.fn(),
}));

vi.mock("../capabilities/CapabilitiesProvider", () => ({
  useCapabilities: () => ({ check: () => "granted" }),
}));

const artworkLimit = vi.hoisted(() => ({ bytes: 52_428_800 as number | null }));

vi.mock("../../shared/artworkLimit", () => ({
  useMaxArtworkBytes: () => artworkLimit.bytes,
}));

const ARTIST_ID = "11111111-1111-4111-8111-111111111111";

beforeEach(() => {
  artworkLimit.bytes = 52_428_800;
  listOwnerArtworks.mockResolvedValue({ items: [], nextCursor: null });
  getOwnerIdentity.mockResolvedValue({ resolution: null });
  listArtworkExclusions.mockResolvedValue({ items: [] });
  getArtworkVariant.mockResolvedValue(new Blob());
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

  it("rejects a file above the server-reported artwork limit and names that limit", async () => {
    artworkLimit.bytes = 4;
    const user = userEvent.setup();
    renderWithProviders(
      <Routes>
        <Route path="/library/artwork/:ownerKind/:ownerId" element={<ArtworkPage />} />
      </Routes>,
      { route: `/library/artwork/artist/${ARTIST_ID}` },
    );
    await screen.findByRole("heading", { level: 1, name: "Artwork Management" });
    const input = screen.getByLabelText("Image file");
    await user.upload(
      input,
      new File([new Uint8Array([1, 2, 3, 4, 5])], "too-big.png", { type: "image/png" }),
    );
    expect(await screen.findByText(/1 byte and 4 B/i)).toBeInTheDocument();
    expect(uploadArtwork).not.toHaveBeenCalled();
  });

  it("leaves the upper bound to the API when an older server omits the limit", async () => {
    artworkLimit.bytes = null;
    const user = userEvent.setup();
    renderWithProviders(
      <Routes>
        <Route path="/library/artwork/:ownerKind/:ownerId" element={<ArtworkPage />} />
      </Routes>,
      { route: `/library/artwork/artist/${ARTIST_ID}` },
    );
    await screen.findByRole("heading", { level: 1, name: "Artwork Management" });
    const input = screen.getByLabelText("Image file");
    await user.upload(
      input,
      new File([new Uint8Array([1, 2, 3, 4, 5])], "server-checked.png", {
        type: "image/png",
      }),
    );
    expect(screen.queryByText("File rejected")).not.toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Upload artwork" }));
    expect(await screen.findByText("Artwork uploaded")).toBeInTheDocument();
    expect(uploadArtwork).toHaveBeenCalled();
  });

  it("uses the authoritative current primary even when gallery rows fill the first page", async () => {
    const primaryId = "44444444-4444-4444-8444-444444444444";
    const additional = Array.from({ length: 30 }, (_, index) => ({
      id: `55555555-5555-4555-8555-${String(index).padStart(12, "0")}`,
      ownerKind: "artist",
      ownerId: ARTIST_ID,
      revision: index + 1,
      role: "additional",
      purpose: "artist_portrait",
      sourceKind: "provider",
      contentDigest: "0".repeat(64),
      width: 100,
      height: 100,
      mediaType: "image/jpeg",
      byteSize: 100,
      storageVolumeId: null,
      relativePath: `additional/${index}.jpg`,
      createdAtMillis: index,
      retiredAtMillis: null,
      current: true,
      original: false,
      derivativeCount: 0,
    }));
    const primary = {
      ...additional[0],
      id: primaryId,
      revision: 31,
      role: "primary",
      width: 600,
      height: 600,
      current: true,
      original: true,
      derivativeCount: 1,
    };
    listOwnerArtworks.mockImplementation((filters: { current?: string }) =>
      Promise.resolve(
        filters.current === "primary"
          ? { items: [primary], nextCursor: null }
          : { items: additional, nextCursor: null },
      ),
    );
    getOwnerArtwork.mockImplementation((id: string) =>
      Promise.resolve(
        id === primaryId
          ? {
              ...primary,
              derivatives: [
                {
                  width: 600,
                  height: 600,
                  format: "jpeg",
                  recipe: "delivery-600",
                  relativePath: "primary/600.jpg",
                  byteSize: 200,
                },
              ],
            }
          : { ...additional[0], derivatives: [] },
      ),
    );
    renderWithProviders(
      <Routes>
        <Route path="/library/artwork/:ownerKind/:ownerId" element={<ArtworkPage />} />
      </Routes>,
      { route: `/library/artwork/artist/${ARTIST_ID}` },
    );
    expect(await screen.findByText("600 × 600")).toBeInTheDocument();
    expect(listOwnerArtworks).toHaveBeenCalledWith(
      expect.objectContaining({ current: "primary" }),
      1,
      null,
      expect.any(AbortSignal),
    );
  });

  it("warns before replacing a pre-existing current primary", async () => {
    const primaryThing = {
      id: "77777777-7777-4777-8777-777777777777",
      ownerKind: "artist",
      ownerId: ARTIST_ID,
      revision: 4,
      role: "primary",
      purpose: "artist_portrait",
      sourceKind: "upload",
      contentDigest: "0".repeat(64),
      width: 600,
      height: 600,
      mediaType: "image/jpeg",
      byteSize: 100,
      storageVolumeId: null,
      relativePath: "primary/4.jpg",
      createdAtMillis: 4,
      retiredAtMillis: null,
      current: true,
      original: true,
      derivativeCount: 1,
      derivatives: [
        {
          width: 600,
          height: 600,
          format: "jpeg",
          recipe: "delivery-600",
          relativePath: "primary/600.jpg",
          byteSize: 200,
        },
      ],
    };
    listOwnerArtworks.mockResolvedValue({
      items: [primaryThing],
      nextCursor: null,
    });
    getOwnerArtwork.mockResolvedValue(primaryThing);
    const user = userEvent.setup();
    renderWithProviders(
      <Routes>
        <Route path="/library/artwork/:ownerKind/:ownerId" element={<ArtworkPage />} />
      </Routes>,
      { route: `/library/artwork/artist/${ARTIST_ID}` },
    );
    await screen.findByRole("heading", { level: 1, name: "Artwork Management" });
    const input = screen.getByLabelText("Image file");
    await user.upload(
      input,
      new File([new Uint8Array([1, 2, 3])], "replacement.jpg", {
        type: "image/jpeg",
      }),
    );
    await user.click(screen.getByRole("button", { name: "Upload artwork" }));
    expect(await screen.findByText("Replace current artwork?")).toBeInTheDocument();
    expect(uploadArtwork).not.toHaveBeenCalled();
    await user.click(screen.getByRole("button", { name: "Upload replacement" }));
    expect(await screen.findByText("Artwork uploaded")).toBeInTheDocument();
    expect(uploadArtwork).toHaveBeenCalled();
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
