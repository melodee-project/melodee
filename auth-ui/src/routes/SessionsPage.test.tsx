import { beforeEach, describe, expect, it } from "vitest";
import { screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { mockApi } from "../test/api";
import { emptyResponse, jsonResponse, renderAt } from "../test/render";

const CURRENT = {
  id: "55555555-5555-4555-8555-555555555555",
  method: "magic_link",
  issuedAtMillis: 1_700_000_000_000,
  rotateAtMillis: 1_700_000_900_000,
  absoluteExpiryMillis: 1_700_086_400_000,
  current: true,
};
const OTHER = {
  id: "66666666-6666-4666-8666-666666666666",
  method: "google",
  issuedAtMillis: 1_700_000_100_000,
  rotateAtMillis: 1_700_000_900_000,
  absoluteExpiryMillis: 1_700_086_400_000,
  current: false,
};

describe("sessions", () => {
  beforeEach(() => {
    document.cookie = "melodee_csrf=csrf-token; Path=/";
  });

  it("identifies the current session and offers revocation only for others", async () => {
    mockApi(async (url) => {
      if (url === "/api/v1/auth/sessions") return jsonResponse([CURRENT, OTHER]);
      throw new Error(`unexpected ${url}`);
    });
    renderAt("/auth/account/sessions");
    expect(await screen.findByText("magic_link")).toBeInTheDocument();
    expect(screen.getByText("google")).toBeInTheDocument();
    expect(screen.getByText("This browser")).toBeInTheDocument();
    expect(screen.getAllByRole("button", { name: "Revoke" })).toHaveLength(1);
    expect(screen.getByText("Use Sign out")).toBeInTheDocument();
  });

  it("revokes one other session only after confirmation", async () => {
    let listCount = 0;
    const { calls } = mockApi(async (url, init) => {
      if (url === "/api/v1/auth/sessions" && (init?.method ?? "GET") === "GET") {
        listCount += 1;
        return jsonResponse(listCount === 1 ? [CURRENT, OTHER] : [CURRENT]);
      }
      if (url === `/api/v1/auth/sessions/${OTHER.id}`) {
        expect(init?.method).toBe("DELETE");
        return emptyResponse(204);
      }
      throw new Error(`unexpected ${url}`);
    });
    renderAt("/auth/account/sessions");
    await screen.findByText("google");
    await userEvent.click(screen.getByRole("button", { name: "Revoke" }));
    expect(await screen.findByText("Revoke this session?")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Revoke session" }));
    expect(await screen.findByText(/Session revoked/i)).toBeInTheDocument();
    expect(screen.queryByText("google")).not.toBeInTheDocument();
    expect(calls.filter((call) => call.init?.method === "DELETE")).toHaveLength(1);
  });

  it("revokes other sessions while keeping this browser signed in", async () => {
    const { calls } = mockApi(async (url, init) => {
      if (url === "/api/v1/auth/sessions" && (init?.method ?? "GET") === "GET") {
        return jsonResponse([CURRENT, OTHER]);
      }
      if (url === "/api/v1/auth/sessions" && init?.method === "DELETE") {
        return jsonResponse({ revoked: 1 });
      }
      throw new Error(`unexpected ${url}`);
    });
    renderAt("/auth/account/sessions");
    await screen.findByText("google");
    await userEvent.click(
      screen.getByRole("button", { name: "Sign out other sessions" }),
    );
    const dialog = await screen.findByRole("dialog");
    expect(within(dialog).getByText("Sign out other sessions?")).toBeInTheDocument();
    await userEvent.click(
      within(dialog).getByRole("button", { name: "Sign out other sessions" }),
    );
    expect(await screen.findByText(/1 other session revoked/i)).toBeInTheDocument();
    expect(calls.filter((call) => call.init?.method === "DELETE")).toHaveLength(1);
  });

  it("handles a 204 revocation response without inventing a count", async () => {
    mockApi(async (url, init) => {
      if (url === "/api/v1/auth/sessions" && (init?.method ?? "GET") === "GET") {
        return jsonResponse([CURRENT, OTHER]);
      }
      if (url === "/api/v1/auth/sessions" && init?.method === "DELETE") {
        return emptyResponse(204);
      }
      throw new Error(`unexpected ${url}`);
    });
    renderAt("/auth/account/sessions");
    await screen.findByText("google");
    await userEvent.click(
      screen.getByRole("button", { name: "Sign out other sessions" }),
    );
    const dialog = await screen.findByRole("dialog");
    await userEvent.click(
      within(dialog).getByRole("button", { name: "Sign out other sessions" }),
    );
    expect(
      await screen.findByText(/No other active sessions were found/i),
    ).toBeInTheDocument();
  });

  it("requires sign-in and reads no sessions when the session is absent", async () => {
    const mock = mockApi(
      async (url) => {
        throw new Error(`unexpected account read: ${url}`);
      },
      { session: "anonymous" },
    );
    renderAt("/auth/account/sessions");
    expect(await screen.findByText("Sign in to continue")).toBeInTheDocument();
    expect(
      screen.queryByRole("navigation", { name: "Account sections" }),
    ).not.toBeInTheDocument();
    expect(mock.calls.some((call) => call.url === "/api/v1/auth/sessions")).toBe(false);
  });
});
