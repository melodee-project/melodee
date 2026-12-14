import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { render, screen } from "@testing-library/react";
import { createMemoryRouter, RouterProvider } from "react-router";
import { MantineProvider } from "@mantine/core";
import { theme } from "../../app/theme";
import userEvent from "@testing-library/user-event";
import type { DynamicPlaylistDefinition } from "../../api/types";
import { DynamicPlaylistForm } from "./DynamicPlaylistForm";

const listMqlFields = vi.fn();
const validateMql = vi.fn();
const adminCreateDynamicPlaylist = vi.fn();
const adminGetDynamicPlaylist = vi.fn();
const adminUpdateDynamicPlaylist = vi.fn();

vi.mock("../../api/endpoints", () => ({
  listMqlFields: (...args: unknown[]) => listMqlFields(...args),
  validateMql: (...args: unknown[]) => validateMql(...args),
  adminCreateDynamicPlaylist: (...args: unknown[]) =>
    adminCreateDynamicPlaylist(...args),
  adminGetDynamicPlaylist: (...args: unknown[]) => adminGetDynamicPlaylist(...args),
  adminUpdateDynamicPlaylist: (...args: unknown[]) =>
    adminUpdateDynamicPlaylist(...args),
  createDynamicPlaylistDefinition: vi.fn(),
  updateDynamicPlaylistDefinition: vi.fn(),
  getPlaylistMetadata: vi.fn(),
  setDynamicPlaylistActive: vi.fn(),
}));

// The form blocks navigation while dirty (`useBlocker`), which needs a data
// router rather than the shared MemoryRouter helper.
function renderForm(ui: React.ReactElement, route: string) {
  const router = createMemoryRouter([{ path: "*", element: ui }], {
    initialEntries: [route],
  });
  return render(
    <MantineProvider theme={theme} forceColorScheme="light">
      <RouterProvider router={router} />
    </MantineProvider>,
  );
}

const definition = (overrides: Partial<DynamicPlaylistDefinition>) =>
  ({
    id: "33333333-3333-4333-8333-333333333333",
    title: "Rated songs",
    description: null,
    visibility: "private",
    isActive: false,
    mqlVersion: "mql/1",
    mqlQuery: "preference.rating >= 4",
    resultPolicy: { order: "rating_desc", maxTracks: 50 },
    revision: 1,
    ...overrides,
  }) as unknown as DynamicPlaylistDefinition;

beforeEach(() => {
  listMqlFields.mockResolvedValue({ fields: [], version: "mql/1" });
  validateMql.mockResolvedValue({ valid: true, errors: [] });
  adminCreateDynamicPlaylist.mockResolvedValue({
    playlistId: "33333333-3333-4333-8333-333333333333",
  });
  adminGetDynamicPlaylist.mockResolvedValue(definition({}));
});

afterEach(() => {
  vi.clearAllMocks();
});

const typeInto = async (
  user: ReturnType<typeof userEvent.setup>,
  label: string | RegExp,
  value: string,
) => {
  await user.type(screen.getByLabelText(label), value);
};

describe("Dynamic playlist form", () => {
  it("blocks an empty draft with local errors before any request is made", async () => {
    const user = userEvent.setup();
    renderForm(
      <DynamicPlaylistForm
        mode="create"
        scope="catalog"
        initial={null}
        onSaved={vi.fn()}
        onCancel={vi.fn()}
      />,
      "/library/playlists/new",
    );
    await screen.findByLabelText(/^Title/);
    await user.click(screen.getByRole("button", { name: "Save inactive" }));
    expect((await screen.findAllByText("Enter a title.")).length).toBeGreaterThan(0);
    expect(
      screen.getAllByText("Enter an mql/1 predicate or choose a template.").length,
    ).toBeGreaterThan(0);
    expect(validateMql).not.toHaveBeenCalled();
    expect(adminCreateDynamicPlaylist).not.toHaveBeenCalled();
  });

  it("validates the predicate with the API, then creates with an idempotency key", async () => {
    const user = userEvent.setup();
    const onSaved = vi.fn();
    renderForm(
      <DynamicPlaylistForm
        mode="create"
        scope="catalog"
        initial={null}
        onSaved={onSaved}
        onCancel={vi.fn()}
      />,
      "/library/playlists/new",
    );
    await typeInto(user, /^Title/, "Late night jazz");
    await typeInto(user, "MQL source (mql/1)", "genre.name = 'Jazz'");
    await user.click(screen.getByRole("button", { name: "Save inactive" }));

    await vi.waitFor(() => expect(adminCreateDynamicPlaylist).toHaveBeenCalledTimes(1));
    expect(validateMql).toHaveBeenCalledWith("genre.name = 'Jazz'", expect.anything());
    const [body, key] = adminCreateDynamicPlaylist.mock.calls[0] as [
      { title: string; mqlQuery: string; isActive: boolean },
      string,
    ];
    expect(body).toMatchObject({
      title: "Late night jazz",
      mqlQuery: "genre.name = 'Jazz'",
    });
    expect(body.isActive).toBe(false);
    expect(key).toMatch(/^[0-9a-f-]{36}$/);
    await vi.waitFor(() =>
      expect(onSaved).toHaveBeenCalledWith(
        expect.objectContaining({ title: "Rated songs" }),
      ),
    );
  });

  it("does not save a predicate the API rejects and shows why", async () => {
    const user = userEvent.setup();
    validateMql.mockResolvedValue({
      valid: false,
      errors: [
        {
          code: "unknown_field",
          message: "genre.nam is not a field",
          path: "genre.nam",
        },
      ],
    });
    renderForm(
      <DynamicPlaylistForm
        mode="create"
        scope="catalog"
        initial={null}
        onSaved={vi.fn()}
        onCancel={vi.fn()}
      />,
      "/library/playlists/new",
    );
    await typeInto(user, /^Title/, "Broken");
    await typeInto(user, "MQL source (mql/1)", "genre.nam = 'Jazz'");
    await user.click(screen.getByRole("button", { name: "Save inactive" }));
    await vi.waitFor(() => expect(validateMql).toHaveBeenCalledTimes(1));
    await vi.waitFor(() => {
      expect(adminCreateDynamicPlaylist).not.toHaveBeenCalled();
    });
    expect(screen.getByRole("button", { name: "Save inactive" })).toBeEnabled();
  });

  it("edits from the existing definition and sends its revision with the update", async () => {
    const user = userEvent.setup();
    adminUpdateDynamicPlaylist.mockResolvedValue(
      definition({ title: "Rated songs (edited)", revision: 2 }),
    );
    renderForm(
      <DynamicPlaylistForm
        mode="edit"
        scope="catalog"
        initial={definition({})}
        onSaved={vi.fn()}
        onCancel={vi.fn()}
      />,
      "/library/playlists/33333333-3333-4333-8333-333333333333/edit",
    );
    const title = await screen.findByLabelText(/^Title/);
    expect(title).toHaveValue("Rated songs");
    await user.clear(title);
    await user.type(title, "Rated songs (edited)");
    await user.click(screen.getByRole("button", { name: "Save changes" }));
    await vi.waitFor(() => expect(adminUpdateDynamicPlaylist).toHaveBeenCalledTimes(1));
    const [id, body] = adminUpdateDynamicPlaylist.mock.calls[0] as [
      string,
      { revision: number; title: string },
    ];
    expect(id).toBe("33333333-3333-4333-8333-333333333333");
    expect(body).toMatchObject({ revision: 1, title: "Rated songs (edited)" });
  });
});
