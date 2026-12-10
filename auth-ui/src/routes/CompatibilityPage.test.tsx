import { beforeEach, describe, expect, it } from "vitest";
import { screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { errorResponse, mockApi } from "../test/api";
import { emptyResponse, jsonResponse, renderAt } from "../test/render";

const CREDENTIAL = {
  id: "99999999-9999-4999-8999-999999999999",
  protocol: "subsonic",
  label: "Living room speaker",
  createdAtMillis: 1_700_000_000_000,
  lastUsedMillis: null,
  revoked: false,
};
const CREATED = {
  id: "aaaaaaaa-1111-4111-8111-111111111111",
  protocol: "jellyfin",
  label: "Phone",
  username: "listener",
  secret: "compat-secret-value-must-not-persist",
  createdAtMillis: 1_700_000_100_000,
};

describe("compatibility credentials", () => {
  beforeEach(() => {
    document.cookie = "melodee_csrf=csrf-token; Path=/";
  });

  it("lists credentials and protocol labels", async () => {
    mockApi(async (url) => {
      if (url === "/api/v1/auth/compatibility-credentials") {
        return jsonResponse({ items: [CREDENTIAL] });
      }
      throw new Error(`unexpected ${url}`);
    });
    renderAt("/auth/account/compatibility");
    expect(await screen.findByText("Living room speaker")).toBeInTheDocument();
    expect(screen.getAllByText("OpenSubsonic").length).toBeGreaterThan(0);
    expect(screen.getByText("Active")).toBeInTheDocument();
  });

  it("filters by protocol and reloads the inventory", async () => {
    const { calls } = mockApi(async (url) => {
      if (url.startsWith("/api/v1/auth/compatibility-credentials?")) {
        return jsonResponse({ items: [] });
      }
      if (url === "/api/v1/auth/compatibility-credentials") {
        return jsonResponse({ items: [CREDENTIAL] });
      }
      throw new Error(`unexpected ${url}`);
    });
    renderAt("/auth/account/compatibility");
    await screen.findByText("Living room speaker");
    await userEvent.click(screen.getByRole("radio", { name: "Jellyfin" }));
    expect(
      await screen.findByText(/No compatibility credentials/i),
    ).toBeInTheDocument();
    expect(
      calls.some(
        (call) =>
          call.url === "/api/v1/auth/compatibility-credentials?protocol=jellyfin",
      ),
    ).toBe(true);
  });

  it("creates a credential and reveals username and secret once", async () => {
    let listCount = 0;
    const { calls } = mockApi(async (url, init) => {
      if (
        url === "/api/v1/auth/compatibility-credentials" &&
        (init?.method ?? "GET") === "GET"
      ) {
        listCount += 1;
        return jsonResponse({ items: listCount === 1 ? [] : [CREDENTIAL] });
      }
      if (url === "/api/v1/auth/compatibility-credentials" && init?.method === "POST") {
        expect(JSON.parse(String(init.body))).toEqual({
          protocol: "jellyfin",
          label: "Phone",
        });
        return jsonResponse(CREATED, 201);
      }
      throw new Error(`unexpected ${url}`);
    });
    renderAt("/auth/account/compatibility");
    await screen.findByText(/No compatibility credentials/i);
    const protocolSelect = screen.getByRole("combobox", { name: /^Protocol/ });
    await userEvent.click(protocolSelect);
    await userEvent.keyboard("{ArrowDown}{Enter}");
    await userEvent.type(screen.getByLabelText(/^Device label/), "Phone");
    await userEvent.click(screen.getByRole("button", { name: "Create credential" }));
    const dialog = await screen.findByRole("dialog");
    expect(within(dialog).getByDisplayValue(CREATED.username)).toBeInTheDocument();
    expect(within(dialog).getByDisplayValue(CREATED.secret)).toBeInTheDocument();
    await userEvent.click(within(dialog).getByRole("button", { name: "Done" }));
    expect(screen.queryByText(CREATED.secret)).not.toBeInTheDocument();
    expect(window.localStorage.length).toBe(0);
    expect(
      calls.filter((call) => call.url.includes("compatibility-credentials")),
    ).toHaveLength(3);
  });

  it("revokes a compatibility credential explicitly", async () => {
    let listCount = 0;
    mockApi(async (url, init) => {
      if (
        url === "/api/v1/auth/compatibility-credentials" &&
        (init?.method ?? "GET") === "GET"
      ) {
        listCount += 1;
        return jsonResponse({
          items: listCount === 1 ? [CREDENTIAL] : [{ ...CREDENTIAL, revoked: true }],
        });
      }
      if (url === `/api/v1/auth/compatibility-credentials/${CREDENTIAL.id}`) {
        return emptyResponse(204);
      }
      throw new Error(`unexpected ${url}`);
    });
    renderAt("/auth/account/compatibility");
    await screen.findByText("Living room speaker");
    await userEvent.click(screen.getByRole("button", { name: "Revoke" }));
    expect(
      await screen.findByText("Revoke this compatibility credential?"),
    ).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Revoke credential" }));
    expect(await screen.findByText(/credential revoked/i)).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Revoke" })).not.toBeInTheDocument();
  });

  it("requires sign-in when the session is absent", async () => {
    mockApi(async (url) => {
      if (url === "/api/v1/auth/refresh") return errorResponse(401, "unauthenticated");
      return errorResponse(401, "unauthenticated");
    });
    renderAt("/auth/account/compatibility");
    expect(await screen.findByText("Sign in to continue")).toBeInTheDocument();
  });
});
