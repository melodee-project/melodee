import { afterEach, describe, expect, it, vi } from "vitest";
import { screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { renderWithProviders } from "../../test/render";
import { ReleaseAliasesPanel } from "./ReleaseAliasesPanel";

const RELEASE = "11111111-1111-4111-8111-111111111111";
const ALIAS = {
  id: "22222222-2222-4222-8222-222222222222",
  name: "Legacy Release Name",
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

describe("Release alias management", () => {
  it("lists aliases and removes one after confirmation", async () => {
    let listed = 0;
    vi.stubGlobal(
      "fetch",
      vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
        const url = typeof input === "string" ? input : input.toString();
        if ((init?.method ?? "GET") === "DELETE") {
          return new Response(null, { status: 204 });
        }
        if (url.includes(`/api/v1/admin/releases/${RELEASE}/aliases`)) {
          listed += 1;
          return jsonResponse({
            items: listed === 1 ? [ALIAS] : [],
          });
        }
        throw new Error(`unexpected fetch: ${url}`);
      }),
    );
    const changed = vi.fn();
    renderWithProviders(
      <ReleaseAliasesPanel releaseId={RELEASE} denied={false} onChanged={changed} />,
    );

    expect(await screen.findByText("Legacy Release Name")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Remove" }));
    await userEvent.click(screen.getByRole("button", { name: "Remove alias" }));

    expect(
      await screen.findByText("No aliases are stored for this Release."),
    ).toBeInTheDocument();
    expect(changed).toHaveBeenCalled();
    expect(
      screen.getByText(/Alternate names let this Release appear/),
    ).toBeInTheDocument();
  });

  it("does not offer management without admin_catalog", () => {
    renderWithProviders(
      <ReleaseAliasesPanel releaseId={RELEASE} denied onChanged={vi.fn()} />,
    );
    expect(
      screen.getByText(
        /Managing Release aliases requires the server-issued admin_catalog/,
      ),
    ).toBeInTheDocument();
  });
});
