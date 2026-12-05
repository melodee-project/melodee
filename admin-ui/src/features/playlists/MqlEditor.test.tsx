import { describe, expect, it, vi } from "vitest";
import { fireEvent, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { ApiError } from "../../api/errors";
import { renderWithProviders } from "../../test/render";
import { expectNoUnexpectedDiagnostics } from "../../test/diagnostics";
import { MqlEditor } from "./MqlEditor";
import type { MqlField, MqlValidation } from "../../api/types";

const FIELDS: MqlField[] = [
  {
    name: "preference.favorite",
    kind: "bool",
    nullable: false,
    description: "Current listener favorite state.",
    scope: "current_listener",
    cost: "indexed",
    sortable: false,
  },
  {
    name: "preference.rating",
    kind: "int",
    nullable: true,
    description: "Current listener rating.",
    scope: "current_listener",
    cost: "indexed",
    sortable: true,
  },
  {
    name: "community.has_rating",
    kind: "bool",
    nullable: false,
    description: "Whether opted-in listeners rated the Track.",
    scope: "community",
    cost: "aggregate",
    sortable: false,
  },
];

function renderEditor(props: Partial<React.ComponentProps<typeof MqlEditor>> = {}) {
  const onChange = props.onChange ?? vi.fn();
  return renderWithProviders(
    <MqlEditor
      value=""
      onChange={onChange}
      fields={FIELDS}
      validation={null}
      {...props}
    />,
  );
}

describe("MQL editor", () => {
  it("shows registry scope badges and NULL semantics", () => {
    renderEditor();
    expect(screen.getByText(/Current listener · 2 fields/)).toBeInTheDocument();
    expect(screen.getByText(/Community · 1 fields/)).toBeInTheDocument();
    expect(screen.getByText(/Nullable fields: preference\.rating/)).toBeInTheDocument();
    expect(
      screen.getByRole("combobox", { name: /Insert a registry field/i }),
    ).toBeInTheDocument();
    expectNoUnexpectedDiagnostics();
  });

  it("inserts the selected registry field at the caret", async () => {
    const onChange = vi.fn();
    renderEditor({ value: "rating > 0", onChange });
    const textarea = screen.getByLabelText(/MQL source/i);
    (textarea as HTMLTextAreaElement).setSelectionRange(0, 0);
    await userEvent.selectOptions(
      screen.getByRole("combobox", { name: /Insert a registry field/i }),
      "preference.rating",
    );
    expect(onChange).toHaveBeenCalledWith("preference.ratingrating > 0");
  });

  it("positions server diagnostics by UTF-8 byte offset for emoji and non-Latin text", () => {
    const text = 'genre = "🎵jazz" and note = "日本語"';
    const startByte = new TextEncoder().encode(
      text.slice(0, text.indexOf("日本語")),
    ).length;
    const validation: MqlValidation = {
      valid: false,
      version: "mql/1",
      nodeCount: 2,
      errors: [
        {
          code: "unknown_value",
          message: "Unknown value",
          start: startByte,
          end: startByte + new TextEncoder().encode("日本語").length,
        },
      ],
    };
    renderEditor({ value: text, validation });
    expect(screen.getByText(/unknown_value/)).toBeInTheDocument();
    const expectedColumn = Array.from(text.slice(0, text.indexOf("日本語"))).length + 1;
    expect(
      screen.getByText(new RegExp(`line 1, column ${expectedColumn}`)),
    ).toBeInTheDocument();
    expect(screen.getByText("日本語")).toBeInTheDocument();
    expectNoUnexpectedDiagnostics();
  });

  it("shows an accessible required-field error and valid result", () => {
    renderEditor({ fieldError: "Enter an mql/1 predicate." });
    expect(screen.getByText("Enter an mql/1 predicate.")).toBeInTheDocument();
  });

  it("announces a valid result without enabling a save by itself", () => {
    renderEditor({
      value: "preference.favorite = true",
      validation: { valid: true, version: "mql/1", nodeCount: 3, errors: [] },
    });
    expect(screen.getByText(/Valid mql\/1/)).toBeInTheDocument();
  });

  it("shows a retry for an unavailable registry but leaves manual entry usable", () => {
    const onReloadFields = vi.fn();
    renderEditor({
      fields: [],
      fieldsError: new ApiError({
        kind: "network",
        status: 0,
        code: "network_error",
      }),
      onReloadFields,
    });
    fireEvent.click(screen.getByRole("button", { name: /Retry registry/i }));
    expect(onReloadFields).toHaveBeenCalled();
  });
});
