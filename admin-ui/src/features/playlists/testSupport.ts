import { vi } from "vitest";
import type {
  DynamicPlaylistDefinition,
  DynamicPlaylistPermissions,
  PlaylistEvaluationPage,
  PlaylistEvaluationItem,
} from "../../api/types";

export const PLAYLIST_ID = "11111111-1111-4111-8111-111111111111";
export const OTHER_PLAYLIST_ID = "22222222-2222-4222-8222-222222222222";
export const EVALUATION_ID = "33333333-3333-4333-8333-333333333333";
export const OWNER_ID = "44444444-4444-4444-8444-444444444444";
export const TRACK_ID = "55555555-5555-4555-8555-555555555555";

export const FULL_PERMISSIONS: DynamicPlaylistPermissions = {
  canEdit: true,
  canDelete: true,
  canActivate: true,
  canEvaluate: true,
  canPreviewDraft: true,
  canExportDefinition: true,
  canExportSnapshot: true,
  canCopy: true,
  canManageArtwork: true,
};

export function definition(
  overrides: Partial<DynamicPlaylistDefinition> = {},
): DynamicPlaylistDefinition {
  return {
    id: PLAYLIST_ID,
    ownerId: OWNER_ID,
    managementScope: "catalog",
    title: "Your Favorite Tracks",
    description: "Tracks you have favorited (starred).",
    kind: "dynamic",
    visibility: "private",
    isActive: false,
    mqlVersion: "mql/1",
    mqlQuery: "preference.favorite = true",
    resultPolicy: { order: "random", maxTracks: 100 },
    revision: 3,
    updatedAtMillis: Date.UTC(2026, 11, 5, 12),
    artworkUrl: null,
    permissions: { ...FULL_PERMISSIONS },
    ...overrides,
  };
}

export function evaluationItem(
  overrides: Partial<PlaylistEvaluationItem> = {},
): PlaylistEvaluationItem {
  return {
    occurrenceId: "66666666-6666-4666-8666-666666666666",
    ordinal: 1,
    trackId: TRACK_ID,
    title: "Tidal Forms",
    durationMillis: 245_000,
    available: true,
    ...overrides,
  };
}

export function evaluationPage(
  overrides: Partial<PlaylistEvaluationPage> = {},
): PlaylistEvaluationPage {
  return {
    evaluationId: EVALUATION_ID,
    sourcePlaylistId: PLAYLIST_ID,
    revision: 3,
    draftDigest: null,
    evaluatedAtMillis: Date.UTC(2026, 11, 5, 12),
    expiresAtMillis: Date.now() + 3_600_000,
    mode: "explicit",
    appliedPolicy: { order: "random", maxTracks: 100 },
    resultCount: 1,
    hasMoreMatches: false,
    knownDurationMillis: 245_000,
    unknownDurationCount: 0,
    items: [evaluationItem()],
    nextCursor: null,
    ...overrides,
  };
}

export type MockRoute = {
  match: (url: string, init?: RequestInit) => boolean;
  handle: (url: string, init?: RequestInit) => Response | Promise<Response>;
};

export function jsonResponse(body: unknown, status = 200): Response {
  return new Response(JSON.stringify(body), {
    status,
    headers: { "Content-Type": "application/json" },
  });
}

export function emptyResponse(status = 204): Response {
  return new Response(null, { status });
}

export function mockApi(routes: MockRoute[]) {
  const calls: { url: string; init?: RequestInit; body: unknown }[] = [];
  vi.stubGlobal(
    "fetch",
    vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
      const url = typeof input === "string" ? input : input.toString();
      let body: unknown = undefined;
      if (typeof init?.body === "string") {
        try {
          body = JSON.parse(init.body);
        } catch {
          body = init.body;
        }
      }
      calls.push({ url, init, body });
      const route = routes.find((candidate) => candidate.match(url, init));
      if (!route) throw new Error(`unexpected fetch: ${url}`);
      return route.handle(url, init);
    }),
  );
  return { calls };
}

export function headerValue(
  init: RequestInit | undefined,
  name: string,
): string | null {
  const headers = new Headers(init?.headers);
  return headers.get(name);
}
