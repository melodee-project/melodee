import { afterEach, describe, expect, it, vi } from "vitest";
import { act, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { errorResponse, mockApi } from "../../test/api";
import { jsonResponse } from "../../test/render";
import { SessionProvider } from "./SessionProvider";
import { useSession } from "./useSession";
import { INVALIDATION_KEY } from "../../shared/session-protocol";
import { useEffect } from "react";

function Probe() {
  const session = useSession();
  const ensureChecked = session.ensureChecked;
  useEffect(() => {
    void ensureChecked();
  }, [ensureChecked]);
  return (
    <div>
      <span data-testid="session-state">{session.state.status}</span>
      <span data-testid="unconfirmed">{String(session.signOutUnconfirmed)}</span>
      <button type="button" onClick={() => void session.signOut()}>
        Sign out
      </button>
    </div>
  );
}

function renderSession() {
  return render(
    <SessionProvider>
      <Probe />
    </SessionProvider>,
  );
}

async function authenticated(): Promise<void> {
  await waitFor(() =>
    expect(screen.getByTestId("session-state")).toHaveTextContent("authenticated"),
  );
}

afterEach(() => {
  vi.unstubAllGlobals();
});

describe("cross-tab invalidation", () => {
  it("clears a signed-in account session when another tab signs out", async () => {
    mockApi(async () => errorResponse(404, "not_found"));
    renderSession();
    await authenticated();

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

    await waitFor(() =>
      expect(screen.getByTestId("session-state")).toHaveTextContent("anonymous"),
    );
    expect(JSON.stringify(window.localStorage)).not.toMatch(
      /cookie|token|bearer|melodee_session/i,
    );
  });

  it("invalidates a bfcache-restored tab before private content is trusted", async () => {
    mockApi(async () => errorResponse(404, "not_found"));
    renderSession();
    await authenticated();

    window.localStorage.setItem(
      INVALIDATION_KEY,
      JSON.stringify({
        kind: "invalidated",
        reason: "expired",
        at: Date.now() + 1_000,
      }),
    );
    const event = new Event("pageshow");
    Object.defineProperty(event, "persisted", { value: true });
    act(() => {
      window.dispatchEvent(event);
    });

    expect(screen.getByTestId("session-state")).toHaveTextContent("anonymous");
  });
});

describe("failed logout truthfulness", () => {
  it("clears local state and reports unconfirmed when the request never reaches the server", async () => {
    let reachable = false;
    const calls: string[] = [];
    mockApi(async (url) => {
      calls.push(url);
      if (url === "/api/v1/auth/logout") {
        if (!reachable) throw new TypeError("network unreachable");
        return new Response(null, { status: 204 });
      }
      return errorResponse(404, "not_found");
    });
    renderSession();
    await authenticated();

    await userEvent.click(screen.getByRole("button", { name: "Sign out" }));
    await waitFor(() =>
      expect(screen.getByTestId("session-state")).toHaveTextContent("anonymous"),
    );
    expect(screen.getByTestId("unconfirmed")).toHaveTextContent("true");

    reachable = true;
    await userEvent.click(screen.getByRole("button", { name: "Sign out" }));
    await waitFor(() =>
      expect(screen.getByTestId("unconfirmed")).toHaveTextContent("false"),
    );
    expect(calls.filter((url) => url === "/api/v1/auth/logout")).toHaveLength(2);
  });

  it("treats a response lost after the server commit as already signed out on retry", async () => {
    let attempts = 0;
    let serverRevoked = false;
    mockApi(async (url) => {
      if (url === "/api/v1/auth/logout") {
        attempts += 1;
        if (attempts === 1) {
          serverRevoked = true;
          throw new TypeError("the response was lost after the server committed");
        }
        return errorResponse(401, "unauthenticated");
      }
      if (url === "/api/v1/auth/refresh") {
        return errorResponse(401, "unauthenticated");
      }
      return errorResponse(404, "not_found");
    });
    renderSession();
    await authenticated();

    await userEvent.click(screen.getByRole("button", { name: "Sign out" }));
    await waitFor(() =>
      expect(screen.getByTestId("session-state")).toHaveTextContent("anonymous"),
    );
    expect(serverRevoked).toBe(true);
    expect(screen.getByTestId("unconfirmed")).toHaveTextContent("true");

    await userEvent.click(screen.getByRole("button", { name: "Sign out" }));
    await waitFor(() =>
      expect(screen.getByTestId("unconfirmed")).toHaveTextContent("false"),
    );
    expect(attempts).toBe(2);
  });

  it("does not claim a confirmed revocation on a server error", async () => {
    mockApi(async (url) => {
      if (url === "/api/v1/auth/logout") {
        return jsonResponse({ error: { code: "internal_error", message: "no" } }, 500);
      }
      return errorResponse(404, "not_found");
    });
    renderSession();
    await authenticated();
    await userEvent.click(screen.getByRole("button", { name: "Sign out" }));
    await waitFor(() =>
      expect(screen.getByTestId("session-state")).toHaveTextContent("anonymous"),
    );
    expect(screen.getByTestId("unconfirmed")).toHaveTextContent("true");
  });
});
