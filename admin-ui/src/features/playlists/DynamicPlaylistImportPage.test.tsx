import { afterEach, describe, expect, it, vi } from "vitest";
import { fireEvent, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { Route, Routes } from "react-router";
import { renderWithProviders } from "../../test/render";
import { expectNoUnexpectedDiagnostics } from "../../test/diagnostics";
import { DynamicPlaylistImportPage } from "./DynamicPlaylistImportPage";
import { headerValue, jsonResponse, mockApi, PLAYLIST_ID } from "./testSupport";
import type { DefinitionImportPreview } from "../../api/types";

function preview(
  overrides: Partial<DefinitionImportPreview> = {},
): DefinitionImportPreview {
  return {
    planId: "99999999-9999-4999-8999-999999999999",
    expiresAtMillis: Date.now() + 3_600_000,
    normalizedDefinition: {
      title: "Your Favorite Tracks",
      description: "Tracks you have favorited (starred).",
      visibility: "private",
      isActive: false,
      mqlVersion: "mql/1",
      mqlQuery: "preference.favorite = true",
      resultPolicy: { order: "random", maxTracks: 100 },
    },
    source: { namespace: "melodee", instance: "old", id: "legacy-id" },
    decision: "create",
    differences: ["Legacy SQL converted to mql/1"],
    warnings: ["Imported definitions are private and inactive by default"],
    requiredAcknowledgements: ["legacy_conversion"],
    errors: [],
    canApply: true,
    targetPlaylistId: null,
    targetRevision: null,
    ...overrides,
  };
}

function textarea() {
  return screen.getByLabelText(/Or paste UTF-8 JSON/) as HTMLTextAreaElement;
}

function renderImport(path = "/library/playlists/import?scope=catalog") {
  return renderWithProviders(
    <Routes>
      <Route path="/library/playlists/import" element={<DynamicPlaylistImportPage />} />
      <Route path="/library/playlists/:playlistId" element={<p>Playlist detail</p>} />
      <Route path="/library/playlists" element={<p>Playlist list</p>} />
    </Routes>,
    { route: path },
  );
}

afterEach(() => {
  vi.unstubAllGlobals();
});

describe("dynamic playlist import", () => {
  it("rejects an oversized document before any server request", async () => {
    const { calls } = mockApi([]);
    renderImport();
    const oversized = `{"a":"${"x".repeat(256 * 1024 + 1)}"}`;
    fireEvent.change(textarea(), { target: { value: oversized } });
    expect(
      await screen.findByText(/larger than the 256 KiB import limit/i),
    ).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Preview plan" })).toBeDisabled();
    expect(calls).toHaveLength(0);
  });

  it("detects a static snapshot and directs it to the CLI instead of a dynamic definition", async () => {
    mockApi([]);
    renderImport();
    fireEvent.change(textarea(), {
      target: {
        value: JSON.stringify({
          schema: "melodee-playlist-snapshot/1",
          kind: "static",
          source: { namespace: "melodee", instance: "a", id: "b" },
          entries: [],
        }),
      },
    });
    expect(await screen.findByText(/static playlist snapshot/i)).toBeInTheDocument();
    expect(
      screen.getByText(/documented CLI snapshot import command/i),
    ).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Preview plan" })).toBeDisabled();
  });

  it("previews, requires acknowledgements, and applies with a stable idempotency key", async () => {
    let previews = 0;
    const { calls } = mockApi([
      {
        match: (url, init) =>
          init?.method === "POST" &&
          url === "/api/v1/admin/dynamic-playlists/imports/preview",
        handle: () => {
          previews += 1;
          return jsonResponse(preview());
        },
      },
      {
        match: (url, init) =>
          init?.method === "POST" &&
          url ===
            "/api/v1/admin/dynamic-playlists/imports/99999999-9999-4999-8999-999999999999/apply",
        handle: () =>
          jsonResponse({ playlistId: PLAYLIST_ID, revision: 1, replayed: false }),
      },
    ]);
    renderImport();
    fireEvent.change(textarea(), {
      target: {
        value: JSON.stringify({
          schema: "melodee-dynamic-playlist/1",
          title: "Legacy",
        }),
      },
    });
    await userEvent.click(screen.getByRole("button", { name: "Preview plan" }));
    expect(
      await screen.findByText("Legacy SQL converted to mql/1"),
    ).toBeInTheDocument();
    expect(screen.getByText(/melodee \/ old \/ legacy-id/)).toBeInTheDocument();
    expect(
      screen.getByRole("checkbox", { name: /legacy_conversion/ }),
    ).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Apply reviewed plan" })).toBeDisabled();
    await userEvent.click(screen.getByRole("checkbox", { name: /legacy_conversion/ }));
    expect(screen.getByRole("button", { name: "Apply reviewed plan" })).toBeEnabled();
    await userEvent.click(screen.getByRole("button", { name: "Apply reviewed plan" }));
    expect(await screen.findByText("Playlist detail")).toBeInTheDocument();
    expect(previews).toBe(1);
    const apply = calls.find((call) => call.url.endsWith("/apply"));
    expect(apply?.body).toEqual({ acknowledgements: ["legacy_conversion"] });
    expect(headerValue(apply?.init, "Idempotency-Key")).toBeTruthy();
    expectNoUnexpectedDiagnostics();
  });

  it("invalidates the plan when the document is edited", async () => {
    mockApi([
      {
        match: (url, init) =>
          init?.method === "POST" && url.endsWith("/dynamic-playlists/imports/preview"),
        handle: () => jsonResponse(preview({ requiredAcknowledgements: [] })),
      },
    ]);
    renderImport();
    fireEvent.change(textarea(), {
      target: { value: '{"schema":"melodee-dynamic-playlist/1","title":"One"}' },
    });
    await userEvent.click(screen.getByRole("button", { name: "Preview plan" }));
    expect(await screen.findByText(/Decision: create/)).toBeInTheDocument();
    fireEvent.change(textarea(), {
      target: { value: '{"schema":"melodee-dynamic-playlist/1","title":"Two"}' },
    });
    expect(screen.queryByText(/Decision: create/)).not.toBeInTheDocument();
    expect(
      screen.queryByRole("button", { name: "Apply reviewed plan" }),
    ).not.toBeInTheDocument();
  });

  it("offers Replace or Import as copy without enabling a blind overwrite", async () => {
    const { calls } = mockApi([
      {
        match: (url, init) =>
          init?.method === "POST" &&
          url === "/api/v1/admin/dynamic-playlists/imports/preview",
        handle: () =>
          jsonResponse(
            preview({
              decision: "conflict",
              canApply: false,
              planId: null,
              targetPlaylistId: PLAYLIST_ID,
              targetRevision: 7,
              requiredAcknowledgements: ["replace_existing"],
            }),
          ),
      },
    ]);
    renderImport();
    fireEvent.change(textarea(), {
      target: { value: '{"schema":"melodee-dynamic-playlist/1","title":"Conflict"}' },
    });
    await userEvent.click(screen.getByRole("button", { name: "Preview plan" }));
    expect(await screen.findByText(/Source conflict/i)).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Apply reviewed plan" })).toBeDisabled();
    await userEvent.click(screen.getByRole("button", { name: "Import as copy" }));
    await userEvent.click(screen.getByRole("button", { name: "Preview plan" }));
    await waitFor(() => expect(calls.length).toBeGreaterThanOrEqual(2));
    const second = calls.filter((call) => call.url.endsWith("/imports/preview"))[1];
    expect(second?.body).toMatchObject({ mode: "copy" });
    expect(second?.body).not.toHaveProperty("targetPlaylistId");
  });

  it("sends the reviewed target and revision for an explicit Replace", async () => {
    const { calls } = mockApi([
      {
        match: (url, init) =>
          init?.method === "POST" &&
          url === "/api/v1/admin/dynamic-playlists/imports/preview",
        handle: () =>
          jsonResponse(
            preview({
              decision: "conflict",
              canApply: false,
              planId: null,
              targetPlaylistId: PLAYLIST_ID,
              targetRevision: 7,
              requiredAcknowledgements: ["replace_existing"],
            }),
          ),
      },
    ]);
    renderImport();
    fireEvent.change(textarea(), {
      target: { value: '{"schema":"melodee-dynamic-playlist/1","title":"Replace"}' },
    });
    await userEvent.click(screen.getByRole("button", { name: "Preview plan" }));
    await userEvent.click(
      await screen.findByRole("button", { name: "Replace reviewed definition" }),
    );
    expect(screen.getByText(/Replace target/i)).toBeInTheDocument();
    expect(screen.getByText(PLAYLIST_ID)).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Preview plan" }));
    await waitFor(() => expect(calls.length).toBeGreaterThanOrEqual(2));
    const second = calls.filter((call) => call.url.endsWith("/imports/preview"))[1];
    expect(second?.body).toMatchObject({
      mode: "replace",
      targetPlaylistId: PLAYLIST_ID,
      revision: 7,
    });
  });

  it("re-previews an expired plan and keeps the input in memory", async () => {
    mockApi([
      {
        match: (url, init) =>
          init?.method === "POST" && url.endsWith("/dynamic-playlists/imports/preview"),
        handle: () => jsonResponse(preview({ expiresAtMillis: Date.now() - 60_000 })),
      },
    ]);
    renderImport();
    fireEvent.change(textarea(), {
      target: { value: '{"schema":"melodee-dynamic-playlist/1","title":"Expired"}' },
    });
    await userEvent.click(screen.getByRole("button", { name: "Preview plan" }));
    expect(await screen.findByText("Expired")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Apply reviewed plan" })).toBeDisabled();
    expect(
      screen.getByRole("button", { name: "Re-preview expired plan" }),
    ).toBeInTheDocument();
    expect(textarea().value).toContain("Expired");
  });

  it("retries apply with the same idempotency key and never reports a conflict as success", async () => {
    let applyAttempts = 0;
    const { calls } = mockApi([
      {
        match: (url, init) =>
          init?.method === "POST" && url.endsWith("/imports/preview"),
        handle: () => jsonResponse(preview({ requiredAcknowledgements: [] })),
      },
      {
        match: (url, init) => init?.method === "POST" && url.endsWith("/apply"),
        handle: () => {
          applyAttempts += 1;
          if (applyAttempts === 1) {
            return jsonResponse(
              { error: { code: "unavailable", message: "try later" } },
              409,
            );
          }
          return jsonResponse({ playlistId: PLAYLIST_ID, revision: 1, replayed: true });
        },
      },
    ]);
    renderImport();
    fireEvent.change(textarea(), {
      target: { value: '{"schema":"melodee-dynamic-playlist/1","title":"Retry"}' },
    });
    await userEvent.click(screen.getByRole("button", { name: "Preview plan" }));
    await screen.findByRole("button", { name: "Apply reviewed plan" });
    await userEvent.click(screen.getByRole("button", { name: "Apply reviewed plan" }));
    // A 409 is not success: the input stays and a fresh preview is required.
    await waitFor(() =>
      expect(screen.queryByText("Playlist detail")).not.toBeInTheDocument(),
    );
    expect(textarea().value).toContain("Retry");
    const applies = calls.filter((call) => call.url.endsWith("/apply"));
    expect(applies).toHaveLength(1);
    expect(headerValue(applies[0]?.init, "Idempotency-Key")).toBeTruthy();
  });

  it("retries a transient apply failure with the same plan and idempotency key", async () => {
    let attempts = 0;
    const { calls } = mockApi([
      {
        match: (url, init) =>
          init?.method === "POST" && url.endsWith("/imports/preview"),
        handle: () => jsonResponse(preview({ requiredAcknowledgements: [] })),
      },
      {
        match: (url, init) => init?.method === "POST" && url.endsWith("/apply"),
        handle: () => {
          attempts += 1;
          if (attempts === 1) {
            return jsonResponse(
              { error: { code: "temporarily_unavailable", message: "retry" } },
              503,
            );
          }
          return jsonResponse({ playlistId: PLAYLIST_ID, revision: 1, replayed: true });
        },
      },
    ]);
    renderImport();
    fireEvent.change(textarea(), {
      target: { value: '{"schema":"melodee-dynamic-playlist/1","title":"Retry key"}' },
    });
    await userEvent.click(screen.getByRole("button", { name: "Preview plan" }));
    await userEvent.click(
      await screen.findByRole("button", { name: "Apply reviewed plan" }),
    );
    await waitFor(() =>
      expect(calls.filter((call) => call.url.endsWith("/apply"))).toHaveLength(1),
    );
    expect(screen.getByRole("button", { name: "Apply reviewed plan" })).toBeEnabled();
    await userEvent.click(screen.getByRole("button", { name: "Apply reviewed plan" }));
    expect(await screen.findByText("Playlist detail")).toBeInTheDocument();
    const applies = calls.filter((call) => call.url.endsWith("/apply"));
    expect(applies).toHaveLength(2);
    expect(headerValue(applies[0]?.init, "Idempotency-Key")).toBe(
      headerValue(applies[1]?.init, "Idempotency-Key"),
    );
  });

  it("uses the personal import endpoints when the destination scope is personal", async () => {
    const { calls } = mockApi([
      {
        match: (url, init) =>
          init?.method === "POST" &&
          url === "/api/v1/playlists/definition-imports/preview",
        handle: () => jsonResponse(preview()),
      },
    ]);
    renderImport("/library/playlists/import?scope=personal");
    fireEvent.change(textarea(), {
      target: { value: '{"schema":"melodee-dynamic-playlist/1","title":"Personal"}' },
    });
    await userEvent.click(screen.getByRole("button", { name: "Preview plan" }));
    await waitFor(() =>
      expect(
        calls.some(
          (call) => call.url === "/api/v1/playlists/definition-imports/preview",
        ),
      ).toBe(true),
    );
    expect(screen.getByLabelText(/Destination scope/)).toHaveValue("personal");
  });
});

it("sends explicit legacy source identity for draft/C# documents and accepts .bak files", async () => {
  const { calls } = mockApi([
    {
      match: (url, init) =>
        init?.method === "POST" &&
        url === "/api/v1/admin/dynamic-playlists/imports/preview",
      handle: () => jsonResponse(preview()),
    },
  ]);
  renderImport();
  // The picker must allow the historical `.json.legacy-csharp.bak` backups.
  const input = screen.getByLabelText(/Definition file/) as HTMLInputElement;
  expect(input.accept).toContain(".bak");
  fireEvent.change(textarea(), {
    target: {
      value: JSON.stringify({
        schemaVersion: 2,
        id: "d2d78711-bd46-46a3-8c6d-c9633ee300bc",
        isEnabled: true,
        name: "Your Favorite Songs",
        comment: "Songs you have favorited (starred).",
        isPublic: true,
        forUserId: null,
        entityType: "songs",
        mqlQuery: "starred:true",
        orderBy: "random",
        songLimit: 100,
      }),
    },
  });
  const namespace = await screen.findByLabelText(/Legacy source namespace/);
  expect(namespace).toHaveValue("legacy-csharp");
  expect(screen.getByLabelText(/Legacy source instance/)).toHaveValue(
    "admin-ui-import",
  );
  await userEvent.click(screen.getByRole("button", { name: "Preview plan" }));
  await waitFor(() => expect(calls).toHaveLength(1));
  const body = calls[0]!.body as {
    sourceOverride?: { namespace: string; instance: string };
  };
  expect(body.sourceOverride).toEqual({
    namespace: "legacy-csharp",
    instance: "admin-ui-import",
  });
});
