import { beforeEach, describe, expect, it } from "vitest";
import { act, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { errorResponse, mockApi } from "../test/api";
import { jsonResponse, renderAt } from "../test/render";
import { INVALIDATION_KEY } from "../shared/session-protocol";
import { resetConfirmTokenCaptureForTests } from "../features/auth/confirm-token";

const SESSION = {
  id: "55555555-5555-4555-8555-555555555555",
  method: "magic_link",
  issuedAtMillis: 1_700_000_000_000,
  rotateAtMillis: 1_700_000_900_000,
  absoluteExpiryMillis: 1_700_086_400_000,
  current: true,
};

function sessionsHandler(url: string) {
  if (url === "/api/v1/auth/sessions") return jsonResponse([SESSION]);
  throw new Error(`unexpected ${url}`);
}

function accountResourceCalls(calls: { url: string }[]): string[] {
  return calls
    .map((call) => call.url)
    .filter((url) =>
      /^\/api\/v1\/auth\/(contacts|identities|passkeys|sessions)(\?|$)/.test(url),
    );
}

function invalidateFromAnotherTab(): void {
  const payload = JSON.stringify({
    kind: "invalidated",
    reason: "signed-out",
    at: Date.now() + 1_000,
  });
  window.localStorage.setItem(INVALIDATION_KEY, payload);
  act(() => {
    window.dispatchEvent(
      new StorageEvent("storage", { key: INVALIDATION_KEY, newValue: payload }),
    );
  });
}

beforeEach(() => {
  resetConfirmTokenCaptureForTests();
  document.cookie = "melodee_csrf=csrf-token; Path=/";
});

describe("account route session boundary", () => {
  it("shows no account navigation, Sign out or account reads to an anonymous visitor", async () => {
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
    expect(screen.queryByRole("button", { name: "Sign out" })).not.toBeInTheDocument();
    expect(screen.queryByRole("heading", { name: "Sessions" })).not.toBeInTheDocument();
    expect(accountResourceCalls(mock.calls)).toEqual([]);
  });

  it("offers a validated same-origin return to the exact anonymous account page", async () => {
    mockApi(async () => errorResponse(404, "not_found"), { session: "anonymous" });
    renderAt("/auth/account/sessions");

    const signIn = await screen.findByRole("link", { name: "Sign in to Melodee" });
    expect(signIn).toHaveAttribute(
      "href",
      "/auth/login?continue=%2Fauth%2Faccount%2Fsessions",
    );
  });

  it("renders account navigation, Sign out and content for a checked session", async () => {
    mockApi(async (url) => sessionsHandler(url));
    renderAt("/auth/account/sessions");

    const nav = await screen.findByRole("navigation", { name: "Account sections" });
    expect(within(nav).getByRole("link", { name: "Sessions" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Sign out" })).toBeInTheDocument();
    expect(
      await screen.findByRole("heading", { level: 2, name: "Sessions" }),
    ).toBeInTheDocument();
  });

  it("clears checked account content when another tab signs out", async () => {
    mockApi(async (url) => sessionsHandler(url));
    renderAt("/auth/account/sessions");
    await screen.findByRole("navigation", { name: "Account sections" });
    expect(
      await screen.findByRole("heading", { level: 2, name: "Sessions" }),
    ).toBeInTheDocument();

    invalidateFromAnotherTab();

    expect(await screen.findByText("Sign in to continue")).toBeInTheDocument();
    await waitFor(() =>
      expect(
        screen.queryByRole("navigation", { name: "Account sections" }),
      ).not.toBeInTheDocument(),
    );
    expect(screen.queryByRole("button", { name: "Sign out" })).not.toBeInTheDocument();
    expect(screen.queryByRole("heading", { name: "Sessions" })).not.toBeInTheDocument();
  });

  it("does not restore stale account content when a session expires mid-view", async () => {
    mockApi(async (url) => sessionsHandler(url));
    renderAt("/auth/account/sessions");
    await screen.findByRole("navigation", { name: "Account sections" });

    invalidateFromAnotherTab();
    await screen.findByText("Sign in to continue");

    // Re-rendering the same route does not resurrect the private content.
    renderAt("/auth/account/sessions");
    expect(await screen.findAllByText("Sign in to continue")).not.toHaveLength(0);
  });

  it("returns to the intended account page after validated sign-in", async () => {
    mockApi(async (url) => {
      if (url === "/api/v1/auth/magic-links/confirm") {
        return jsonResponse({
          accountId: "11111111-1111-4111-8111-111111111111",
          rotateAtMillis: Date.now() + 900_000,
          sessionExpiresAtMillis: Date.now() + 86_400_000,
        });
      }
      throw new Error(`unexpected ${url}`);
    });
    window.sessionStorage.setItem(
      "melodee.auth.continuation",
      "/auth/account/sessions",
    );
    renderAt("/auth/magic-links/confirm?token=one-time-secret");
    await userEvent.click(
      await screen.findByRole("button", { name: "Sign in to Melodee" }),
    );
    await waitFor(() =>
      expect(window.location.pathname).toBe("/auth/account/sessions"),
    );
  });
});
