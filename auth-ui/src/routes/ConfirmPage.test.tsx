import { beforeEach, describe, expect, it } from "vitest";
import { screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { mockApi } from "../test/api";
import { jsonResponse, renderAt } from "../test/render";
import { resetConfirmTokenCaptureForTests } from "../features/auth/confirm-token";

const SESSION = {
  accountId: "11111111-1111-4111-8111-111111111111",
  rotateAtMillis: Date.now() + 900_000,
  sessionExpiresAtMillis: Date.now() + 86_400_000,
};

describe("magic-link confirmation", () => {
  beforeEach(() => {
    resetConfirmTokenCaptureForTests();
    document.cookie = "melodee_csrf=csrf-token; Path=/";
  });

  it("does not consume the link on render, prefetch or revisiting", async () => {
    const { calls } = mockApi(async (url) => {
      throw new Error(`unexpected fetch: ${url}`);
    });
    renderAt("/auth/magic-links/confirm?token=one-time-secret");
    expect(
      await screen.findByRole("button", { name: "Sign in to Melodee" }),
    ).toBeEnabled();
    expect(calls).toHaveLength(0);
    expect(window.location.search).toBe("");
    expect(window.location.href).not.toContain("one-time-secret");
  });

  it("confirms once on explicit action and continues safely", async () => {
    const { calls } = mockApi(async (url, init) => {
      expect(url).toBe("/api/v1/auth/magic-links/confirm");
      expect(init?.method).toBe("POST");
      expect(init?.credentials).toBe("include");
      expect((init?.headers as Headers).get("X-CSRF-Token")).toBe("csrf-token");
      expect(JSON.parse(String(init?.body))).toEqual({
        token: "one-time-secret",
      });
      return jsonResponse({
        ...SESSION,
        token: "must-not-be-read",
      });
    });
    window.sessionStorage.setItem("melodee.auth.continuation", "/auth/device");
    renderAt("/auth/magic-links/confirm?token=one-time-secret");
    await userEvent.click(
      await screen.findByRole("button", { name: "Sign in to Melodee" }),
    );
    await waitFor(() => expect(window.location.pathname).toBe("/auth/device"));
    expect(calls).toHaveLength(1);
    expect(window.localStorage.length).toBe(0);
    expect(window.sessionStorage.getItem("melodee.auth.token")).toBeNull();
  });

  it("does not navigate when the link is invalid or expired", async () => {
    mockApi(async () =>
      jsonResponse({ error: { code: "unauthenticated", message: "raw detail" } }, 401),
    );
    renderAt("/auth/magic-links/confirm?token=expired");
    await userEvent.click(
      await screen.findByRole("button", { name: "Sign in to Melodee" }),
    );
    expect(await screen.findByRole("alert")).toHaveTextContent(
      /invalid, expired or already used/i,
    );
    expect(window.location.pathname).toBe("/auth/magic-links/confirm");
    expect(screen.queryByText("raw detail")).not.toBeInTheDocument();
  });

  it("requires a new link when the token is missing", async () => {
    mockApi(async () => undefined);
    renderAt("/auth/magic-links/confirm");
    expect(
      await screen.findByRole("button", { name: "Sign in to Melodee" }),
    ).toBeDisabled();
    expect(screen.getByRole("alert")).toHaveTextContent(/missing its token/i);
  });

  it("does not mint a second session on a double click", async () => {
    let resolveConfirm: (value: Response) => void = () => undefined;
    const { fetchMock } = mockApi(
      () =>
        new Promise<Response>((resolve) => {
          resolveConfirm = resolve;
        }),
    );
    renderAt("/auth/magic-links/confirm?token=one-time-secret");
    const button = await screen.findByRole("button", { name: "Sign in to Melodee" });
    await userEvent.click(button);
    await userEvent.click(button);
    const confirmCalls = fetchMock.mock.calls.filter(
      (call) => call[0] === "/api/v1/auth/magic-links/confirm",
    );
    expect(confirmCalls).toHaveLength(1);
    resolveConfirm(jsonResponse(SESSION));
    await waitFor(() => expect(window.location.pathname).toBe("/auth/account"));
  });
});
