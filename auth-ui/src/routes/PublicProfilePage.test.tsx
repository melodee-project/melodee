import { afterEach, describe, expect, it, vi } from "vitest";
import { screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { errorResponse, mockApi } from "../test/api";
import { jsonResponse, renderAt } from "../test/render";
import type { PublicProfile } from "../api/publicProfile";

const NOW = Date.UTC(2026, 11, 18, 15, 0, 0);
const PROFILE_KEY = "0123456789abcdef0123456789abcdef";
const TRACK_ID = "11111111-1111-4111-8111-111111111111";
const ARTIST_ID = "22222222-2222-4222-8222-222222222222";
const RELEASE_ID = "33333333-3333-4333-8333-333333333333";
const EVENT_ID = "44444444-4444-4444-8444-444444444444";
const PLAYLIST_ID = "55555555-5555-4555-8555-555555555555";

const originalClipboard = Object.getOwnPropertyDescriptor(navigator, "clipboard");

afterEach(() => {
  if (originalClipboard) {
    Object.defineProperty(navigator, "clipboard", originalClipboard);
  } else {
    Reflect.deleteProperty(navigator, "clipboard");
  }
});

function profile(): PublicProfile {
  return {
    generatedAtMillis: NOW,
    profileKey: PROFILE_KEY,
    profilePath: `/user/${PROFILE_KEY}`,
    displayName: "Maya Public",
    tagline: "Warm synths and quiet B-sides.",
    createdAtMillis: Date.UTC(2024, 2, 15, 12, 0, 0),
    email: "maya@example.test",
    websiteUrl: "https://example.test/maya",
    avatarUrl: `/api/v1/public/profiles/${PROFILE_KEY}/avatar`,
    counts: {
      qualifiedPlays: 18_432,
      playedMillis: 4_622_400_000,
      distinctTracks: 7_804,
      distinctArtists: 1_892,
      distinctReleases: 4_760,
    },
    stats: {
      fromMillis: NOW - 30 * 24 * 60 * 60 * 1000,
      toMillis: NOW,
      timezone: "UTC",
      totals: {
        plays: 1_134,
        playedMillis: 80_640_000,
        distinctTracks: 420,
        distinctArtists: 180,
        distinctReleases: 240,
      },
      days: [
        { date: "2026-12-17", plays: 42, playedMillis: 3_024_000 },
        { date: "2026-12-18", plays: 51, playedMillis: 3_672_000 },
      ],
      topTracks: [
        {
          trackId: TRACK_ID,
          title: "Velvet Static",
          artistId: ARTIST_ID,
          artistName: "Sable Coast",
          releaseId: RELEASE_ID,
          releaseTitle: "Low Tide",
          durationMillis: 252_000,
          plays: 214,
          playedMillis: 900_480_000,
          artworkUrl: `/api/v1/artworks/track/${TRACK_ID}`,
        },
      ],
      topArtists: [
        {
          artistId: ARTIST_ID,
          name: "Sable Coast",
          plays: 1_284,
          playedMillis: 4_622_400_000,
          artworkUrl: `/api/v1/artworks/artist/${ARTIST_ID}`,
        },
      ],
      topReleases: [
        {
          releaseId: RELEASE_ID,
          title: "Low Tide",
          artistId: ARTIST_ID,
          artistName: "Sable Coast",
          plays: 164,
          playedMillis: 590_400_000,
          artworkUrl: `/api/v1/artworks/release/${RELEASE_ID}`,
        },
      ],
    },
    recentActivity: [
      {
        id: EVENT_ID,
        trackId: TRACK_ID,
        title: "Velvet Static",
        artistId: ARTIST_ID,
        artistName: "Sable Coast",
        releaseId: RELEASE_ID,
        releaseTitle: "Low Tide",
        occurredAtMillis: NOW - 2 * 60 * 60 * 1000,
        playedMillis: 252_000,
        durationMillis: 252_000,
        artworkUrl: `/api/v1/artworks/track/${TRACK_ID}`,
      },
    ],
    playlists: [
      {
        id: PLAYLIST_ID,
        title: "Late Night Drive",
        description: "Slow synths for the road.",
        kind: "static",
        entryCount: 24,
        updatedAtMillis: NOW - 24 * 60 * 60 * 1000,
        artworkUrl: null,
      },
    ],
  };
}

describe("public listener profile page", () => {
  it("renders the public profile without a session or protected request", async () => {
    vi.spyOn(Date, "now").mockReturnValue(NOW);
    const { calls, fetchMock } = mockApi(async (url) => {
      if (url.startsWith("/api/v1/public/profiles/")) return jsonResponse(profile());
      throw new Error(`unexpected ${url}`);
    });

    renderAt(`/user/${PROFILE_KEY}`);

    expect(
      await screen.findByRole("heading", { level: 1, name: "Maya Public" }),
    ).toBeInTheDocument();
    expect(screen.getByText("Warm synths and quiet B-sides.")).toBeInTheDocument();
    expect(screen.getAllByText("Sable Coast").length).toBeGreaterThan(0);
    expect(screen.getAllByText("Velvet Static").length).toBeGreaterThan(0);
    expect(screen.getByText("Late Night Drive")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: /maya@example\.test/ })).toHaveAttribute(
      "href",
      "mailto:maya@example.test",
    );
    expect(screen.getByRole("link", { name: /example\.test\/maya/ })).toHaveAttribute(
      "href",
      "https://example.test/maya",
    );
    expect(screen.getByText("2 h ago")).toBeInTheDocument();
    await waitFor(() => expect(document.title).toBe("Maya Public · Melodee"));

    const requested = fetchMock.mock.calls.map((call) => String(call[0]));
    expect(requested.some((url) => url.includes("/auth/capabilities"))).toBe(false);
    expect(requested.some((url) => url.includes("/auth/principal"))).toBe(false);
    expect(requested.some((url) => url.includes("/auth/refresh"))).toBe(false);
    expect(calls).toHaveLength(1);
    expect(calls[0]?.url).toContain(`/api/v1/public/profiles/${PROFILE_KEY}?timezone=`);
    expect(calls[0]?.init?.credentials).toBe("omit");
    expect(window.localStorage.length).toBe(0);
    expect(window.sessionStorage.length).toBe(0);
  });

  it("shows one unavailable state for a private or unknown profile", async () => {
    mockApi(async () => errorResponse(404, "not_found", "profile"));
    renderAt("/user/unknown-profile");

    expect(
      await screen.findByRole("heading", {
        level: 1,
        name: "This profile is not available",
      }),
    ).toBeInTheDocument();
    expect(screen.getByText(/may be private, turned off/i)).toBeInTheDocument();
    expect(screen.queryByText("Maya Public")).not.toBeInTheDocument();
    await waitFor(() => expect(document.title).toBe("Profile not available · Melodee"));
  });

  it("reports rate limiting without retrying automatically", async () => {
    const { calls } = mockApi(async () => errorResponse(429, "rate_limited"));
    renderAt("/user/someone");

    expect(
      await screen.findByRole("heading", { level: 1, name: "Too many requests" }),
    ).toBeInTheDocument();
    expect(calls).toHaveLength(1);
  });

  it("offers a manual retry after a transport failure", async () => {
    let attempt = 0;
    mockApi(async () => {
      attempt += 1;
      if (attempt === 1) throw new TypeError("network down");
      return jsonResponse(profile());
    });
    renderAt("/user/someone");

    expect(
      await screen.findByRole("heading", {
        level: 1,
        name: "This profile could not be loaded",
      }),
    ).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Try again" }));
    expect(
      await screen.findByRole("heading", { level: 1, name: "Maya Public" }),
    ).toBeInTheDocument();
  });

  it("copies the canonical profile-key URL from the share action", async () => {
    const writeText = vi.fn().mockResolvedValue(undefined);
    Object.defineProperty(navigator, "clipboard", {
      configurable: true,
      value: { writeText },
    });
    mockApi(async () => jsonResponse(profile()));
    renderAt("/user/maya%40example.test");

    await userEvent.click(await screen.findByRole("button", { name: /Share profile/ }));
    await waitFor(() =>
      expect(writeText).toHaveBeenCalledWith(
        `${window.location.origin}/user/${PROFILE_KEY}`,
      ),
    );
    expect(await screen.findByText("Link copied")).toBeInTheDocument();
  });
});
