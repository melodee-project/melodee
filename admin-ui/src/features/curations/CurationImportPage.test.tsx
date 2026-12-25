import { afterEach, describe, expect, it, vi } from "vitest";
import { fireEvent, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { Route, Routes } from "react-router";
import { renderWithProviders } from "../../test/render";
import { CurationImportPage } from "./CurationImportPage";
import { jsonResponse, mockApi } from "../playlists/testSupport";
import type { CurationImportDetail, CurationMetadata } from "../../api/types";

const IMPORT_ID = "d65ee48c-0000-4000-8000-000000001401";
const CURATION_ID = "d65ee48c-0000-4000-8000-000000001100";

function importMetadata(overrides: Partial<CurationMetadata> = {}): CurationMetadata {
  return {
    sourceKey: "local",
    sourceName: "Local import",
    curationKey: "imported-curation",
    editionKey: "initial",
    title: "Imported Curation",
    classification: "editorial",
    ordering: "ranked",
    scoringSuggested: true,
    tags: [],
    exclusions: [],
    ...overrides,
  };
}

function importDetail(
  overrides: Partial<CurationImportDetail> = {},
): CurationImportDetail {
  return {
    id: IMPORT_ID,
    revision: 1,
    status: "staged",
    metadata: importMetadata(),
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
      {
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
    diagnostics: [],
    curationId: null,
    errorCode: null,
    ...overrides,
  };
}

function renderImportPage() {
  return renderWithProviders(
    <Routes>
      <Route path="/library/curations/import" element={<CurationImportPage />} />
      <Route path="/library/curations/:curationId" element={<p>Curation detail</p>} />
      <Route path="/library/curations" element={<p>Curations list</p>} />
    </Routes>,
    { route: "/library/curations/import" },
  );
}

async function selectInputKind(
  user: ReturnType<typeof userEvent.setup>,
  label: string,
) {
  await user.click(screen.getByRole("combobox", { name: "Input" }));
  await user.click(screen.getByText(label));
}

afterEach(() => {
  vi.unstubAllGlobals();
});

describe("CurationImportPage", () => {
  it("submits pasted text, stages a clean draft, and publishes", async () => {
    const user = userEvent.setup();
    let status = "staged";
    let revision = 1;
    let curationId: string | null = null;
    const { calls } = mockApi([
      {
        match: (url, init) =>
          init?.method === "POST" && url === "/api/v1/admin/curation-imports",
        handle: () =>
          jsonResponse({ id: IMPORT_ID, revision: 1, status: "staged", jobId: null }),
      },
      {
        match: (url, init) =>
          (!init?.method || init.method === "GET") &&
          url === `/api/v1/admin/curation-imports/${IMPORT_ID}`,
        handle: () => jsonResponse(importDetail({ status, revision, curationId })),
      },
      {
        match: (url, init) =>
          init?.method === "POST" &&
          url === `/api/v1/admin/curation-imports/${IMPORT_ID}/apply`,
        handle: () => {
          status = "published";
          revision = 2;
          curationId = CURATION_ID;
          return jsonResponse({
            curationId: CURATION_ID,
            editionId: CURATION_ID,
            revision: 2,
            unchanged: false,
          });
        },
      },
    ]);

    renderImportPage();
    await selectInputKind(user, "Paste text");

    const pasteBox = await screen.findByLabelText(/Pasted list/i);
    fireEvent.change(pasteBox, {
      target: {
        value:
          "Rank|Artist|Release|Year\n1|Dream Theater|Scenes from a Memory|1999\n2|Opeth|Blackwater Park|2001",
      },
    });
    await user.click(screen.getByRole("button", { name: "Create draft" }));

    expect(
      await screen.findByRole("heading", { name: "Staged draft" }),
    ).toBeInTheDocument();
    expect(await screen.findByText("Scenes from a Memory")).toBeInTheDocument();
    expect(screen.getByText("Blackwater Park")).toBeInTheDocument();

    const createCall = calls.find(
      (call) =>
        call.init?.method === "POST" && call.url === "/api/v1/admin/curation-imports",
    );
    expect(createCall?.body).toMatchObject({ inputKind: "paste" });

    const publishButton = screen.getByRole("button", {
      name: "Publish revision",
    });
    expect(publishButton).toBeEnabled();
    await user.click(publishButton);
    await waitFor(() => {
      expect(screen.getByRole("link", { name: "Open the Curation" })).toHaveAttribute(
        "href",
        `/library/curations/${CURATION_ID}`,
      );
    });

    const applyCall = calls.find(
      (call) =>
        call.init?.method === "POST" &&
        call.url === `/api/v1/admin/curation-imports/${IMPORT_ID}/apply`,
    );
    expect(applyCall?.body).toEqual({ expectedRevision: 1 });
  });

  it("blocks publishing when diagnostics exist and returns to form with pasted text via Edit input", async () => {
    const user = userEvent.setup();
    const rawPaste = "Rank|Artist|Release|Year\n44||Traced in|";
    mockApi([
      {
        match: (url, init) =>
          init?.method === "POST" && url === "/api/v1/admin/curation-imports",
        handle: () =>
          jsonResponse({ id: IMPORT_ID, revision: 1, status: "staged", jobId: null }),
      },
      {
        match: (url, init) =>
          (!init?.method || init.method === "GET") &&
          url === `/api/v1/admin/curation-imports/${IMPORT_ID}`,
        handle: () =>
          jsonResponse(
            importDetail({
              rows: [
                {
                  lineNumber: 45,
                  sourcePosition: 44,
                  sourceRank: 44,
                  rawRankLabel: null,
                  tier: null,
                  printedArtist: "",
                  printedRelease: "Traced in",
                  printedYear: null,
                  rawExcerpt: "44 | Traced in",
                  pageLocator: null,
                  mbReleaseGroupId: null,
                  mbReleaseId: null,
                  mbArtistId: null,
                  diagnostic: "Artist credit is required",
                  excludedReason: null,
                  note: null,
                  targets: [],
                  included: true,
                },
              ],
              diagnostics: [
                {
                  code: "missing_artist",
                  line: 45,
                  field: "artist",
                  message: "Artist credit is required",
                },
              ],
            }),
          ),
      },
    ]);

    renderImportPage();
    await selectInputKind(user, "Paste text");
    fireEvent.change(await screen.findByLabelText(/Pasted list/i), {
      target: { value: rawPaste },
    });
    await user.click(screen.getByRole("button", { name: "Create draft" }));

    expect(await screen.findByText(/missing_artist/)).toBeInTheDocument();
    expect(
      screen.getByText(/Resolve the diagnostics below in the source input/),
    ).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Publish revision" })).toBeDisabled();

    await user.click(screen.getByRole("button", { name: "Edit input" }));
    expect(await screen.findByLabelText(/Pasted list/i)).toHaveValue(rawPaste);
  });

  it("uploads a CSV file with fileName and text payload", async () => {
    const user = userEvent.setup();
    const { calls } = mockApi([
      {
        match: (url, init) =>
          init?.method === "POST" && url === "/api/v1/admin/curation-imports",
        handle: () =>
          jsonResponse({ id: IMPORT_ID, revision: 1, status: "staged", jobId: null }),
      },
      {
        match: (url, init) =>
          (!init?.method || init.method === "GET") &&
          url === `/api/v1/admin/curation-imports/${IMPORT_ID}`,
        handle: () => jsonResponse(importDetail()),
      },
    ]);

    renderImportPage();
    await selectInputKind(user, "CSV file");

    const fileInput = document.querySelector('input[type="file"]') as HTMLInputElement;
    expect(fileInput).not.toBeNull();
    const csvFile = new File(
      ["Rank,Album,Artist,Year\n1,Scenes from a Memory,Dream Theater,1999\n"],
      "prog-albums.csv",
      { type: "text/csv" },
    );
    await user.upload(fileInput, csvFile);
    await user.click(screen.getByRole("button", { name: "Create draft" }));

    expect(await screen.findByText("Scenes from a Memory")).toBeInTheDocument();
    const createCall = calls.find(
      (call) =>
        call.init?.method === "POST" && call.url === "/api/v1/admin/curation-imports",
    );
    expect(createCall?.body).toMatchObject({
      inputKind: "csv",
      fileName: "prog-albums.csv",
      text: "Rank,Album,Artist,Year\n1,Scenes from a Memory,Dream Theater,1999\n",
    });
  });

  it("displays the server HTTP 400 parse failure detail when import creation is rejected", async () => {
    const user = userEvent.setup();
    mockApi([
      {
        match: (url, init) =>
          init?.method === "POST" && url === "/api/v1/admin/curation-imports",
        handle: () =>
          jsonResponse(
            {
              error: {
                code: "invalid_import",
                message:
                  "invalid delimited input: no recognized Curation columns in header (Foo, Bar)",
              },
            },
            400,
          ),
      },
    ]);

    renderImportPage();
    await selectInputKind(user, "Paste text");
    fireEvent.change(await screen.findByLabelText(/Pasted list/i), {
      target: { value: "Foo,Bar\n1,2" },
    });
    await user.click(screen.getByRole("button", { name: "Create draft" }));

    expect(await screen.findByText("Import not created")).toBeInTheDocument();
    expect(
      screen.getByText(/no recognized Curation columns in header \(Foo, Bar\)/),
    ).toBeInTheDocument();
    expect(screen.getByText(/Code: invalid_import/)).toBeInTheDocument();
  });

  it("cancels a staged draft and reloads cancelled status", async () => {
    const user = userEvent.setup();
    let status = "staged";
    let revision = 1;
    mockApi([
      {
        match: (url, init) =>
          init?.method === "POST" && url === "/api/v1/admin/curation-imports",
        handle: () =>
          jsonResponse({ id: IMPORT_ID, revision: 1, status: "staged", jobId: null }),
      },
      {
        match: (url, init) =>
          (!init?.method || init.method === "GET") &&
          url === `/api/v1/admin/curation-imports/${IMPORT_ID}`,
        handle: () => jsonResponse(importDetail({ status, revision })),
      },
      {
        match: (url, init) =>
          init?.method === "POST" &&
          url === `/api/v1/admin/curation-imports/${IMPORT_ID}/cancel`,
        handle: () => {
          status = "cancelled";
          revision = 2;
          return jsonResponse(importDetail({ status, revision }));
        },
      },
    ]);

    renderImportPage();
    await selectInputKind(user, "Paste text");
    fireEvent.change(await screen.findByLabelText(/Pasted list/i), {
      target: {
        value: "Rank|Artist|Release|Year\n1|Dream Theater|Scenes from a Memory|1999",
      },
    });
    await user.click(screen.getByRole("button", { name: "Create draft" }));
    expect(await screen.findByText("Scenes from a Memory")).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "Cancel import" }));
    expect(await screen.findByText("cancelled")).toBeInTheDocument();
  });
});
