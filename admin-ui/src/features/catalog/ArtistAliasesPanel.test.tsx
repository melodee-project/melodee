import { afterEach, describe, expect, it, vi } from "vitest";
import { screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { renderWithProviders } from "../../test/render";
import { ArtistAliasesPanel } from "./ArtistAliasesPanel";

const ARTIST = "11111111-1111-4111-8111-111111111111";
const ALIAS = {
  id: "22222222-2222-4222-8222-222222222222",
  name: "Legacy Artist Name",
  scope: "historical",
};

function jsonResponse(body: unknown, status = 200): Response {
  return new Response(JSON.stringify(body), {
    status,
    headers: { "content-type": "application/json" },
  });
}

afterEach(() => {
  vi.unstubAllGlobals();
});

describe("Artist alias management", () => {
  it("lists aliases, edits an alias, and removes one after confirmation", async () => {
    let currentAliases = [ALIAS];
    vi.stubGlobal(
      "fetch",
      vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
        const url = typeof input === "string" ? input : input.toString();
        const method = init?.method ?? "GET";
        if (method === "PATCH" && url.includes(`/aliases/${ALIAS.id}`)) {
          const payload = JSON.parse(String(init?.body ?? "{}")) as {
            name: string;
            scope: string;
          };
          const updated = { id: ALIAS.id, name: payload.name, scope: payload.scope };
          currentAliases = [updated];
          return jsonResponse(updated);
        }
        if (method === "DELETE" && url.includes(`/aliases/${ALIAS.id}`)) {
          currentAliases = [];
          return new Response(null, { status: 204 });
        }
        if (url.includes(`/api/v1/admin/artists/${ARTIST}/aliases`)) {
          return jsonResponse({
            items: currentAliases,
          });
        }
        throw new Error(`unexpected fetch: ${method} ${url}`);
      }),
    );
    const changed = vi.fn();
    renderWithProviders(
      <ArtistAliasesPanel artistId={ARTIST} denied={false} onChanged={changed} />,
    );

    expect(await screen.findByText("Legacy Artist Name")).toBeInTheDocument();

    await userEvent.click(screen.getByRole("button", { name: "Edit" }));
    const nameInput = screen.getByLabelText(/Alias name/);
    await userEvent.clear(nameInput);
    await userEvent.type(nameInput, "Updated Artist Alias");
    await userEvent.click(screen.getByRole("button", { name: "Save alias" }));

    expect(await screen.findByText("Updated Artist Alias")).toBeInTheDocument();
    expect(changed).toHaveBeenCalledTimes(1);

    await userEvent.click(screen.getByRole("button", { name: "Remove" }));
    await userEvent.click(screen.getByRole("button", { name: "Remove alias" }));

    expect(
      await screen.findByText("No aliases are stored for this Artist."),
    ).toBeInTheDocument();
    expect(changed).toHaveBeenCalledTimes(2);
  });

  it("does not offer management without admin_catalog", () => {
    renderWithProviders(
      <ArtistAliasesPanel artistId={ARTIST} denied onChanged={vi.fn()} />,
    );
    expect(
      screen.getByText(
        /Managing Artist aliases requires the server-issued admin_catalog/,
      ),
    ).toBeInTheDocument();
  });
});
