import { beforeEach, describe, expect, it } from "vitest";
import { screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { mockApi } from "../test/api";
import { jsonResponse, renderAt } from "../test/render";
import { resetOneTimeTokenCaptureForTests } from "../features/auth/one-time-token";

describe("account recovery", () => {
  beforeEach(() => {
    resetOneTimeTokenCaptureForTests();
    document.cookie = "melodee_csrf=csrf-token; Path=/";
  });

  it("requests a recovery link with neutral feedback", async () => {
    const { calls } = mockApi(async (url, init) => {
      if (url !== "/api/v1/auth/recovery") throw new Error(`unexpected ${url}`);
      expect(init?.method).toBe("POST");
      expect(JSON.parse(String(init?.body))).toEqual({
        email: "listener@example.test",
      });
      return jsonResponse({ status: "accepted" }, 202);
    });
    renderAt("/auth/recovery");
    await userEvent.type(
      await screen.findByLabelText(/Email address/i),
      "listener@example.test",
    );
    await userEvent.click(screen.getByRole("button", { name: "Send recovery link" }));
    expect(
      await screen.findByText(/If that address can recover an account/i),
    ).toBeInTheDocument();
    expect(calls).toHaveLength(1);
  });

  it("confirms recovery only on explicit action and states session invalidation", async () => {
    const { calls } = mockApi(async (url, init) => {
      if (url === "/api/v1/auth/contacts") return jsonResponse([]);
      if (url === "/api/v1/auth/identities") return jsonResponse([]);
      if (url === "/api/v1/auth/passkeys") return jsonResponse([]);
      if (url === "/api/v1/auth/sessions") return jsonResponse([]);
      if (url !== "/api/v1/auth/recovery/confirm") throw new Error(`unexpected ${url}`);
      expect(init?.method).toBe("POST");
      expect(JSON.parse(String(init?.body))).toEqual({ token: "recovery-token" });
      return jsonResponse({
        accountId: "11111111-1111-4111-8111-111111111111",
        rotateAtMillis: Date.now() + 900_000,
        sessionExpiresAtMillis: Date.now() + 86_400_000,
      });
    });
    renderAt("/auth/recovery/confirm?token=recovery-token");
    expect(
      await screen.findByText(/signs out every other Melodee session/i),
    ).toBeInTheDocument();
    expect(calls).toHaveLength(0);
    expect(window.location.search).toBe("");
    await userEvent.click(screen.getByRole("button", { name: "Recover my account" }));
    expect(await screen.findByText(/Account recovery completed/i)).toBeInTheDocument();
    expect(window.location.pathname).toBe("/auth/account");
    expect(
      calls.filter((call) => call.url === "/api/v1/auth/recovery/confirm"),
    ).toHaveLength(1);
  });

  it("reports an invalid recovery token without navigating", async () => {
    mockApi(async () =>
      jsonResponse({ error: { code: "unauthenticated", message: "raw" } }, 401),
    );
    renderAt("/auth/recovery/confirm?token=expired");
    await userEvent.click(
      await screen.findByRole("button", { name: "Recover my account" }),
    );
    const alerts = await screen.findAllByRole("alert");
    expect(
      alerts.some((alert) =>
        /invalid, expired or already used/i.test(alert.textContent ?? ""),
      ),
    ).toBe(true);
    expect(window.location.pathname).toBe("/auth/recovery/confirm");
  });

  it("requires a new link when the recovery token is missing", async () => {
    mockApi(async () => undefined);
    renderAt("/auth/recovery/confirm");
    expect(
      await screen.findByRole("button", { name: "Recover my account" }),
    ).toBeDisabled();
  });
});
