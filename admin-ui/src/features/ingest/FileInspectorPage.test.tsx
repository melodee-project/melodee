import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, fireEvent, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { renderWithProviders } from "../../test/render";
import { FileInspectorPage } from "./FileInspectorPage";
import type {
  SidecarInspectionReport,
  SidecarInspectorManifest,
} from "../../api/types";

const getManifest = vi.fn();
const inspectSidecar = vi.fn();
let storageState: "granted" | "denied" = "granted";

vi.mock("../../api/endpoints", () => ({
  getSidecarInspectorManifest: (...args: unknown[]) => getManifest(...args),
  inspectSidecar: (...args: unknown[]) => inspectSidecar(...args),
}));

vi.mock("../capabilities/CapabilitiesProvider", () => ({
  useCapabilities: () => ({
    check: (capability: string) =>
      capability === "admin_storage" ? storageState : "granted",
  }),
}));

const manifest: SidecarInspectorManifest = {
  maxBytes: 4096,
  maxTableRows: 2,
  maxDiagnostics: 10,
  formats: [
    {
      id: "cue",
      label: "CUE sheet",
      extensions: ["cue"],
      description: "Release metadata.",
    },
    {
      id: "json",
      label: "JSON metadata",
      extensions: ["json"],
      description: "Allowlisted metadata fields.",
    },
  ],
};

function report(
  overrides: Partial<SidecarInspectionReport> = {},
): SidecarInspectionReport {
  return {
    reportVersion: 1,
    file: {
      name: "album.cue",
      bytes: 123,
      encoding: "UTF-8",
      encodingInferred: false,
      lineCount: 7,
      nonBlankLineCount: 6,
      longestLineChars: 21,
    },
    parser: { kind: "cue", label: "CUE sheet", role: "evidence" },
    outcome: "parsed",
    metrics: [{ key: "tracks", label: "Tracks", value: "1" }],
    sections: [
      {
        key: "release",
        title: "Release fields",
        fields: [{ label: "Title", value: "Example Album" }],
      },
    ],
    diagnostics: {
      info: 0,
      warning: 0,
      error: 0,
      total: 0,
      truncated: false,
      items: [],
    },
    notes: [
      "This inspection reads only this file. It does not verify referenced audio, apply metadata, or change a Release.",
    ],
    ...overrides,
  };
}

function dropFile(element: HTMLElement, file: File) {
  const dataTransfer = { files: [file], dropEffect: "copy" };
  fireEvent.dragEnter(element, { dataTransfer });
  fireEvent.dragOver(element, { dataTransfer });
  fireEvent.drop(element, { dataTransfer });
}

beforeEach(() => {
  storageState = "granted";
  getManifest.mockReset();
  inspectSidecar.mockReset();
  getManifest.mockResolvedValue(manifest);
});

afterEach(() => {
  vi.clearAllMocks();
});

describe("FileInspectorPage", () => {
  it("drops one supported sidecar and displays the report", async () => {
    inspectSidecar.mockResolvedValue(report());
    renderWithProviders(<FileInspectorPage />);
    const drop = await screen.findByRole("group", { name: "Sidecar drop target" });
    const file = new File(["TITLE Example"], "album.cue", { type: "text/plain" });

    dropFile(drop, file);

    await waitFor(() =>
      expect(inspectSidecar).toHaveBeenCalledWith(file, expect.any(AbortSignal)),
    );
    expect(await screen.findByText("Example Album")).toBeInTheDocument();
    expect(screen.getByText("UTF-8")).toBeInTheDocument();
    expect(screen.getByText("Parsed")).toBeInTheDocument();
    expect(screen.getByText("Tracks")).toBeInTheDocument();
  });

  it("uses the keyboard-operable file input", async () => {
    inspectSidecar.mockResolvedValue(
      report({ file: { ...report().file, name: "album.cue" } }),
    );
    renderWithProviders(<FileInspectorPage />);
    const file = new File(["TITLE Example"], "album.cue", { type: "text/plain" });

    await userEvent.upload(await screen.findByLabelText("Choose a sidecar file"), file);

    expect(await screen.findByText("Example Album")).toBeInTheDocument();
    expect(inspectSidecar).toHaveBeenCalledTimes(1);
  });

  it("ignores a late response after another file was selected", async () => {
    let resolveFirst: ((value: SidecarInspectionReport) => void) | undefined;
    inspectSidecar
      .mockImplementationOnce(
        () =>
          new Promise<SidecarInspectionReport>((resolve) => {
            resolveFirst = resolve;
          }),
      )
      .mockResolvedValueOnce(
        report({ file: { ...report().file, name: "second.cue" } }),
      );
    renderWithProviders(<FileInspectorPage />);
    const drop = await screen.findByRole("group", { name: "Sidecar drop target" });

    dropFile(drop, new File(["first"], "first.cue"));
    await waitFor(() => expect(inspectSidecar).toHaveBeenCalledTimes(1));
    dropFile(drop, new File(["second"], "second.cue"));

    expect(await screen.findByText("second.cue")).toBeInTheDocument();
    await act(async () => {
      resolveFirst?.(report({ file: { ...report().file, name: "first.cue" } }));
    });
    expect(screen.queryByText("first.cue")).not.toBeInTheDocument();
    expect(screen.getByText("second.cue")).toBeInTheDocument();
  });

  it("shows an unparsed report as a result rather than a request failure", async () => {
    inspectSidecar.mockResolvedValue(
      report({
        outcome: "unparsed",
        sections: [],
        metrics: [],
        diagnostics: {
          info: 0,
          warning: 0,
          error: 1,
          total: 1,
          truncated: false,
          items: [
            {
              severity: "error",
              code: "parser.rejected",
              message: "The file was not accepted: no TRACK entries.",
            },
          ],
        },
      }),
    );
    renderWithProviders(<FileInspectorPage />);
    dropFile(
      await screen.findByRole("group", { name: "Sidecar drop target" }),
      new File(["invalid"], "album.cue"),
    );

    expect(await screen.findByText("Not parsed")).toBeInTheDocument();
    expect(screen.getByText("parser.rejected")).toBeInTheDocument();
    expect(screen.queryByText("This file cannot be inspected")).not.toBeInTheDocument();
  });

  it("refuses an unsupported file before sending it", async () => {
    renderWithProviders(<FileInspectorPage />);
    dropFile(
      await screen.findByRole("group", { name: "Sidecar drop target" }),
      new File(["audio"], "track.flac"),
    );

    expect(await screen.findByText(/is not a supported sidecar/)).toBeInTheDocument();
    expect(inspectSidecar).not.toHaveBeenCalled();
  });

  it("refuses a file above the server-provided byte limit", async () => {
    renderWithProviders(<FileInspectorPage />);
    dropFile(
      await screen.findByRole("group", { name: "Sidecar drop target" }),
      new File(["x".repeat(5000)], "album.cue"),
    );

    expect(await screen.findByText(/above the .* sidecar limit/)).toBeInTheDocument();
    expect(inspectSidecar).not.toHaveBeenCalled();
  });

  it("refuses multiple dropped files", async () => {
    renderWithProviders(<FileInspectorPage />);
    const drop = await screen.findByRole("group", { name: "Sidecar drop target" });
    const dataTransfer = {
      files: [new File(["a"], "one.cue"), new File(["b"], "two.cue")],
      dropEffect: "copy",
    };
    fireEvent.drop(drop, { dataTransfer });

    expect(
      await screen.findByText("Choose or drop one sidecar at a time."),
    ).toBeInTheDocument();
    expect(inspectSidecar).not.toHaveBeenCalled();
  });

  it("does not reveal the inspector without admin_storage", async () => {
    storageState = "denied";
    renderWithProviders(<FileInspectorPage />);

    expect(await screen.findByText("Access restricted")).toBeInTheDocument();
    expect(getManifest).not.toHaveBeenCalled();
  });
});
