import { afterEach, describe, expect, it, vi } from "vitest";
import { fireEvent, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { renderWithProviders } from "../../test/render";
import { mockApi, jsonResponse, type MockRoute } from "../playlists/testSupport";
import type {
  ImportApplyResponse,
  ImportPlan,
  ImportPlanDetail,
  ImportPreviewResponse,
  ImportStats,
} from "../../api/types";
import { UserStateImportPage } from "./UserStateImportPage";

vi.mock("../capabilities/CapabilitiesProvider", () => ({
  useCapabilities: () => ({
    probing: false,
    checkedAt: Date.now(),
    state: {},
    check: () => "granted",
    markGranted: () => undefined,
    markDenied: () => undefined,
    refresh: () => undefined,
  }),
}));

const PLAN_ID = "99999999-9999-4999-8999-999999999999";
const ACCOUNT_ID = "88888888-8888-4888-8888-888888888888";

function plan(overrides: Partial<ImportPlan> = {}): ImportPlan {
  return {
    id: PLAN_ID,
    targetAccountId: ACCOUNT_ID,
    createdBy: "77777777-7777-4777-8777-777777777777",
    sourceNamespace: "legacy-csharp",
    sourceInstance: "117f5d65cb956ca2",
    schemaVersion: "melodee-user-state/1",
    contentDigest: "a".repeat(64),
    status: "preview",
    itemCount: 2,
    appliedCount: 0,
    conflictCount: 0,
    unresolvedCount: 0,
    cursorOrdinal: 0,
    planRevision: 1,
    createdAtMillis: Date.UTC(2026, 11, 5, 12),
    appliedAtMillis: null,
    ...overrides,
  };
}

function stats(overrides: Partial<ImportStats> = {}): ImportStats {
  return {
    total: 2,
    added: 0,
    alreadyExisted: 0,
    conflicts: 0,
    pending: 2,
    unresolved: 0,
    missingTracks: 0,
    missingArtists: 0,
    missingReleases: 0,
    foundPercent: 100,
    completedPercent: 0,
    ...overrides,
  };
}

function preview(
  overrides: Partial<ImportPreviewResponse> = {},
): ImportPreviewResponse {
  return {
    plan: plan(),
    replayed: false,
    stats: stats(),
    conflicts: [],
    unresolved: [],
    ...overrides,
  };
}

function detail(overrides: Partial<ImportPlanDetail> = {}): ImportPlanDetail {
  return {
    plan: plan({ status: "applied", appliedCount: 2, appliedAtMillis: Date.now() }),
    stats: stats({ added: 2, pending: 0, completedPercent: 100 }),
    items: [],
    ...overrides,
  };
}

function documentText(): string {
  return JSON.stringify({
    schema: "melodee-user-state/1",
    source: {
      namespace: "legacy-csharp",
      instance: "117f5d65cb956ca2",
      exportedAtMillis: 1_700_000_000_000,
    },
    favorites: [
      {
        track: {
          legacyRef: "legacy-1",
          title: "Isolation",
          artist: "Coldplay",
          durationMs: 254_380,
        },
      },
    ],
    ratings: [{ track: { legacyRef: "legacy-1" }, rating: 5 }],
  });
}

function routes(): MockRoute[] {
  return [
    {
      match: (url) => url.includes("/api/v1/admin/accounts"),
      handle: () =>
        jsonResponse({
          items: [
            {
              id: ACCOUNT_ID,
              displayName: "angie",
              status: "active",
              createdAtMillis: 1,
              activeSessions: 0,
              verifiedContacts: 0,
              passkeys: 0,
              capabilities: [],
            },
          ],
          nextCursor: null,
        }),
    },
    {
      match: (url) => url.includes("/api/v1/user-state/import/preview"),
      handle: () => jsonResponse(preview(), 201),
    },
    {
      match: (url) => url.endsWith("/apply"),
      handle: (_url, init) => {
        const body = JSON.parse(String(init?.body ?? "{}")) as {
          planRevision: number;
        };
        const first = body.planRevision === 1;
        const response: ImportApplyResponse = {
          status: first ? "preview" : "applied",
          appliedNow: 1,
          remaining: first ? 1 : 0,
          planRevision: body.planRevision + 1,
          appliedTotal: first ? 1 : 2,
        };
        return jsonResponse(response);
      },
    },
    {
      match: (url) =>
        url.endsWith("/api/v1/user-state/imports") ||
        url.includes("/api/v1/user-state/imports?"),
      handle: () => jsonResponse({ items: [] }),
    },
    {
      match: (url) => url.includes(`/api/v1/user-state/imports/${PLAN_ID}`),
      handle: () => jsonResponse(detail()),
    },
  ];
}

afterEach(() => {
  vi.unstubAllGlobals();
});

describe("legacy user-state import", () => {
  it("previews and applies a portable document in bounded batches", async () => {
    const { calls } = mockApi(routes());
    renderWithProviders(<UserStateImportPage />);
    await screen.findByRole("option", { name: /angie/ });

    fireEvent.change(screen.getByLabelText(/Or paste UTF-8 JSON/), {
      target: { value: documentText() },
    });
    expect(screen.getByText("Favorites").nextSibling).toHaveTextContent("1");

    await userEvent.selectOptions(screen.getByLabelText("Native account"), ACCOUNT_ID);
    await userEvent.click(screen.getByRole("button", { name: "Preview plan" }));

    expect(await screen.findByText(PLAN_ID)).toBeInTheDocument();
    expect(screen.getByText("preview")).toBeInTheDocument();
    expect(screen.getByText("Import statistics")).toBeInTheDocument();
    expect(screen.getByText("Missing Tracks")).toBeInTheDocument();

    await userEvent.click(screen.getByRole("button", { name: "Apply plan" }));
    await waitFor(() =>
      expect(screen.getByText("applied", { selector: ".status" })).toBeInTheDocument(),
    );
    expect(screen.getByText("Applied").nextSibling).toHaveTextContent("2");

    const applyCalls = calls.filter((call) => call.url.endsWith("/apply"));
    expect(applyCalls).toHaveLength(2);
    expect(applyCalls[0]?.body).toMatchObject({ planRevision: 1 });
    expect(applyCalls[1]?.body).toMatchObject({ planRevision: 2 });
  });

  it("rejects an unsupported schema before any request", async () => {
    const { calls } = mockApi(routes());
    renderWithProviders(<UserStateImportPage />);
    await screen.findByRole("option", { name: /angie/ });

    fireEvent.change(screen.getByLabelText(/Or paste UTF-8 JSON/), {
      target: { value: JSON.stringify({ schema: "other/1" }) },
    });
    expect(
      await screen.findByText(/Expected the melodee-user-state\/1 schema/),
    ).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Preview plan" })).toBeDisabled();
    expect(
      calls.filter((call) => call.url.includes("/user-state/import/preview")),
    ).toHaveLength(0);
  });
});
