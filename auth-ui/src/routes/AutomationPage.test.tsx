import { beforeEach, describe, expect, it } from "vitest";
import { screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { errorResponse, mockApi } from "../test/api";
import { emptyResponse, jsonResponse, renderAt } from "../test/render";
import { AUTOMATION_SCOPES } from "../api/schemas";
import { describeScope } from "../features/device/scopes";

const TOKEN = {
  id: "77777777-7777-4777-8777-777777777777",
  name: "Nightly report",
  purpose: "Runs the library report",
  scopes: ["catalog.read", "reporting.read"],
  expiresAtMillis: Date.now() + 86_400_000,
  revoked: false,
  lastUsedAtMillis: null,
};
const ISSUED = {
  id: "88888888-8888-4888-8888-888888888888",
  token: "issued-secret-value-that-must-not-persist",
  scopes: ["catalog.read"],
  expiresAtMillis: Date.now() + 86_400_000,
};

describe("automation credentials", () => {
  beforeEach(() => {
    document.cookie = "melodee_csrf=csrf-token; Path=/";
  });

  it("lists metadata only, never the secret", async () => {
    mockApi(async (url) => {
      if (url === "/api/v1/auth/automation-tokens") return jsonResponse([TOKEN]);
      throw new Error(`unexpected ${url}`);
    });
    renderAt("/auth/account/automation");
    expect(await screen.findByText("Nightly report")).toBeInTheDocument();
    expect(screen.getByText("Runs the library report")).toBeInTheDocument();
    expect(screen.getAllByText("catalog.read").length).toBeGreaterThan(0);
    expect(screen.getAllByText("reporting.read").length).toBeGreaterThan(0);
    expect(screen.getByText("Active")).toBeInTheDocument();
    expect(screen.queryByText(ISSUED.token)).not.toBeInTheDocument();
  });

  it("offers every supported scope as a human outcome with its exact identifier", async () => {
    mockApi(async (url) => {
      if (url === "/api/v1/auth/automation-tokens") return jsonResponse([]);
      throw new Error(`unexpected ${url}`);
    });
    renderAt("/auth/account/automation");
    await screen.findByText(/No automation credentials/i);
    for (const scope of AUTOMATION_SCOPES) {
      const detail = describeScope(scope);
      if (!detail) throw new Error(`missing reviewed scope ${scope}`);
      expect(screen.getByText(scope)).toBeInTheDocument();
      expect(screen.getByText(new RegExp(detail.label))).toBeInTheDocument();
      expect(screen.getByText(detail.description)).toBeInTheDocument();
    }
    expect(AUTOMATION_SCOPES).toHaveLength(12);
  });

  it("creates a least-privilege credential and reveals the secret exactly once", async () => {
    let listCount = 0;
    let issuedBody: unknown;
    const { calls } = mockApi(async (url, init) => {
      if (
        url === "/api/v1/auth/automation-tokens" &&
        (init?.method ?? "GET") === "GET"
      ) {
        listCount += 1;
        return jsonResponse(listCount === 1 ? [] : [TOKEN]);
      }
      if (url === "/api/v1/auth/automation-tokens" && init?.method === "POST") {
        issuedBody = JSON.parse(String(init.body));
        return jsonResponse(ISSUED, 201);
      }
      throw new Error(`unexpected ${url}`);
    });
    renderAt("/auth/account/automation");
    await screen.findByText(/No automation credentials/i);
    await userEvent.type(screen.getByLabelText(/^Name/), "Nightly report");
    await userEvent.type(screen.getByLabelText(/^Purpose/), "Runs the library report");
    await userEvent.click(screen.getByRole("button", { name: "Create credential" }));
    const dialog = await screen.findByRole("dialog");
    expect(within(dialog).getByDisplayValue(ISSUED.token)).toBeInTheDocument();
    expect(issuedBody).toMatchObject({
      name: "Nightly report",
      purpose: "Runs the library report",
      scopes: ["catalog.read"],
    });
    expect((issuedBody as { expiresAtMillis: number }).expiresAtMillis).toBeGreaterThan(
      Date.now(),
    );
    await userEvent.click(within(dialog).getByRole("button", { name: "Done" }));
    expect(screen.queryByText(ISSUED.token)).not.toBeInTheDocument();
    expect(window.localStorage.length).toBe(0);
    expect(window.sessionStorage.getItem(ISSUED.token)).toBeNull();
    expect(calls.filter((call) => call.url.includes("automation-tokens"))).toHaveLength(
      3,
    );
  });

  it("refuses to create a credential with no scope", async () => {
    const { calls } = mockApi(async (url) => {
      if (url === "/api/v1/auth/automation-tokens") return jsonResponse([]);
      throw new Error(`unexpected ${url}`);
    });
    renderAt("/auth/account/automation");
    await screen.findByText(/No automation credentials/i);
    await userEvent.type(screen.getByLabelText(/^Name/), "No scopes");
    await userEvent.type(screen.getByLabelText(/^Purpose/), "Nothing useful");
    await userEvent.click(screen.getByLabelText(/catalog\.read/i));
    await userEvent.click(screen.getByRole("button", { name: "Create credential" }));
    expect(await screen.findByRole("alert")).toHaveTextContent(/at least one scope/i);
    expect(calls.filter((call) => call.init?.method === "POST")).toHaveLength(0);
  });

  it("uses an explicit recent-auth step-up before issuing", async () => {
    mockApi(async (url, init) => {
      if (
        url === "/api/v1/auth/automation-tokens" &&
        (init?.method ?? "GET") === "GET"
      ) {
        return jsonResponse([]);
      }
      return errorResponse(403, "reauthentication_required");
    });
    renderAt("/auth/account/automation");
    await screen.findByText(/No automation credentials/i);
    await userEvent.type(screen.getByLabelText(/^Name/), "Nightly report");
    await userEvent.type(screen.getByLabelText(/^Purpose/), "Runs the library report");
    await userEvent.click(screen.getByRole("button", { name: "Create credential" }));
    expect(await screen.findByText("Confirm it's you")).toBeInTheDocument();
    expect(screen.queryByDisplayValue(ISSUED.token)).not.toBeInTheDocument();
  });

  it("revokes a credential after explicit confirmation", async () => {
    let listCount = 0;
    mockApi(async (url, init) => {
      if (
        url === "/api/v1/auth/automation-tokens" &&
        (init?.method ?? "GET") === "GET"
      ) {
        listCount += 1;
        return jsonResponse(listCount === 1 ? [TOKEN] : [{ ...TOKEN, revoked: true }]);
      }
      if (url === `/api/v1/auth/automation-tokens/${TOKEN.id}`) {
        return emptyResponse(204);
      }
      throw new Error(`unexpected ${url}`);
    });
    renderAt("/auth/account/automation");
    await screen.findByText("Nightly report");
    await userEvent.click(screen.getByRole("button", { name: "Revoke" }));
    expect(await screen.findByText("Revoke this credential?")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Revoke credential" }));
    expect(await screen.findByText(/credential revoked/i)).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Revoke" })).not.toBeInTheDocument();
  });

  it("requires sign-in when the session is absent", async () => {
    mockApi(async (url) => {
      if (url === "/api/v1/auth/refresh") return errorResponse(401, "unauthenticated");
      return errorResponse(401, "unauthenticated");
    });
    renderAt("/auth/account/automation");
    expect(await screen.findByText("Sign in to continue")).toBeInTheDocument();
  });
});
