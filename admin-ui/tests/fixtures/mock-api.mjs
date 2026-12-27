#!/usr/bin/env node
// Test-only deterministic administration API fixture.
//
// This server exists so component, browser and screenshot tests can exercise
// every route and state without production data. It is NOT a product server and
// is never included in the application bundle. It mirrors the pinned OpenAPI
// success shapes and response codes, including the documented deviations in
// design/evidence/implementation/contract-gaps.md where the UI accepts 200/204.
import { createServer } from "node:http";
import { readFile } from "node:fs/promises";
import { fileURLToPath } from "node:url";
import path from "node:path";
import * as data from "./data.mjs";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../..");
const port = Number(process.env.MOCK_API_PORT ?? 8080);
const host = process.env.MOCK_API_HOST ?? "127.0.0.1";
const csrf = "csrf-fixture-token";

const state = {
  jobs: data.jobs.map((job) => ({ ...job })),
  schedules: data.schedules.map((schedule) => ({ ...schedule })),
  volumes: data.volumes.map((volume) => ({ ...volume })),
  assets: data.assets.map((asset) => ({ ...asset })),
  accounts: data.accounts.map((account) => ({
    ...account,
    capabilities: [...account.capabilities],
  })),
  invitations: data.invitations.map((invitation) => ({
    ...invitation,
    capabilities: [...invitation.capabilities],
  })),
  reviews: data.reviews.map((review) => ({ ...review })),
  tokens: data.tokens.map((token) => ({ ...token })),
  compatibility: data.compatibility.map((credential) => ({ ...credential })),
  subscriptions: data.subscriptions.map((subscription) => ({ ...subscription })),
  inbox: data.notificationsInbox.map((item) => ({ ...item })),
  deliveries: data.deliveries.map((item) => ({ ...item })),
  controls: data.controls.map((control) => ({ ...control })),
  curationImports: new Map(),
};

const scaleArtistId = "9b571248-0000-4000-8000-000000000200";
const scaleReleases = Array.from({ length: 61 }, (_, index) => ({
  id: `69029b6c-0000-4000-8000-${String(index + 1).padStart(12, "0")}`,
  title: `Scale Release ${String(index + 1).padStart(2, "0")}`,
  kind: "real",
  classification: "studio",
  originalYear: 2024,
  revision: 1,
  hasPrimaryArtwork: index === 0,
  mainArtist: data.artists[0],
  createdAtMillis: 1_700_000_000_000 + index,
  updatedAtMillis: 1_700_000_100_000 + index,
}));

function parseCookies(header = "") {
  const result = {};
  for (const part of header.split(";")) {
    const [rawName, ...rest] = part.trim().split("=");
    if (!rawName) continue;
    result[rawName] = decodeURIComponent(rest.join("="));
  }
  return result;
}

function scenarioFor(request, url) {
  const cookies = parseCookies(request.headers.cookie);
  return url.searchParams.get("scenario") ?? cookies.mock_scenario ?? "ready";
}

function sessionFor(request) {
  const cookies = parseCookies(request.headers.cookie);
  return cookies.mock_session ?? "active";
}

function errorBody(code, message) {
  return { error: { code, message } };
}

function send(response, status, body, extraHeaders = {}) {
  const headers = { ...extraHeaders };
  headers["Set-Cookie"] = [
    `melodee_csrf=${csrf}; Path=/; SameSite=Strict`,
    `mock_session=${sessionFor({ headers: response.req?.headers ?? {} })}; Path=/; SameSite=Strict`,
  ];
  if (body === null || body === undefined) {
    response.writeHead(status, headers);
    response.end();
    return;
  }
  const text = typeof body === "string" ? body : JSON.stringify(body);
  headers["Content-Type"] =
    typeof body === "string" ? "text/plain; charset=utf-8" : "application/json";
  headers["Content-Length"] = Buffer.byteLength(text);
  response.writeHead(status, headers);
  response.end(text);
}

function pageOf(items, limit, cursor) {
  const size = Math.max(1, Math.min(100, Number(limit) || 25));
  const start = cursor
    ? Math.max(0, items.findIndex((item) => item.id === cursor) + 1)
    : 0;
  const slice = items.slice(start, start + size);
  const nextCursor =
    start + size < items.length ? slice[slice.length - 1]?.id : undefined;
  return nextCursor ? { items: slice, nextCursor } : { items: slice };
}

function compareValues(leftValue, rightValue, direction) {
  const factor = direction === "desc" ? -1 : 1;
  if (leftValue < rightValue) return -factor;
  if (leftValue > rightValue) return factor;
  return 0;
}

function sortArtists(items, sort, direction) {
  switch (sort) {
    case "artist":
      return [...items].sort((left, right) =>
        compareValues(left.name.toLowerCase(), right.name.toLowerCase(), direction),
      );
    case "created":
      return [...items].sort((left, right) =>
        compareValues(left.createdAtMillis, right.createdAtMillis, direction),
      );
    default:
      return items;
  }
}

function sortReleases(items, sort, direction) {
  switch (sort) {
    case "mainArtist":
      return [...items].sort((left, right) =>
        compareValues(
          left.mainArtist.name.toLowerCase(),
          right.mainArtist.name.toLowerCase(),
          direction,
        ),
      );
    case "release":
      return [...items].sort((left, right) =>
        compareValues(left.title.toLowerCase(), right.title.toLowerCase(), direction),
      );
    case "originalYear":
      return [...items].sort((left, right) =>
        compareValues(left.originalYear, right.originalYear, direction),
      );
    case "created":
      return [...items].sort((left, right) =>
        compareValues(left.createdAtMillis, right.createdAtMillis, direction),
      );
    case "updated":
      return [...items].sort((left, right) =>
        compareValues(left.updatedAtMillis, right.updatedAtMillis, direction),
      );
    default:
      return items;
  }
}

function safeMockRedirect(raw) {
  if (typeof raw !== "string") return "/admin/";
  try {
    const base = "https://melodee.test";
    const parsed = new URL(raw, base);
    if (parsed.origin !== base) return "/admin/";
    if (!parsed.pathname.startsWith("/") || parsed.pathname.startsWith("//")) {
      return "/admin/";
    }
    return `${parsed.pathname}${parsed.search}`;
  } catch {
    return "/admin/";
  }
}

function isAdminPath(pathname) {
  return pathname.startsWith("/api/v1/admin/");
}

// Effective administrative capabilities reported by GET /api/v1/auth/principal
// for each fixture scenario. The application derives navigation and route
// admission from this one response; it makes no administrative probe reads.
const ALL_CAPABILITIES = [
  "admin_jobs",
  "admin_catalog",
  "admin_storage",
  "admin_providers",
  "admin_reports",
  "admin_accounts",
];

const SCENARIO_CAPABILITIES = {
  ready: ALL_CAPABILITIES,
  partial: ["admin_catalog"],
  "reports-only": ["admin_reports"],
  "jobs-only": ["admin_jobs"],
  "providers-only": ["admin_providers"],
  "storage-only": ["admin_storage"],
  "accounts-only": ["admin_accounts"],
  denied: [],
  forbidden: [],
  ordinary: [],
};

// The capability the API actually enforces for an administrative read.
function adminPathCapability(pathname) {
  if (pathname.startsWith("/api/v1/admin/providers/")) return "admin_providers";
  if (pathname.startsWith("/api/v1/admin/storage/")) return "admin_storage";
  if (pathname.startsWith("/api/v1/admin/reports/")) return "admin_reports";
  if (pathname.startsWith("/api/v1/admin/accounts")) return "admin_accounts";
  if (pathname === "/api/v1/admin/auth/mail-diagnostics") return "admin_accounts";
  if (
    pathname === "/api/v1/admin/jobs" ||
    pathname.startsWith("/api/v1/admin/jobs/") ||
    pathname.startsWith("/api/v1/admin/job-controls") ||
    pathname.startsWith("/api/v1/admin/job-schedules") ||
    pathname.startsWith("/api/v1/admin/notifications") ||
    pathname === "/api/v1/admin/metrics"
  ) {
    return "admin_jobs";
  }
  return "admin_catalog";
}

function scenarioAllowsAdminPath(scenario, pathname) {
  const capabilities = SCENARIO_CAPABILITIES[scenario];
  if (!capabilities) return true;
  return capabilities.includes(adminPathCapability(pathname));
}

async function readJson(request) {
  const chunks = [];
  for await (const chunk of request) chunks.push(chunk);
  if (chunks.length === 0) return null;
  try {
    return JSON.parse(Buffer.concat(chunks).toString("utf8"));
  } catch {
    return undefined;
  }
}

function emptyReports() {
  return {
    catalog: {
      artists: 0,
      systemArtists: 0,
      releases: 0,
      tracks: 0,
      memberships: 0,
      playableTracks: 0,
      unknownDurationTracks: 0,
      tracksWithoutPreferredAsset: 0,
      totalDurationMs: 0,
      dictionaryVersion: 1,
      generatedAt: "2026-11-30T15:00:00Z",
    },
    missingReleaseArtwork: { items: [], count: 0 },
    missingArtistArtwork: { items: [], count: 0 },
    storage: {
      volumes: {},
      assetsByLifecycle: {},
      locationsByState: {},
      availableBytes: 0,
      retiredLocationBytes: 0,
      dictionaryVersion: 1,
      generatedAt: "2026-11-30T15:00:00Z",
    },
    providers: {
      snapshotsByStatus: {},
      snapshotsByProvider: {},
      cacheEntries: 0,
      negativeCacheEntries: 0,
      expiredCacheEntries: 0,
      budgetWindows: 0,
      circuits: 0,
      openCircuits: 0,
      dictionaryVersion: 1,
      generatedAt: "2026-11-30T15:00:00Z",
    },
    jobs: {
      byState: {},
      byKind: {},
      recentAttemptOutcomes: {},
      retrying: 0,
      failed: 0,
      cancelRequested: 0,
      dictionaryVersion: 1,
      generatedAt: "2026-11-30T15:00:00Z",
    },
    quality: {
      reviewByState: {},
      openReviewByReason: {},
      openReviews: 0,
      attemptOutcomes24h: {},
      effectOutcomes: {},
      assessmentCoverage: "missing",
      dictionaryVersion: 1,
      generatedAt: "2026-11-30T15:00:00Z",
    },
    ingestion: {
      fromDay: "2026-11-24",
      toDay: "2026-11-30",
      timezone: "UTC",
      dictionaryVersion: 1,
      coverage: "missing",
      days: [],
      totals: {},
    },
  };
}

const server = createServer(async (request, response) => {
  response.req = request;
  const url = new URL(
    request.url ?? "/",
    `http://${request.headers.host ?? "localhost"}`,
  );
  const pathname = url.pathname;
  const method = (request.method ?? "GET").toUpperCase();
  const scenario = scenarioFor(request, url);
  const session = sessionFor(request);
  const wantsJson = !pathname.endsWith("/events");

  // Scenario/session controls are test-only helpers, not product routes.
  if (pathname === "/__test/scenario") {
    const name = url.searchParams.get("name") ?? "ready";
    const redirect = safeMockRedirect(url.searchParams.get("redirect"));
    response.writeHead(302, {
      Location: redirect,
      "Set-Cookie": [
        `mock_scenario=${encodeURIComponent(name)}; Path=/; SameSite=Strict`,
        `melodee_csrf=${csrf}; Path=/; SameSite=Strict`,
      ],
    });
    response.end();
    return;
  }
  if (pathname === "/__test/session") {
    const value = url.searchParams.get("state") ?? "active";
    const redirect = safeMockRedirect(url.searchParams.get("redirect"));
    response.writeHead(302, {
      Location: redirect,
      "Set-Cookie": [
        `mock_session=${encodeURIComponent(value)}; Path=/; SameSite=Strict`,
        `melodee_csrf=${csrf}; Path=/; SameSite=Strict`,
      ],
    });
    response.end();
    return;
  }

  const publicPaths =
    pathname === "/healthz" ||
    pathname === "/readyz" ||
    pathname === "/api/v1/openapi.json" ||
    pathname === "/api/v1/auth/capabilities" ||
    pathname.startsWith("/api/v1/artworks/");

  if (scenario === "expired" && !publicPaths) {
    send(response, 401, errorBody("unauthenticated", "session expired"));
    return;
  }
  if (session === "anon" && !publicPaths) {
    send(response, 401, errorBody("unauthenticated", "authentication required"));
    return;
  }
  // A scenario with an explicit capability set models a real account: an
  // administrative read outside its granted capability is forbidden, exactly
  // as the API enforces it. `denied`/`ordinary` hold none, so every
  // administrative read fails closed.
  if (
    SCENARIO_CAPABILITIES[scenario] !== undefined &&
    isAdminPath(pathname) &&
    !scenarioAllowsAdminPath(scenario, pathname)
  ) {
    send(response, 403, errorBody("forbidden", "admin capability is required"));
    return;
  }
  // `page-error` keeps the boundary probes healthy and fails other
  // administrative reads so a page-level recoverable error can be exercised.
  if (scenario === "page-error" && isAdminPath(pathname)) {
    send(response, 500, errorBody("internal_error", "fixture failure"));
    return;
  }
  // `error` models a complete administrative outage: authorization probes also
  // fail, which must produce the standalone service-unavailable state.
  if (
    scenario === "error" &&
    (isAdminPath(pathname) || pathname === "/api/v1/auth/principal")
  ) {
    send(response, 500, errorBody("internal_error", "fixture failure"));
    return;
  }
  if (
    scenario === "reauth" &&
    method !== "GET" &&
    pathname.startsWith("/api/v1/admin/")
  ) {
    send(
      response,
      403,
      errorBody(
        "reauthentication_required",
        "a recent interactive authentication is required",
      ),
    );
    return;
  }
  if (scenario === "conflict" && method !== "GET" && pathname.startsWith("/api/v1/")) {
    send(response, 409, errorBody("revision_conflict", "the record changed"));
    return;
  }
  if (
    scenario === "validation" &&
    method !== "GET" &&
    pathname.startsWith("/api/v1/admin/")
  ) {
    send(
      response,
      422,
      errorBody("invalid_request", "the submitted values are not valid"),
    );
    return;
  }
  if (
    scenario === "rate" &&
    method === "GET" &&
    pathname.startsWith("/api/v1/admin/")
  ) {
    const headers = { "Retry-After": "30" };
    response.writeHead(429, {
      ...headers,
      "Content-Type": "application/json",
      "Set-Cookie": `melodee_csrf=${csrf}; Path=/; SameSite=Strict`,
    });
    response.end(JSON.stringify(errorBody("rate_limited", "too many requests")));
    return;
  }
  if (method !== "GET" && !pathname.startsWith("/__test/")) {
    if (request.headers["x-csrf-token"] !== csrf) {
      send(response, 403, errorBody("csrf_failed", "CSRF token missing or invalid"));
      return;
    }
  }

  let body;
  if (method === "POST" || method === "PUT" || method === "PATCH") {
    if (
      pathname.includes("/artworks/") &&
      !pathname.endsWith("/fetch") &&
      !pathname.includes("/prune")
    ) {
      const chunks = [];
      for await (const chunk of request) chunks.push(chunk);
      body = Buffer.concat(chunks);
    } else {
      body = await readJson(request);
      if (body === undefined) {
        send(
          response,
          400,
          errorBody("invalid_json", "request body is not valid JSON"),
        );
        return;
      }
    }
  }

  const respond = (status, payload) => send(response, status, payload);
  const notFound = () => respond(404, errorBody("not_found", "not found"));
  const empty = scenario === "empty";

  try {
    // ------------------------------------------------------------------ meta
    if (method === "GET" && pathname === "/healthz") {
      respond(200, {
        status: "ok",
        service: "melodee-api",
        version: "1.0.1",
        startedAtMillis: Date.now() - 86_400_000,
      });
      return;
    }
    if (method === "GET" && pathname === "/readyz") {
      respond(200, {
        status: "ready",
        checks: { database: "ok", storage: "ok" },
      });
      return;
    }
    if (method === "GET" && pathname === "/api/v1/openapi.json") {
      const text = await readFile(
        path.join(root, "contracts/openapi/v1/openapi.json"),
        "utf8",
      );
      respond(200, text);
      return;
    }
    if (method === "GET" && pathname === "/api/v1/auth/capabilities") {
      respond(200, {
        magicLink: { enabled: true },
        recovery: { enabled: true },
        passkey: {
          enabled: true,
          rpId: "localhost",
          origin: "http://localhost",
          protectedStorageWritable: true,
        },
        google: { enabled: false },
        browserSessions: true,
        bootstrap: "complete",
      });
      return;
    }
    if (method === "GET" && pathname === "/api/v1/auth/principal") {
      const capabilities = SCENARIO_CAPABILITIES[scenario] ?? ALL_CAPABILITIES;
      respond(200, {
        accountId: data.accounts[0].id,
        displayName: data.accounts[0].displayName,
        status: scenario === "disabled-account" ? "disabled" : "active",
        capabilities: [...capabilities],
        automationScopes: scenario === "automation" ? ["reporting.read"] : null,
        authenticatedAtMillis: Date.UTC(2026, 10, 30, 12),
      });
      return;
    }
    if (method === "POST" && pathname === "/api/v1/auth/refresh") {
      respond(204, null);
      return;
    }
    if (method === "POST" && pathname === "/api/v1/auth/logout") {
      if (scenario === "expired") {
        respond(401, errorBody("unauthenticated", "session expired"));
      } else {
        response.writeHead(204, {
          "Set-Cookie": [
            `melodee_csrf=${csrf}; Path=/; SameSite=Strict`,
            "mock_session=anon; Path=/; SameSite=Strict",
          ],
        });
        response.end();
      }
      return;
    }
    if (method === "GET" && pathname === "/api/v1/capabilities") {
      respond(200, {
        apiVersion: "1.0.1",
        serverVersion: "1.0.1",
        authentication: ["bearer", "cookie"],
        maxPageSize: 100,
        maxArtworkBytes: 52_428_800,
        rangeStreaming: true,
        streamValidator: "strong",
        playPolicyRevision: 1,
        playMinimumPlayedMs: 30000,
        playMinimumFractionBasisPoints: 5000,
      });
      return;
    }
    if (method === "GET" && pathname === "/api/v1/genres") {
      respond(200, {
        registryVersion: 1,
        items: [
          { id: data.ids.tracks[0], id3Index: 0, name: "Ambient", extension: false },
          { id: data.ids.tracks[1], id3Index: 1, name: "Classical", extension: false },
          { id: data.ids.tracks[2], id3Index: 2, name: "Electronic", extension: false },
          { id: data.ids.tracks[3], id3Index: 3, name: "Folk", extension: false },
          { id: data.ids.tracks[4], id3Index: 4, name: "Jazz", extension: false },
          { id: data.ids.tracks[5], id3Index: 5, name: "Rock", extension: false },
          { id: data.ids.tracks[6], id3Index: 6, name: "Soul", extension: false },
          { id: data.ids.tracks[7], id3Index: 7, name: "Soundtrack", extension: false },
        ],
      });
      return;
    }
    if (method === "GET" && pathname === "/api/v1/admin/metrics") {
      respond(
        200,
        '# HELP melodee_jobs_total Jobs by state\n# TYPE melodee_jobs_total gauge\nmelodee_jobs_total{state="queued"} 3\nmelodee_jobs_total{state="running"} 2\n',
      );
      return;
    }

    // --------------------------------------------------------------- catalog
    if (method === "GET" && pathname === "/api/v1/search") {
      const q = (url.searchParams.get("q") ?? "").trim().toLowerCase();
      const limit = Number(url.searchParams.get("limit") ?? 20);
      const matches = (value) => value.toLowerCase().includes(q);
      const matchingArtists = empty
        ? []
        : data.artists.filter((artist) => q && matches(artist.name));
      const matchingReleases = empty
        ? []
        : data.releases.filter((release) => q && matches(release.title));
      const matchingTracks = empty
        ? []
        : data.tracks.filter((track) => q && matches(track.title));
      respond(200, {
        artists: matchingArtists.slice(0, limit),
        releases: matchingReleases.slice(0, limit),
        tracks: matchingTracks.slice(0, limit),
        nextCursors: {},
        counts: {
          artists: matchingArtists.length,
          releases: matchingReleases.length,
          tracks: matchingTracks.length,
        },
      });
      return;
    }
    if (method === "GET" && pathname === "/api/v1/tracks") {
      respond(
        200,
        empty
          ? { items: [] }
          : pageOf(
              data.tracks,
              url.searchParams.get("limit"),
              url.searchParams.get("cursor"),
            ),
      );
      return;
    }
    if (method === "GET" && /^\/api\/v1\/tracks\/[^/]+$/.test(pathname)) {
      const trackId = pathname.split("/")[4];
      const detail = data.trackDetails[trackId];
      if (!detail) notFound();
      else respond(200, detail);
      return;
    }
    if (method === "GET" && pathname === "/api/v1/admin/editing/vocabulary") {
      respond(200, {
        artistKinds: [
          "person",
          "group",
          "ensemble",
          "orchestra",
          "choir",
          "organization",
          "system",
        ],
        releaseClassifications: [
          "studio",
          "live",
          "compilation",
          "soundtrack",
          "original_cast",
          "classical",
          "spoken_word",
          "other",
        ],
        creditRoles: [
          "primary_artist",
          "featured_artist",
          "composer",
          "lyricist",
          "arranger",
          "conductor",
          "orchestra",
          "ensemble",
          "soloist",
          "narrator",
          "producer",
          "remixer",
          "other",
        ],
      });
      return;
    }
    if (method === "GET" && /^\/api\/v1\/admin\/tracks\/[^/]+\/tags$/.test(pathname)) {
      const trackId = pathname.split("/")[5];
      const detail = data.trackDetails[trackId];
      if (!detail) notFound();
      else
        respond(200, {
          revision: detail.revision,
          asset: detail.preferredAsset,
          tags: {
            title: detail.title,
            sortTitle: detail.sortTitle ?? null,
            artist: null,
            albumArtist: null,
            album: null,
            year: null,
            trackNumber: null,
            discNumber: null,
            genre: detail.genres?.[0] ?? null,
            composer: null,
            comment: detail.comment ?? null,
            bpm: detail.bpm ?? null,
          },
        });
      return;
    }
    if (
      method === "POST" &&
      /^\/api\/v1\/admin\/tracks\/[^/]+\/tags\/write$/.test(pathname)
    ) {
      const trackId = pathname.split("/")[5];
      const detail = data.trackDetails[trackId];
      if (!detail) notFound();
      else
        respond(200, {
          status: "written",
          revision: detail.revision,
          previousAssetId: detail.preferredAsset?.id ?? data.ids.assets[0],
          assetId: detail.preferredAsset?.id ?? data.ids.assets[0],
          tags: {
            title: detail.title,
            sortTitle: null,
            artist: null,
            albumArtist: null,
            album: null,
            year: null,
            trackNumber: null,
            discNumber: null,
            genre: detail.genres?.[0] ?? null,
            composer: null,
            comment: null,
            bpm: null,
          },
        });
      return;
    }
    if (method === "GET" && pathname === "/api/v1/artists") {
      const artists = sortArtists(
        data.artists,
        url.searchParams.get("sort"),
        url.searchParams.get("direction"),
      );
      respond(
        200,
        empty
          ? { items: [] }
          : pageOf(
              artists,
              url.searchParams.get("limit"),
              url.searchParams.get("cursor"),
            ),
      );
      return;
    }
    if (method === "GET" && /^\/api\/v1\/artists\/[^/]+$/.test(pathname)) {
      const id = pathname.split("/")[4];
      const artist = data.artists.find((item) => item.id === id);
      if (!artist) notFound();
      else {
        const artistReleases =
          scenario === "scale" && artist.id === scaleArtistId
            ? scaleReleases
            : data.releases.filter((release) => release.mainArtist.id === artist.id);
        const filtered =
          url.searchParams.get("artwork") === "missing"
            ? artistReleases.filter((release) => release.hasPrimaryArtwork === false)
            : artistReleases;
        const page = pageOf(
          filtered,
          url.searchParams.get("limit"),
          url.searchParams.get("cursor"),
        );
        respond(200, {
          ...artist,
          sortName: artist.name,
          revision: 1,
          aliases: [],
          releases: page,
          releaseCount: artistReleases.length,
          trackCreditCount: 0,
        });
      }
      return;
    }
    if (
      method === "GET" &&
      /^\/api\/v1\/artists\/[^/]+\/listener-state$/.test(pathname)
    ) {
      respond(200, { favorite: true, rating: null, disliked: false, pinned: false });
      return;
    }
    if (
      method === "GET" &&
      /^\/api\/v1\/releases\/[^/]+\/listener-state$/.test(pathname)
    ) {
      respond(200, { favorite: false, rating: null, disliked: false, pinned: false });
      return;
    }
    if (method === "GET" && pathname === "/api/v1/releases") {
      const releases = sortReleases(
        data.releases,
        url.searchParams.get("sort"),
        url.searchParams.get("direction"),
      );
      respond(
        200,
        empty
          ? { items: [] }
          : pageOf(
              releases,
              url.searchParams.get("limit"),
              url.searchParams.get("cursor"),
            ),
      );
      return;
    }
    if (method === "GET" && /^\/api\/v1\/releases\/[^/]+$/.test(pathname)) {
      const releaseId = pathname.split("/")[4];
      const detail = data.releaseDetails[releaseId];
      if (!detail) notFound();
      else respond(200, detail);
      return;
    }
    if (method === "GET" && /^\/api\/v1\/artworks\/[^/]+\/[^/]+$/.test(pathname)) {
      // Stable owner artwork: the real API answers with the current cover or its
      // built-in placeholder, never a 404 for a valid owner.
      const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="100" height="100"><rect width="100" height="100" fill="#334155"/><circle cx="50" cy="42" r="16" fill="#94a3b8"/><rect x="20" y="68" width="60" height="10" rx="5" fill="#94a3b8"/></svg>`;
      response.writeHead(200, {
        "Content-Type": "image/svg+xml",
        "Content-Length": Buffer.byteLength(svg),
      });
      response.end(svg);
      return;
    }
    if (
      method === "GET" &&
      /^\/api\/v1\/artworks\/[^/]+\/[^/]+\/[^/]+$/.test(pathname)
    ) {
      const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="100" height="100"><rect width="100" height="100" fill="#4338ca"/><circle cx="50" cy="50" r="22" fill="#c0b7ff"/></svg>`;
      response.writeHead(200, {
        "Content-Type": "image/svg+xml",
        "Content-Length": Buffer.byteLength(svg),
      });
      response.end(svg);
      return;
    }

    // ------------------------------------------------------------------ jobs
    if (method === "GET" && pathname === "/api/v1/admin/jobs") {
      let items = [...state.jobs];
      const filters = ["state", "kind"];
      for (const filter of filters) {
        const value = url.searchParams.get(filter);
        if (value) items = items.filter((job) => job[filter] === value);
      }
      const active = url.searchParams.get("active");
      if (active === "true")
        items = items.filter(
          (job) => job.state === "queued" || job.state === "running",
        );
      respond(
        200,
        empty
          ? { items: [] }
          : pageOf(
              items,
              url.searchParams.get("limit"),
              url.searchParams.get("cursor"),
            ),
      );
      return;
    }
    if (method === "GET" && /^\/api\/v1\/admin\/jobs\/[^/]+\/events$/.test(pathname)) {
      const jobId = pathname.split("/")[5];
      const snapshot = data.jobSnapshots[jobId];
      if (!snapshot) {
        respond(404, errorBody("not_found", "job not found"));
        return;
      }
      response.writeHead(200, {
        "Content-Type": "text/event-stream",
        "Cache-Control": "no-store",
        Connection: "keep-alive",
      });
      const emit = () => {
        if (!response.writableEnded) {
          response.write(`event: progress\ndata: ${JSON.stringify(snapshot)}\n\n`);
        }
      };
      emit();
      if (url.searchParams.get("once") === "true") {
        response.end();
      } else {
        const timer = setInterval(emit, 3000);
        request.on("close", () => clearInterval(timer));
      }
      return;
    }
    if (method === "GET" && /^\/api\/v1\/admin\/jobs\/[^/]+$/.test(pathname)) {
      const jobId = pathname.split("/")[5];
      const snapshot = data.jobSnapshots[jobId];
      if (!snapshot) notFound();
      else respond(200, snapshot);
      return;
    }
    if (
      method === "POST" &&
      /^\/api\/v1\/admin\/jobs\/[^/]+\/(cancel|retry)$/.test(pathname)
    ) {
      const [, , , , , jobId, action] = pathname.split("/");
      const job = state.jobs.find((item) => item.id === jobId);
      if (!job) {
        notFound();
        return;
      }
      if (action === "cancel") {
        job.state = "cancelled";
        job.cancelEligible = false;
        if (data.jobSnapshots[jobId]) {
          data.jobSnapshots[jobId].state = "cancelled";
          data.jobSnapshots[jobId].cancelRequested = false;
        }
      } else {
        job.state = "queued";
        job.attempts += 1;
        job.retryEligible = false;
        if (data.jobSnapshots[jobId]) {
          data.jobSnapshots[jobId].state = "queued";
          data.jobSnapshots[jobId].cancelRequested = false;
        }
      }
      respond(200, {
        id: job.id,
        kind: job.kind,
        state: job.state,
        cancelRequested: false,
        stage: job.stage ?? undefined,
        percent: job.percent ?? undefined,
        bytesProcessed: job.processedBytes ?? undefined,
      });
      return;
    }
    if (method === "POST" && pathname === "/api/v1/admin/jobs/ingest") {
      respond(202, { jobId: data.ids.jobs[0], state: "queued" });
      return;
    }
    if (method === "POST" && pathname === "/api/v1/admin/jobs/normalize") {
      respond(202, { jobId: data.ids.jobs[1], state: "queued" });
      return;
    }
    if (method === "GET" && pathname === "/api/v1/admin/job-controls") {
      respond(200, empty ? [] : state.controls);
      return;
    }
    if (method === "PUT" && /^\/api\/v1\/admin\/job-controls\/[^/]+$/.test(pathname)) {
      const kind = decodeURIComponent(pathname.split("/")[5]);
      const control = state.controls.find((item) => item.kind === kind);
      if (!control) {
        notFound();
        return;
      }
      Object.assign(control, body, {
        revision: control.revision + 1,
        expectedRevision: undefined,
      });
      respond(200, { revision: control.revision });
      return;
    }
    if (method === "GET" && pathname === "/api/v1/admin/job-schedules") {
      respond(200, empty ? [] : state.schedules);
      return;
    }
    if (method === "POST" && pathname === "/api/v1/admin/job-schedules") {
      const schedule = {
        id: data.ids.schedules[0],
        kind: body.kind,
        intervalMs: body.intervalMs,
        nextRunAtMs: body.nextRunAtMillis,
        enabled: true,
        overlapPolicy: body.overlapPolicy ?? "coalesce",
        revision: 1,
        hasPayload: Boolean(body.payload),
      };
      state.schedules.push(schedule);
      respond(201, schedule);
      return;
    }
    if (method === "POST" && pathname === "/api/v1/admin/job-schedules/run-due") {
      respond(200, { enqueued: empty ? 0 : 2 });
      return;
    }
    if (method === "PUT" && /^\/api\/v1\/admin\/job-schedules\/[^/]+$/.test(pathname)) {
      const id = pathname.split("/")[5];
      const schedule = state.schedules.find((item) => item.id === id);
      if (!schedule) {
        notFound();
        return;
      }
      schedule.enabled = Boolean(body.enabled);
      schedule.revision += 1;
      respond(200, { revision: schedule.revision });
      return;
    }
    if (
      method === "DELETE" &&
      /^\/api\/v1\/admin\/job-schedules\/[^/]+$/.test(pathname)
    ) {
      const id = pathname.split("/")[5];
      const schedule = state.schedules.find((item) => item.id === id);
      if (!schedule) notFound();
      else {
        // Retirement is a soft stop in the API: keep the schedule and its
        // history, disable further execution.
        schedule.enabled = false;
        schedule.revision += 1;
        respond(204, null);
      }
      return;
    }

    // --------------------------------------------------------------- system
    if (method === "GET" && pathname === "/api/v1/admin/configuration") {
      return respond(200, data.configurationReport);
    }
    if (method === "GET" && pathname === "/api/v1/admin/doctor") {
      return respond(200, data.doctorReport);
    }

    // --------------------------------------------------------------- artist merge
    if (
      method === "POST" &&
      /^\/api\/v1\/admin\/artists\/[^/]+\/merge\/preview$/.test(pathname)
    ) {
      return respond(200, data.artistMergePreview);
    }
    if (
      method === "POST" &&
      /^\/api\/v1\/admin\/artists\/[^/]+\/merge$/.test(pathname)
    ) {
      return respond(200, data.artistMergeReport);
    }
    if (method === "GET" && pathname === "/api/v1/admin/artist-merges") {
      return respond(200, { items: data.artistMergeHistory });
    }
    if (method === "GET" && /^\/api\/v1\/admin\/artist-merges\/[^/]+$/.test(pathname)) {
      return respond(200, data.artistMergeReport);
    }

    // --------------------------------------------------------------- reviews
    if (method === "GET" && pathname === "/api/v1/admin/reviews") {
      const open = state.reviews.filter((review) => review.state === "open");
      const counts = new Map();
      for (const review of open) {
        counts.set(review.reasonCode, (counts.get(review.reasonCode) ?? 0) + 1);
      }
      const reasonCounts = [...counts.entries()]
        .map(([reasonCode, count]) => ({ reasonCode, count }))
        .sort(
          (left, right) =>
            right.count - left.count || left.reasonCode.localeCompare(right.reasonCode),
        );
      respond(
        200,
        empty
          ? { items: [], reasonCounts: [], openTotal: 0 }
          : {
              ...pageOf(
                state.reviews,
                url.searchParams.get("limit"),
                url.searchParams.get("cursor"),
              ),
              reasonCounts,
              openTotal: open.length,
            },
      );
      return;
    }
    if (method === "POST" && pathname === "/api/v1/admin/reviews/bulk-delete") {
      let queueItemsRemoved = 0;
      let tracksDeleted = 0;
      for (const id of body.reviewIds ?? []) {
        const review = state.reviews.find((item) => item.id === id);
        if (!review || review.state !== "open") continue;
        review.state = "rejected";
        queueItemsRemoved += 1;
        if (review.trackId) tracksDeleted += 1;
      }
      respond(200, {
        queueItemsRemoved,
        tracksDeleted,
        releasesMarkedIncomplete: [],
      });
      return;
    }
    if (method === "GET" && /^\/api\/v1\/admin\/reviews\/[^/]+$/.test(pathname)) {
      const reviewId = pathname.split("/")[5];
      const detail = data.reviewDetails[reviewId];
      if (!detail) notFound();
      else respond(200, detail);
      return;
    }
    if (
      method === "POST" &&
      /^\/api\/v1\/admin\/reviews\/[^/]+\/resolve$/.test(pathname)
    ) {
      const reviewId = pathname.split("/")[5];
      const review = state.reviews.find((item) => item.id === reviewId);
      if (!review) {
        notFound();
        return;
      }
      review.state = body.state;
      respond(204, null);
      return;
    }

    if (method === "GET" && pathname === "/api/v1/admin/artwork-providers") {
      respond(200, {
        providers: [
          {
            id: "cover_art_archive",
            mode: "automatic",
            credentialConfigured: false,
            ready: true,
            reason: "ready",
          },
          {
            id: "fanart",
            mode: "disabled",
            credentialConfigured: false,
            ready: false,
            reason: "disabled",
          },
          {
            id: "brave",
            mode: "review_required",
            credentialConfigured: false,
            ready: false,
            reason: "credential not configured",
          },
        ],
        dailyRequests: 1000,
        braveDailyRequests: 0,
        nightlyOwners: 1000,
        nightlyMinute: 180,
        nightlyMaxMinutes: 120,
        maxCandidates: 3,
      });
      return;
    }

    // ---------------------------------------------------------- artwork summary
    if (
      method === "GET" &&
      /^\/api\/v1\/admin\/artists\/[^/]+\/artwork-summary$/.test(pathname)
    ) {
      const artistId = pathname.split("/")[5];
      const releases =
        scenario === "scale" && artistId === scaleArtistId
          ? scaleReleases
          : data.releases.filter((release) => release.mainArtist?.id === artistId);
      response.statusCode = 200;
      respond(200, {
        releaseCount: empty ? 0 : releases.length,
        missingCount: empty
          ? 0
          : releases.filter((release) => release.hasPrimaryArtwork === false).length,
        manualCount: 0,
        lockedCount: 0,
        artistPortraitMissing: !empty,
        artistPortraitLocked: false,
      });
      return;
    }

    // ----------------------------------------------------------- locks/merge
    if (method === "GET" && /^\/api\/v1\/admin\/tracks\/[^/]+\/locks$/.test(pathname)) {
      respond(200, {
        fields: empty ? [] : data.locks.trackFields,
        assetLocked: data.locks.trackAssetLocked,
      });
      return;
    }
    if (
      method === "GET" &&
      /^\/api\/v1\/admin\/releases\/[^/]+\/locks$/.test(pathname)
    ) {
      respond(200, empty ? [] : data.locks.release);
      return;
    }
    if (
      method === "GET" &&
      /^\/api\/v1\/admin\/artists\/[^/]+\/locks$/.test(pathname)
    ) {
      respond(200, empty ? [] : data.locks.artist);
      return;
    }
    if (
      method === "PUT" &&
      /^\/api\/v1\/admin\/tracks\/[^/]+\/locks\/[^/]+$/.test(pathname)
    ) {
      respond(204, null);
      return;
    }
    if (
      method === "DELETE" &&
      /^\/api\/v1\/admin\/tracks\/[^/]+\/locks\/[^/]+$/.test(pathname)
    ) {
      respond(204, null);
      return;
    }
    if (
      method === "PUT" &&
      /^\/api\/v1\/admin\/tracks\/[^/]+\/asset-lock$/.test(pathname)
    ) {
      respond(204, null);
      return;
    }
    if (
      method === "DELETE" &&
      /^\/api\/v1\/admin\/tracks\/[^/]+\/asset-lock$/.test(pathname)
    ) {
      respond(204, null);
      return;
    }
    if (
      method === "PUT" &&
      /^\/api\/v1\/admin\/releases\/[^/]+\/locks\/[^/]+$/.test(pathname)
    ) {
      respond(204, null);
      return;
    }
    if (
      method === "DELETE" &&
      /^\/api\/v1\/admin\/releases\/[^/]+\/locks\/[^/]+$/.test(pathname)
    ) {
      respond(204, null);
      return;
    }
    if (
      method === "PUT" &&
      /^\/api\/v1\/admin\/artists\/[^/]+\/locks\/[^/]+$/.test(pathname)
    ) {
      respond(204, null);
      return;
    }
    if (
      method === "DELETE" &&
      /^\/api\/v1\/admin\/artists\/[^/]+\/locks\/[^/]+$/.test(pathname)
    ) {
      respond(204, null);
      return;
    }
    if (
      method === "GET" &&
      /^\/api\/v1\/admin\/artists\/[^/]+\/aliases$/.test(pathname)
    ) {
      respond(200, { items: [] });
      return;
    }
    if (
      method === "POST" &&
      /^\/api\/v1\/admin\/artists\/[^/]+\/aliases$/.test(pathname)
    ) {
      respond(201, null);
      return;
    }
    if (
      method === "PATCH" &&
      /^\/api\/v1\/admin\/artists\/[^/]+\/aliases\/[^/]+$/.test(pathname)
    ) {
      const aliasId = pathname.split("/")[7];
      respond(200, { id: aliasId, name: body.name, scope: body.scope });
      return;
    }
    if (
      method === "DELETE" &&
      /^\/api\/v1\/admin\/artists\/[^/]+\/aliases\/[^/]+$/.test(pathname)
    ) {
      respond(204, null);
      return;
    }
    if (method === "POST" && pathname === "/api/v1/admin/match-decisions") {
      respond(201, { id: data.ids.reviews[0], decision: body.decision });
      return;
    }
    if (
      method === "POST" &&
      /^\/api\/v1\/admin\/tracks\/[^/]+\/preferred$/.test(pathname)
    ) {
      respond(204, null);
      return;
    }
    if (
      method === "PUT" &&
      /^\/api\/v1\/admin\/tracks\/[^/]+\/genres$/.test(pathname)
    ) {
      respond(200, body.genres);
      return;
    }
    if (
      method === "POST" &&
      /^\/api\/v1\/admin\/tracks\/[^/]+\/merge$/.test(pathname)
    ) {
      const source = pathname.split("/")[5];
      respond(200, {
        mergeId: data.ids.merge,
        from: source,
        to: body.targetTrackId,
        memberships: 3,
        assets: 2,
        credits: 1,
        favorites: 4,
        events: 10,
      });
      return;
    }
    if (
      method === "POST" &&
      /^\/api\/v1\/admin\/merges\/[^/]+\/split$/.test(pathname)
    ) {
      respond(204, null);
      return;
    }
    if (
      method === "PUT" &&
      /^\/api\/v1\/admin\/releases\/[^/]+\/classification$/.test(pathname)
    ) {
      respond(200, { revision: (Number(body.expectedRevision) || 0) + 1 });
      return;
    }
    if (
      method === "GET" &&
      /^\/api\/v1\/admin\/tracks\/[^/]+\/quality$/.test(pathname)
    ) {
      respond(200, data.qualityAssessment);
      return;
    }
    if (method === "POST" && pathname === "/api/v1/admin/quality/reassess") {
      respond(200, { scanned: 12, reassessed: 10, failed: 0 });
      return;
    }
    if (method === "GET" && pathname === "/api/v1/admin/quality/calibration") {
      respond(200, data.calibration);
      return;
    }
    if (method === "GET" && pathname === "/api/v1/admin/corrections/export") {
      respond(200, data.correctionDocument);
      return;
    }
    if (method === "POST" && pathname === "/api/v1/admin/corrections/import") {
      respond(200, {
        ...data.importReport,
        dryRun: url.searchParams.get("dryRun") !== "false",
      });
      return;
    }

    // -------------------------------------------------------------- artworks
    if (method === "GET" && pathname === "/api/v1/admin/artworks") {
      respond(200, { items: empty ? [] : [], nextCursor: null });
      return;
    }
    if (method === "POST" && pathname === "/api/v1/admin/artworks/prune") {
      respond(200, {
        keepRevisions: Number(body.keepRevisions ?? 2),
        removed: 0,
        filesRemoved: 0,
      });
      return;
    }
    if (method === "POST" && pathname === "/api/v1/admin/artworks/prune-cache") {
      const maxBytes = Number(body.maxBytes ?? 0);
      respond(200, {
        maxBytes,
        beforeBytes: 8192,
        afterBytes: Math.min(8192, maxBytes),
        removedVariants: 0,
        filesRemoved: 0,
      });
      return;
    }
    if (
      method === "POST" &&
      /^\/api\/v1\/admin\/artworks\/[^/]+\/[^/]+\/fetch$/.test(pathname)
    ) {
      respond(201, data.artwork);
      return;
    }
    if (
      method === "POST" &&
      /^\/api\/v1\/admin\/artworks\/[^/]+\/[^/]+$/.test(pathname)
    ) {
      respond(201, data.artwork);
      return;
    }

    // --------------------------------------------------------------- storage
    if (method === "GET" && pathname === "/api/v1/admin/storage/volumes") {
      respond(200, empty ? [] : state.volumes);
      return;
    }
    if (
      method === "PUT" &&
      /^\/api\/v1\/admin\/storage\/volumes\/[^/]+$/.test(pathname)
    ) {
      const id = pathname.split("/")[6];
      const volume = state.volumes.find((item) => item.id === id);
      if (!volume) {
        notFound();
        return;
      }
      volume.status = body.status;
      volume.priority = body.priority;
      if (body.minFreeBytes !== undefined) volume.minFreeBytes = body.minFreeBytes;
      volume.ownerEpoch += 1;
      respond(200, volume);
      return;
    }
    if (
      method === "GET" &&
      /^\/api\/v1\/admin\/storage\/assets\/[^/]+$/.test(pathname)
    ) {
      const id = pathname.split("/")[6];
      const asset = state.assets.find((item) => item.id === id);
      if (!asset) notFound();
      else respond(200, asset);
      return;
    }
    if (method === "GET" && pathname === "/api/v1/admin/storage/assets") {
      let items = [...state.assets];
      const availability = url.searchParams.get("availability");
      if (availability) {
        items = items.filter((asset) =>
          availability === "available"
            ? asset.available
            : availability === "quarantined"
              ? asset.quarantined
              : !asset.available && !asset.quarantined,
        );
      }
      if (url.searchParams.get("preferred") === "true")
        items = items.filter((asset) => asset.preferred);
      if (url.searchParams.get("quarantined") === "true")
        items = items.filter((asset) => asset.quarantined);
      if (url.searchParams.get("locked") === "true")
        items = items.filter((asset) => asset.locked);
      if (url.searchParams.get("volume"))
        items = items.filter(
          (asset) => asset.storageVolumeId === url.searchParams.get("volume"),
        );
      respond(
        200,
        empty
          ? { items: [] }
          : pageOf(
              items,
              url.searchParams.get("limit"),
              url.searchParams.get("cursor"),
            ),
      );
      return;
    }
    if (method === "GET" && pathname === "/api/v1/admin/storage/inbound") {
      respond(200, empty ? [] : data.inbound);
      return;
    }
    if (
      method === "POST" &&
      /^\/api\/v1\/admin\/storage\/assets\/[^/]+\/move-jobs$/.test(pathname)
    ) {
      respond(202, { jobId: data.ids.jobs[2], state: "queued" });
      return;
    }
    if (
      method === "POST" &&
      /^\/api\/v1\/admin\/storage\/assets\/[^/]+\/move$/.test(pathname)
    ) {
      respond(200, {
        generation: 2,
        relativePath: "artist/track-moved.flac",
        oldReclaimed: true,
      });
      return;
    }
    if (
      method === "POST" &&
      /^\/api\/v1\/admin\/storage\/assets\/[^/]+\/quarantine$/.test(pathname)
    ) {
      const id = pathname.split("/")[6];
      const asset = state.assets.find((item) => item.id === id);
      if (asset) {
        asset.quarantined = true;
        asset.lifecycleState = "quarantined";
        asset.available = false;
      }
      respond(204, null);
      return;
    }
    if (
      method === "POST" &&
      /^\/api\/v1\/admin\/storage\/assets\/[^/]+\/release-quarantine$/.test(pathname)
    ) {
      const id = pathname.split("/")[6];
      const asset = state.assets.find((item) => item.id === id);
      if (asset) {
        asset.quarantined = false;
        asset.lifecycleState = "available";
        asset.available = true;
      }
      respond(204, null);
      return;
    }

    // -------------------------------------------------------------- curations
    if (method === "GET" && pathname === "/api/v1/admin/curations") {
      respond(200, empty ? [] : [data.curationDetail]);
      return;
    }
    if (
      method === "GET" &&
      /^\/api\/v1\/admin\/curations\/[^/]+\/entries$/.test(pathname)
    ) {
      const rankLte = Number(url.searchParams.get("rankLte") ?? 0);
      const search = (url.searchParams.get("q") ?? "").toLowerCase();
      const tier = url.searchParams.get("tier");
      const preference = url.searchParams.get("preference");
      const sort = url.searchParams.get("sort") ?? "rank";
      const tab = url.searchParams.get("tab") ?? "all";
      let items = data.curationEntryPage.entries.filter(
        (entry) =>
          (!rankLte || (entry.rank != null && entry.rank <= rankLte)) &&
          (!tier || entry.tier === tier) &&
          (!preference || entry.preference === preference) &&
          (!search ||
            entry.artist.toLowerCase().includes(search) ||
            entry.release.toLowerCase().includes(search)),
      );
      const counts = {
        all: items.length,
        inLibrary: items.filter((entry) => entry.status === "in_library").length,
        missing: items.filter((entry) => entry.status === "missing").length,
        wanted: items.filter((entry) => entry.preference === "wanted").length,
      };
      if (tab === "wanted") {
        items = items.filter((entry) => entry.preference === "wanted");
      } else if (tab !== "all") {
        items = items.filter((entry) => entry.status === tab);
      }
      items.sort((left, right) => {
        if (sort === "score") {
          return Number(right.scoreMicros) - Number(left.scoreMicros);
        }
        if (sort === "title") return left.release.localeCompare(right.release);
        if (sort === "position") return left.position - right.position;
        return (left.rank ?? 0) - (right.rank ?? 0);
      });
      respond(200, {
        ...data.curationEntryPage,
        total: items.length,
        counts,
        entries: items,
      });
      return;
    }
    if (
      method === "GET" &&
      /^\/api\/v1\/admin\/curations\/[^/]+\/editions$/.test(pathname)
    ) {
      respond(200, []);
      return;
    }
    if (method === "GET" && /^\/api\/v1\/admin\/curations\/[^/]+$/.test(pathname)) {
      respond(200, data.curationDetail);
      return;
    }
    if (method === "GET" && pathname === "/api/v1/admin/curation-sources") {
      respond(200, empty ? [] : [data.curationSource]);
      return;
    }
    if (method === "POST" && pathname === "/api/v1/admin/curation-imports") {
      const text = typeof body?.text === "string" ? body.text.trim() : "";
      if (body?.inputKind === "paste" && text === "invalid") {
        respond(
          400,
          errorBody(
            "invalid_import",
            "unsupported import: no Curation table or list rows were found",
          ),
        );
        return;
      }
      const id = "d65ee48c-0000-4000-8000-000000001401";
      const metadata = {
        sourceKey: body?.metadata?.sourceKey ?? "local",
        sourceName: body?.metadata?.sourceName ?? "Local import",
        curationKey: body?.metadata?.curationKey ?? "imported-curation",
        editionKey: body?.metadata?.editionKey ?? "initial",
        title: body?.metadata?.title ?? "Imported Curation",
        classification: body?.metadata?.classification ?? "editorial",
        ordering: body?.metadata?.ordering ?? "ranked",
        scoringSuggested: Boolean(body?.metadata?.scoringSuggested ?? true),
        tags: Array.isArray(body?.metadata?.tags) ? body.metadata.tags : [],
        exclusions: Array.isArray(body?.metadata?.exclusions)
          ? body.metadata.exclusions
          : [],
      };
      const hasBadYear = text.includes("2002-2003");
      const detail = {
        id,
        revision: 1,
        status: "staged",
        metadata,
        rows: [
          {
            lineNumber: 2,
            sourcePosition: 1,
            sourceRank: 1,
            rawRankLabel: null,
            tier: null,
            printedArtist: "Dream Theater",
            printedRelease: "Scenes from a Memory",
            printedYear: 1999,
            rawExcerpt: "1 | Dream Theater | Scenes from a Memory | 1999",
            pageLocator: null,
            mbReleaseGroupId: null,
            mbReleaseId: null,
            mbArtistId: null,
            diagnostic: null,
            excludedReason: null,
            note: null,
            targets: [],
            included: true,
          },
          hasBadYear
            ? {
                lineNumber: 3,
                sourcePosition: 2,
                sourceRank: 55,
                rawRankLabel: null,
                tier: null,
                printedArtist: "Opeth",
                printedRelease: "Deliverance & Damnation",
                printedYear: null,
                rawExcerpt: "55 | Opeth | Deliverance & Damnation | 2002-2003",
                pageLocator: null,
                mbReleaseGroupId: null,
                mbReleaseId: null,
                mbArtistId: null,
                diagnostic: "year '2002-2003' is not a valid integer",
                excludedReason: null,
                note: null,
                targets: [],
                included: true,
              }
            : {
                lineNumber: 3,
                sourcePosition: 2,
                sourceRank: 2,
                rawRankLabel: null,
                tier: null,
                printedArtist: "Opeth",
                printedRelease: "Blackwater Park",
                printedYear: 2001,
                rawExcerpt: "2 | Opeth | Blackwater Park | 2001",
                pageLocator: null,
                mbReleaseGroupId: null,
                mbReleaseId: null,
                mbArtistId: null,
                diagnostic: null,
                excludedReason: null,
                note: null,
                targets: [],
                included: true,
              },
        ],
        diagnostics: hasBadYear
          ? [
              {
                code: "invalid_year",
                line: 3,
                field: "year",
                message: "year '2002-2003' is not a valid integer",
              },
            ]
          : [],
        curationId: null,
        errorCode: null,
      };
      state.curationImports.set(id, detail);
      respond(200, { id, revision: 1, status: "staged", jobId: null });
      return;
    }
    if (
      method === "GET" &&
      /^\/api\/v1\/admin\/curation-imports\/[^/]+$/.test(pathname)
    ) {
      const id = pathname.split("/")[5];
      const detail = state.curationImports.get(id);
      if (!detail) notFound();
      else respond(200, detail);
      return;
    }
    if (
      method === "POST" &&
      /^\/api\/v1\/admin\/curation-imports\/[^/]+\/apply$/.test(pathname)
    ) {
      const id = pathname.split("/")[5];
      const detail = state.curationImports.get(id);
      if (!detail) {
        notFound();
        return;
      }
      if (detail.diagnostics.length > 0) {
        respond(
          422,
          errorBody(
            "invalid_input",
            "the reviewed draft still has document diagnostics",
          ),
        );
        return;
      }
      detail.status = "published";
      detail.revision += 1;
      detail.curationId = data.curationDetail.id;
      respond(200, {
        curationId: data.curationDetail.id,
        editionId: data.curationDetail.id,
        revision: detail.revision,
        unchanged: false,
      });
      return;
    }
    if (
      method === "POST" &&
      /^\/api\/v1\/admin\/curation-imports\/[^/]+\/cancel$/.test(pathname)
    ) {
      const id = pathname.split("/")[5];
      const detail = state.curationImports.get(id);
      if (!detail) {
        notFound();
        return;
      }
      detail.status = "cancelled";
      detail.revision += 1;
      respond(200, detail);
      return;
    }
    if (method === "GET" && pathname === "/api/v1/admin/curation-policies") {
      respond(200, data.curationPolicy);
      return;
    }
    if (
      method === "GET" &&
      /^\/api\/v1\/admin\/curation-references\/[^/]+$/.test(pathname)
    ) {
      respond(200, data.curationReference);
      return;
    }
    if (method === "GET" && pathname === "/api/v1/admin/reports/curation-missing") {
      respond(200, data.curationMissingReport);
      return;
    }
    if (method === "GET" && pathname === "/api/v1/admin/reports/acclaim") {
      respond(200, data.curationAcclaimReport);
      return;
    }
    if (method === "GET" && pathname === "/api/v1/admin/reports/curations/overview") {
      respond(200, data.curationOverview);
      return;
    }
    if (method === "GET" && pathname === "/api/v1/admin/reports/curations/views") {
      respond(200, []);
      return;
    }
    if (
      method === "GET" &&
      [
        "completion",
        "appearances",
        "missing-artists",
        "by-artist",
        "decade-genre",
        "overlap",
        "sources",
      ].some((suffix) => pathname === `/api/v1/admin/reports/curations/${suffix}`)
    ) {
      respond(200, []);
      return;
    }
    if (method === "GET" && pathname === "/api/v1/admin/reports/curations/progress") {
      respond(200, { items: [], events: [] });
      return;
    }

    // --------------------------------------------------------------- reports
    if (method === "GET" && pathname.startsWith("/api/v1/admin/reports/")) {
      const reports = empty ? emptyReports() : null;
      if (pathname === "/api/v1/admin/reports/catalog")
        return respond(200, reports?.catalog ?? data.reportCatalog);
      if (pathname === "/api/v1/admin/reports/releases/missing-artwork")
        return respond(
          200,
          reports?.missingReleaseArtwork ?? data.reportMissingReleaseArtwork,
        );
      if (pathname === "/api/v1/admin/reports/artists/missing-artwork")
        return respond(
          200,
          reports?.missingArtistArtwork ?? data.reportMissingArtistArtwork,
        );
      if (pathname === "/api/v1/admin/reports/storage")
        return respond(200, reports?.storage ?? data.reportStorage);
      if (pathname === "/api/v1/admin/reports/providers")
        return respond(200, reports?.providers ?? data.reportProviders);
      if (pathname === "/api/v1/admin/reports/jobs")
        return respond(200, reports?.jobs ?? data.reportJobs);
      if (pathname === "/api/v1/admin/reports/quality")
        return respond(200, reports?.quality ?? data.reportQuality);
      if (pathname === "/api/v1/admin/reports/ingestion")
        return respond(200, reports?.ingestion ?? data.reportIngestion);
      if (pathname === "/api/v1/admin/reports/snapshots") {
        return respond(200, empty ? [] : data.snapshots);
      }
      if (/^\/api\/v1\/admin\/reports\/snapshots\/[^/]+$/.test(pathname)) {
        return respond(200, data.snapshotPayload);
      }
    }
    if (method === "POST" && pathname === "/api/v1/admin/reports/snapshots") {
      respond(201, { id: data.ids.snapshots[0] });
      return;
    }

    // --------------------------------------------------------------- account
    if (method === "GET" && pathname === "/api/v1/admin/auth/mail-diagnostics") {
      respond(200, data.mailDiagnostics);
      return;
    }
    if (method === "GET" && pathname === "/api/v1/admin/accounts/invitations") {
      respond(200, empty ? { items: [] } : pageOf(state.invitations));
      return;
    }
    if (method === "POST" && pathname === "/api/v1/admin/accounts/invitations") {
      const created = {
        id: "6d0f0af0-0000-4000-8000-000000001010",
        accountId: "8ac1c2c0-0000-4000-8000-000000001011",
        displayName: body.displayName,
        accountStatus: "active",
        capabilities: body.capabilities ?? [],
        invitedBy: "Library administrator",
        createdAtMillis: Date.now(),
        expiresAtMillis: Date.now() + (body.expiresInHours ?? 168) * 3_600_000,
        status: "pending",
        signInReady: false,
        enrollmentToken: "fixture-one-time-enrollment-token",
        enrollmentPath: "/auth/invite?token=fixture-one-time-enrollment-token",
      };
      state.invitations.unshift(created);
      respond(201, created);
      return;
    }
    if (
      method === "DELETE" &&
      /^\/api\/v1\/admin\/accounts\/invitations\/[^/]+$/.test(pathname)
    ) {
      const id = pathname.split("/")[6];
      const invitation = state.invitations.find((item) => item.id === id);
      if (!invitation) notFound();
      else {
        invitation.status = "cancelled";
        respond(204, null);
      }
      return;
    }
    if (
      method === "POST" &&
      /^\/api\/v1\/admin\/accounts\/[^/]+\/invitations$/.test(pathname)
    ) {
      const accountId = pathname.split("/")[5];
      const account = state.accounts.find((item) => item.id === accountId);
      if (!account) {
        notFound();
        return;
      }
      if (account.status !== "active") {
        respond(409, errorBody("account_not_active", "the account is not active"));
        return;
      }
      if (account.verifiedContacts > 0 || account.passkeys > 0) {
        respond(
          409,
          errorBody(
            "sign_in_path_exists",
            "the account already has a verified contact, passkey or linked identity",
          ),
        );
        return;
      }
      const created = {
        id: "6d0f0af0-0000-4000-8000-000000001020",
        accountId: account.id,
        displayName: account.displayName,
        accountStatus: account.status,
        capabilities: [...account.capabilities],
        invitedBy: "Library administrator",
        createdAtMillis: Date.now(),
        expiresAtMillis: Date.now() + (body.expiresInHours ?? 168) * 3_600_000,
        status: "pending",
        signInReady: false,
        enrollmentToken: "fixture-reissued-enrollment-token",
        enrollmentPath: "/auth/invite?token=fixture-reissued-enrollment-token",
      };
      state.invitations.unshift(created);
      respond(201, created);
      return;
    }
    if (method === "GET" && pathname === "/api/v1/admin/accounts") {
      const q = (url.searchParams.get("q") ?? "").toLowerCase();
      let items = state.accounts;
      if (q)
        items = items.filter((account) =>
          account.displayName.toLowerCase().includes(q),
        );
      respond(
        200,
        empty
          ? { items: [] }
          : pageOf(
              items,
              url.searchParams.get("limit"),
              url.searchParams.get("cursor"),
            ),
      );
      return;
    }
    if (method === "GET" && /^\/api\/v1\/admin\/accounts\/[^/]+$/.test(pathname)) {
      const id = pathname.split("/")[5];
      const account = state.accounts.find((item) => item.id === id);
      if (!account) notFound();
      else respond(200, account);
      return;
    }
    if (
      method === "GET" &&
      /^\/api\/v1\/admin\/accounts\/[^/]+\/avatar$/.test(pathname)
    ) {
      // Deliberately sized like a full-resolution phone photo (1024×1024) so a
      // layout regression that stops constraining the header image is visible to
      // the browser suite instead of only on a real installation.
      const id = pathname.split("/")[5];
      const account = state.accounts.find((item) => item.id === id);
      if (!account) {
        notFound();
        return;
      }
      const svg =
        '<svg xmlns="http://www.w3.org/2000/svg" width="1024" height="1024">' +
        '<rect width="1024" height="1024" fill="#1d4ed8"/>' +
        '<circle cx="512" cy="420" r="200" fill="#dbeafe"/>' +
        '<rect x="212" y="700" width="600" height="260" rx="130" fill="#dbeafe"/>' +
        "</svg>";
      response.writeHead(200, {
        "Content-Type": "image/svg+xml",
        "Content-Length": Buffer.byteLength(svg),
        "Cache-Control": "no-store",
      });
      response.end(svg);
      return;
    }
    if (
      method === "PUT" &&
      /^\/api\/v1\/admin\/accounts\/[^/]+\/status$/.test(pathname)
    ) {
      const id = pathname.split("/")[5];
      const account = state.accounts.find((item) => item.id === id);
      if (!account) notFound();
      else {
        account.status = body.status;
        respond(200, account);
      }
      return;
    }
    if (
      method === "PUT" &&
      /^\/api\/v1\/admin\/accounts\/[^/]+\/capabilities\/[^/]+$/.test(pathname)
    ) {
      const id = pathname.split("/")[5];
      const capability = pathname.split("/")[7];
      const account = state.accounts.find((item) => item.id === id);
      if (!account) notFound();
      else {
        if (!account.capabilities.includes(capability))
          account.capabilities.push(capability);
        respond(204, null);
      }
      return;
    }
    if (
      method === "DELETE" &&
      /^\/api\/v1\/admin\/accounts\/[^/]+\/capabilities\/[^/]+$/.test(pathname)
    ) {
      const id = pathname.split("/")[5];
      const capability = pathname.split("/")[7];
      const account = state.accounts.find((item) => item.id === id);
      if (!account) notFound();
      else {
        account.capabilities = account.capabilities.filter(
          (item) => item !== capability,
        );
        respond(204, null);
      }
      return;
    }
    if (
      method === "DELETE" &&
      /^\/api\/v1\/admin\/accounts\/[^/]+\/sessions$/.test(pathname)
    ) {
      respond(200, { revoked: 2 });
      return;
    }
    if (method === "GET" && pathname === "/api/v1/auth/sessions") {
      respond(200, empty ? [] : data.sessions);
      return;
    }
    if (method === "DELETE" && pathname === "/api/v1/auth/sessions") {
      respond(200, { revoked: 2 });
      return;
    }
    if (method === "DELETE" && /^\/api\/v1\/auth\/sessions\/[^/]+$/.test(pathname)) {
      respond(204, null);
      return;
    }

    // ----------------------------------------------------------- credentials
    if (method === "GET" && pathname === "/api/v1/auth/automation-tokens") {
      respond(200, empty ? [] : state.tokens);
      return;
    }
    if (method === "POST" && pathname === "/api/v1/auth/automation-tokens") {
      respond(201, {
        id: data.ids.tokens[0],
        token: "melodee_automation_fixture_one_time_secret",
        scopes: body.scopes,
        expiresAtMillis: body.expiresAtMillis,
      });
      return;
    }
    if (
      method === "DELETE" &&
      /^\/api\/v1\/auth\/automation-tokens\/[^/]+$/.test(pathname)
    ) {
      const id = pathname.split("/")[5];
      const token = state.tokens.find((item) => item.id === id);
      if (token) token.revoked = true;
      respond(204, null);
      return;
    }
    if (method === "GET" && pathname === "/api/v1/auth/compatibility-credentials") {
      const protocol = url.searchParams.get("protocol");
      const items = state.compatibility.filter(
        (item) => !protocol || item.protocol === protocol,
      );
      respond(200, { items: empty ? [] : items });
      return;
    }
    if (method === "POST" && pathname === "/api/v1/auth/compatibility-credentials") {
      respond(201, {
        id: data.ids.compat[0],
        protocol: body.protocol,
        label: body.label,
        username: "melodee_fixture",
        secret: "fixture_compat_one_time_secret",
        createdAtMillis: Date.UTC(2026, 10, 30, 15),
      });
      return;
    }
    if (
      method === "DELETE" &&
      /^\/api\/v1\/auth\/compatibility-credentials\/[^/]+$/.test(pathname)
    ) {
      respond(204, null);
      return;
    }
    if (method === "GET" && pathname === "/api/v1/admin/providers/circuits") {
      respond(200, empty ? [] : data.circuits);
      return;
    }
    if (
      method === "DELETE" &&
      /^\/api\/v1\/admin\/providers\/circuits\/[^/]+$/.test(pathname)
    ) {
      respond(204, null);
      return;
    }

    // ----------------------------------------------------------- notifications
    if (method === "GET" && pathname === "/api/v1/admin/notifications") {
      const limit = Number(url.searchParams.get("limit") ?? 25);
      respond(200, empty ? [] : state.deliveries.slice(0, limit));
      return;
    }
    if (method === "POST" && pathname === "/api/v1/admin/notifications/test") {
      respond(202, { queued: true });
      return;
    }
    if (method === "GET" && pathname === "/api/v1/auth/notification-subscriptions") {
      respond(200, { items: empty ? [] : state.subscriptions });
      return;
    }
    if (method === "PUT" && pathname === "/api/v1/auth/notification-subscriptions") {
      state.subscriptions = body.items;
      respond(200, { items: state.subscriptions });
      return;
    }
    if (method === "GET" && pathname === "/api/v1/notifications") {
      const unreadOnly = url.searchParams.get("unreadOnly") === "true";
      const items = state.inbox.filter(
        (item) => !unreadOnly || item.readAtMillis === null,
      );
      respond(200, { items: empty ? [] : items });
      return;
    }
    if (method === "PUT" && pathname === "/api/v1/notifications/read-all") {
      const updated = state.inbox.filter((item) => item.readAtMillis === null).length;
      state.inbox = state.inbox.map((item) => ({
        ...item,
        readAtMillis: item.readAtMillis ?? Date.now(),
      }));
      respond(200, { updated });
      return;
    }
    if (method === "PUT" && /^\/api\/v1\/notifications\/[^/]+\/read$/.test(pathname)) {
      const id = pathname.split("/")[4];
      const item = state.inbox.find((notification) => notification.id === id);
      if (item) item.readAtMillis = Date.now();
      respond(204, null);
      return;
    }

    // ----------------------------------------------------------------- legacy
    if (method === "GET" && pathname === "/api/v1/admin/legacy/track-fields") {
      respond(200, data.legacyInventory);
      return;
    }
    if (method === "POST" && pathname === "/api/v1/admin/legacy/preview") {
      respond(200, data.legacyPreview);
      return;
    }
    if (method === "POST" && pathname === "/api/v1/admin/legacy/reconcile") {
      respond(200, data.reconcileReport);
      return;
    }

    if (wantsJson) notFound();
  } catch (error) {
    console.error("mock-api error", error);
    if (!response.headersSent) {
      send(response, 500, errorBody("fixture_error", "fixture handler failed"));
    } else {
      response.end();
    }
  }
});

server.listen(port, host, () => {
  console.log(`mock-api: listening on http://${host}:${port} (test fixture only)`);
});

for (const signal of ["SIGINT", "SIGTERM"]) {
  process.on(signal, () => {
    server.close(() => process.exit(0));
  });
}
