import { afterEach, describe, expect, it, vi } from "vitest";
import { Route, Routes } from "react-router";
import { screen } from "@testing-library/react";
import { renderWithProviders } from "../../test/render";
import { expectNoUnexpectedDiagnostics } from "../../test/diagnostics";
import { ProfilePage } from "./ProfilePage";

const ACCOUNT_ID = "11111111-1111-4111-8111-111111111111";
const TRACK_ID = "22222222-2222-4222-8222-222222222222";
const SESSION_ID = "33333333-3333-4333-8333-333333333333";

function profile(isSelf: boolean) {
  const now = Date.now();
  return {
    generatedAtMillis: now,
    account: {
      id: ACCOUNT_ID,
      displayName: "Api Tester",
      status: "active",
      createdAtMillis: now - 86_400_000,
      capabilities: ["admin_accounts"],
      verifiedContacts: 1,
      passkeys: 1,
      activeSessions: 1,
      avatarRevision: null,
      isSelf,
    },
    counts: {
      favoriteTracks: 1,
      favoriteArtists: 0,
      favoriteReleases: 0,
      dislikedTracks: 1,
      dislikedArtists: 0,
      dislikedReleases: 0,
      ratedTracks: 1,
      ratedArtists: 0,
      ratedReleases: 0,
      pinnedTracks: 0,
      pinnedArtists: 0,
      pinnedReleases: 0,
      qualifiedPlays: 2,
      playedMillis: 70_000,
      distinctTracks: 1,
      distinctArtists: 1,
      distinctReleases: 1,
    },
    stats: {
      fromMillis: now - 30 * 86_400_000,
      toMillis: now,
      timezone: "UTC",
      totals: {
        plays: 2,
        playedMillis: 70_000,
        distinctTracks: 1,
        distinctArtists: 1,
        distinctReleases: 1,
      },
      days: [{ date: "2026-12-09", plays: 2, playedMillis: 70_000 }],
      topTracks: [
        { trackId: TRACK_ID, title: "Api Song 1", plays: 2, playedMillis: 70_000 },
      ],
      topArtists: [],
      topReleases: [],
    },
    recentActivity: [
      {
        id: "44444444-4444-4444-8444-444444444444",
        trackId: TRACK_ID,
        title: "Api Song 1",
        occurredAtMillis: now,
        playedMillis: 35_000,
        source: "native_api",
      },
    ],
    devices: {
      sessions: [
        {
          id: SESSION_ID,
          familyId: "55555555-5555-4555-8555-555555555555",
          method: "test",
          issuedAtMillis: now,
          rotateAtMillis: now + 900_000,
          absoluteExpiryMillis: now + 86_400_000,
          accessValid: true,
          current: isSelf,
        },
      ],
      compatibilityCredentials: [],
    },
    nowPlaying: [],
  };
}

function jsonResponse(body: unknown, status = 200): Response {
  return new Response(JSON.stringify(body), {
    status,
    headers: { "content-type": "application/json" },
  });
}

function mockProfileFetch(body: unknown, status = 200) {
  const calls: string[] = [];
  vi.stubGlobal(
    "fetch",
    vi.fn(async (input: RequestInfo | URL) => {
      const url = typeof input === "string" ? input : input.toString();
      calls.push(url);
      return jsonResponse(body, status);
    }),
  );
  return { calls };
}

afterEach(() => {
  vi.unstubAllGlobals();
});

describe("account profile", () => {
  it("renders the self profile with counts, activity and devices", async () => {
    const { calls } = mockProfileFetch(profile(true));
    renderWithProviders(
      <Routes>
        <Route path="/settings/profile" element={<ProfilePage />} />
      </Routes>,
      { route: "/settings/profile" },
    );

    expect(await screen.findByText("Api Tester")).toBeInTheDocument();
    expect(screen.getByText(/This is your profile/i)).toBeInTheDocument();
    expect(screen.getAllByText("Api Song 1").length).toBeGreaterThan(0);
    expect(screen.getAllByText("1:10").length).toBeGreaterThan(0);
    expect(screen.getByText("This session")).toBeInTheDocument();
    expect(calls.some((url) => url.startsWith("/api/v1/profile"))).toBe(true);
    expectNoUnexpectedDiagnostics();
  });

  it("renders the administrator view for another account", async () => {
    const { calls } = mockProfileFetch(profile(false));
    renderWithProviders(
      <Routes>
        <Route path="/access/accounts/:accountId/profile" element={<ProfilePage />} />
      </Routes>,
      { route: `/access/accounts/${ACCOUNT_ID}/profile` },
    );

    expect(await screen.findByText("Api Tester")).toBeInTheDocument();
    expect(
      screen.getByText(/Administrator view of another account/i),
    ).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Account lifecycle" })).toBeInTheDocument();
    expect(
      calls.some((url) =>
        url.startsWith(`/api/v1/admin/accounts/${ACCOUNT_ID}/profile`),
      ),
    ).toBe(true);
    expectNoUnexpectedDiagnostics();
  });

  it("shows the capability boundary when the administrator view is forbidden", async () => {
    mockProfileFetch(
      {
        error: {
          code: "forbidden",
          message: "admin_accounts capability is required",
        },
      },
      403,
    );
    renderWithProviders(
      <Routes>
        <Route path="/access/accounts/:accountId/profile" element={<ProfilePage />} />
      </Routes>,
      { route: `/access/accounts/${ACCOUNT_ID}/profile` },
    );

    expect(await screen.findByText(/Access restricted/i)).toBeInTheDocument();
    expect(screen.getByText("admin_accounts")).toBeInTheDocument();
    expectNoUnexpectedDiagnostics();
  });
});
