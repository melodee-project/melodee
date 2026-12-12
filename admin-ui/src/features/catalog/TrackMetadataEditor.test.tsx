import { beforeEach, describe, expect, it, vi } from "vitest";
import { screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { renderWithProviders } from "../../test/render";
import { TrackMetadataEditor, TrackTagPanel } from "./TrackMetadataEditor";
import type { TrackDetail, TrackTags } from "../../api/types";

const updateTrack = vi.fn();
const writeTrackTags = vi.fn();
const getTrackTags = vi.fn();
const getEditingVocabulary = vi.fn();

vi.mock("../../api/endpoints", () => ({
  updateTrack: (...args: unknown[]) => updateTrack(...args),
  writeTrackTags: (...args: unknown[]) => writeTrackTags(...args),
  getTrackTags: (...args: unknown[]) => getTrackTags(...args),
  getEditingVocabulary: (...args: unknown[]) => getEditingVocabulary(...args),
  searchCatalog: vi.fn(async () => ({
    artists: [],
    releases: [],
    tracks: [],
    nextCursors: {},
  })),
  listGenres: vi.fn(async () => ({ registryVersion: 1, items: [] })),
}));

const TRACK_ID = "11111111-1111-4111-8111-111111111111";
const RELEASE_ID = "22222222-2222-4222-8222-222222222222";
const MEMBERSHIP_ID = "33333333-3333-4333-8333-333333333333";
const ASSET_ID = "44444444-4444-4444-8444-444444444444";

function track(): TrackDetail {
  return {
    id: TRACK_ID,
    title: "Api Song 1",
    durationMs: 60_000,
    favorite: false,
    revision: 1,
    genres: ["Rock"],
    credits: [
      {
        artistId: "55555555-5555-4555-8555-555555555555",
        artistName: "Api Artist",
        role: "primary_artist",
        position: 1,
      },
    ],
    memberships: [
      {
        id: MEMBERSHIP_ID,
        releaseId: RELEASE_ID,
        releaseTitle: "Api Album",
        releaseKind: "real",
        discNumber: 1,
        position: 1,
        isAddition: false,
        releaseYear: 2024,
        releaseRevision: 1,
        releaseMainArtistId: "55555555-5555-4555-8555-555555555555",
        releaseMainArtistName: "Api Artist",
      },
    ],
    membershipTotal: 1,
    membershipsTruncated: false,
    listenerState: { favorite: false, rating: null, disliked: false, pinned: false },
    sortTitle: "Song 1, Api",
    comment: "Original comment",
    bpm: 120,
  } as TrackDetail;
}

function tags(): TrackTags {
  return {
    revision: 2,
    membershipId: MEMBERSHIP_ID,
    asset: { id: ASSET_ID, format: "mp3", digest: "a".repeat(64), byteSize: 1024 },
    tags: {
      title: "Corrected Song",
      sortTitle: "Song, Corrected",
      artist: "Api Artist",
      albumArtist: "Api Artist",
      album: "Corrected Album",
      year: 1999,
      trackNumber: 3,
      discNumber: 2,
      genre: "Rock",
      composer: null,
      comment: "Editorial note",
      bpm: 128,
    },
  } as TrackTags;
}

describe("TrackMetadataEditor", () => {
  beforeEach(() => {
    updateTrack.mockReset();
    writeTrackTags.mockReset();
    getTrackTags.mockReset();
    updateTrack.mockResolvedValue({ revision: 2 });
    writeTrackTags.mockResolvedValue({
      status: "written",
      revision: 2,
      previousAssetId: ASSET_ID,
      assetId: "66666666-6666-4666-8666-666666666666",
      tags: tags().tags,
    });
    getTrackTags.mockResolvedValue(tags());
  });

  it("saves Track, Release and membership values and writes tags", async () => {
    const onSaved = vi.fn();
    renderWithProviders(<TrackMetadataEditor track={track()} onSaved={onSaved} />);

    const title = screen.getByLabelText(/^Title/);
    await userEvent.clear(title);
    await userEvent.type(title, "Corrected Song");
    const sortTitle = screen.getByLabelText("Sort title");
    await userEvent.clear(sortTitle);
    await userEvent.type(sortTitle, "Song, Corrected");
    const comment = screen.getByLabelText("Comment");
    await userEvent.clear(comment);
    await userEvent.type(comment, "Editorial note");
    const bpm = screen.getByLabelText("BPM");
    await userEvent.clear(bpm);
    await userEvent.type(bpm, "128");
    const year = screen.getByLabelText("Year");
    await userEvent.clear(year);
    await userEvent.type(year, "1999");
    const album = screen.getByLabelText("Album");
    await userEvent.clear(album);
    await userEvent.type(album, "Corrected Album");
    const position = screen.getByLabelText("Track number");
    await userEvent.clear(position);
    await userEvent.type(position, "3");

    await userEvent.click(screen.getByRole("button", { name: /Save track metadata/ }));

    await waitFor(() => expect(updateTrack).toHaveBeenCalledTimes(1));
    expect(updateTrack).toHaveBeenCalledWith(
      TRACK_ID,
      expect.objectContaining({
        revision: 1,
        title: "Corrected Song",
        sortTitle: "Song, Corrected",
        comment: "Editorial note",
        bpm: 128,
        membership: expect.objectContaining({
          id: MEMBERSHIP_ID,
          position: 3,
          discNumber: 1,
        }),
        release: expect.objectContaining({
          id: RELEASE_ID,
          revision: 1,
          title: "Corrected Album",
          originalYear: 1999,
        }),
      }),
    );
    expect(writeTrackTags).toHaveBeenCalledWith(TRACK_ID, {
      revision: 2,
      membershipId: MEMBERSHIP_ID,
    });
    await waitFor(() => expect(onSaved).toHaveBeenCalled());
  });

  it("shows a warning instead of claiming the tag write succeeded", async () => {
    writeTrackTags.mockRejectedValueOnce(new Error("nope"));
    const onSaved = vi.fn();
    renderWithProviders(<TrackMetadataEditor track={track()} onSaved={onSaved} />);
    await userEvent.click(screen.getByRole("button", { name: /Save track metadata/ }));
    await waitFor(() => expect(onSaved).toHaveBeenCalled());
    expect(screen.getByText(/Metadata saved; tag write failed/)).toBeInTheDocument();
  });
});

describe("TrackTagPanel", () => {
  beforeEach(() => {
    getTrackTags.mockReset();
    writeTrackTags.mockReset();
    getTrackTags.mockResolvedValue(tags());
    writeTrackTags.mockResolvedValue({
      status: "written",
      revision: 2,
      previousAssetId: ASSET_ID,
      assetId: "66666666-6666-4666-8666-666666666666",
      tags: tags().tags,
    });
  });

  it("previews the projection and writes it to the preferred asset", async () => {
    const onWritten = vi.fn();
    renderWithProviders(
      <TrackTagPanel
        trackId={TRACK_ID}
        memberships={track().memberships ?? []}
        revision={2}
        onWritten={onWritten}
      />,
    );
    expect(await screen.findByText("Corrected Song")).toBeInTheDocument();
    expect(screen.getByText("Corrected Album")).toBeInTheDocument();
    await userEvent.click(
      screen.getByRole("button", { name: /Write tags to preferred media/ }),
    );
    await waitFor(() =>
      expect(writeTrackTags).toHaveBeenCalledWith(TRACK_ID, {
        revision: 2,
        membershipId: MEMBERSHIP_ID,
      }),
    );
    await waitFor(() => expect(onWritten).toHaveBeenCalled());
  });
});
