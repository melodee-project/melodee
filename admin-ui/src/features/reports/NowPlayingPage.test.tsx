import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { screen } from "@testing-library/react";
import { renderWithProviders } from "../../test/render";
import { NowPlayingPage } from "./NowPlayingPage";
import type { NowPlayingItem, NowPlayingList } from "../../api/types";

const getAdminNowPlaying = vi.fn();

vi.mock("../../api/endpoints", () => ({
  getAdminNowPlaying: (...args: unknown[]) => getAdminNowPlaying(...args),
}));

const NOW = Date.UTC(2026, 11, 22, 18, 0, 0);

function item(overrides: Partial<NowPlayingItem>): NowPlayingItem {
  return {
    accountId: "11111111-1111-4111-8111-111111111111",
    accountDisplayName: "Listener",
    deviceId: "device-1",
    deviceLabel: "Phone",
    clientName: "MeloAmp",
    protocol: "native_api",
    trackId: "22222222-2222-4222-8222-222222222222",
    trackTitle: "Song",
    artistName: "Artist",
    releaseTitle: "Release",
    startedAtMillis: NOW - 60_000,
    lastSeenAtMillis: NOW,
    positionMillis: 30_000,
    durationMillis: 60_000,
    expectedEndAtMillis: NOW + 150_000,
    state: "playing",
    ...overrides,
  };
}

function nowPlaying(): NowPlayingList {
  return {
    generatedAtMillis: NOW,
    graceMillis: 120_000,
    items: [
      item({
        deviceId: "device-reached",
        trackTitle: "Reached Song",
        playedMs: 30_000,
        scrobbleThresholdReached: true,
      }),
      item({
        deviceId: "device-below",
        trackTitle: "Below Song",
        playedMs: 10_000,
        scrobbleThresholdReached: false,
      }),
      item({
        deviceId: "device-unknown-duration",
        trackTitle: "Unknown Duration Song",
        durationMillis: 0,
        playedMs: 5_000,
      }),
      item({
        deviceId: "device-inferred",
        trackTitle: "Inferred Song",
      }),
    ],
  };
}

beforeEach(() => {
  getAdminNowPlaying.mockResolvedValue(nowPlaying());
});

afterEach(() => {
  vi.clearAllMocks();
});

describe("Now Playing", () => {
  it("shows threshold status only when listened time and duration are known", async () => {
    renderWithProviders(<NowPlayingPage />, { route: "/reports/now-playing" });

    expect(
      await screen.findByRole("heading", { level: 1, name: "Now Playing" }),
    ).toBeInTheDocument();
    expect(
      await screen.findByRole("table", { name: "Now Playing sessions" }),
    ).toBeInTheDocument();
    expect(screen.getByText("Scrobble threshold reached")).toBeInTheDocument();
    expect(screen.getByText("Below scrobble threshold")).toBeInTheDocument();
    expect(screen.getByText("0:30 played")).toBeInTheDocument();
    expect(screen.getByText("0:10 played")).toBeInTheDocument();
    expect(screen.getByText("Threshold unavailable")).toBeInTheDocument();
    expect(screen.getByText("0:05 played")).toBeInTheDocument();
    expect(screen.getByText("Not reported")).toBeInTheDocument();
    expect(
      screen.getByText(/Completion or skip clears the live session/),
    ).toBeInTheDocument();
    expect(screen.getByText(/X-Melodee-Presence: explicit/)).toBeInTheDocument();
  });
});
