import { afterEach, describe, expect, it, vi } from "vitest";
import { act, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { SessionProvider, useSession } from "./SessionProvider";
import { INVALIDATION_KEY } from "../../shared/session-protocol";
import { jsonResponse } from "../../test/http";

const AUTH_CAPABILITIES = {
  magicLink: { enabled: true },
  recovery: { enabled: true },
  passkey: { enabled: false, protectedStorageWritable: false },
  google: { enabled: false },
  browserSessions: true,
  bootstrap: "complete",
};

const SERVER_CAPABILITIES = {
  apiVersion: "1.0.1",
  serverVersion: "1.0.1",
  authentication: ["cookie"],
  maxPageSize: 100,
  maxArtworkBytes: 52_428_800,
  rangeStreaming: true,
  streamValidator: "strong",
  playPolicyRevision: 1,
  playMinimumPlayedMs: 30000,
  playMinimumFractionBasisPoints: 5000,
};

function installApi(options: { logout?: () => Promise<Response> | Response } = {}): {
  calls: string[];
  storageSnapshot: () => string;
} {
  const calls: string[] = [];
  const fetchMock = vi.fn(async (input: RequestInfo | URL) => {
    const url = typeof input === "string" ? input : input.toString();
    calls.push(url);
    if (url === "/api/v1/auth/capabilities") return jsonResponse(AUTH_CAPABILITIES);
    if (url === "/api/v1/capabilities") return jsonResponse(SERVER_CAPABILITIES);
    if (url === "/api/v1/auth/logout" && options.logout) {
      return options.logout();
    }
    if (url === "/api/v1/auth/refresh") {
      return jsonResponse(
        { error: { code: "unauthenticated", message: "no session" } },
        401,
      );
    }
    return jsonResponse({ error: { code: "not_found", message: "no" } }, 404);
  });
  vi.stubGlobal("fetch", fetchMock);
  return {
    calls,
    storageSnapshot: () => {
      const values: string[] = [];
      for (let index = 0; index < window.localStorage.length; index += 1) {
        const key = window.localStorage.key(index);
        if (key) values.push(`${key}=${window.localStorage.getItem(key) ?? ""}`);
      }
      return values.join("\n");
    },
  };
}

function Probe() {
  const session = useSession();
  return (
    <div>
      <span data-testid="session-state">{session.state}</span>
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

function dispatchInvalidation(at: number): void {
  const payload = JSON.stringify({ kind: "invalidated", reason: "signed-out", at });
  window.localStorage.setItem(INVALIDATION_KEY, payload);
  act(() => {
    window.dispatchEvent(
      new StorageEvent("storage", { key: INVALIDATION_KEY, newValue: payload }),
    );
  });
}

function dispatchRestore(): void {
  const event = new Event("pageshow");
  Object.defineProperty(event, "persisted", { value: true });
  act(() => {
    window.dispatchEvent(event);
  });
}

afterEach(() => {
  vi.unstubAllGlobals();
});

describe("cross-tab session invalidation", () => {
  it("clears protected session state when another same-origin tab signs out", async () => {
    installApi();
    renderSession();
    await authenticated();

    dispatchInvalidation(Date.now() + 1_000);

    await waitFor(() =>
      expect(screen.getByTestId("session-state")).toHaveTextContent("anonymous"),
    );
    const stored = JSON.stringify(window.localStorage);
    expect(stored).not.toMatch(/cookie|token|bearer|melodee_session/i);
  });

  it("invalidates before showing content when a suspended tab is restored", async () => {
    installApi();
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
    dispatchRestore();

    expect(screen.getByTestId("session-state")).toHaveTextContent("anonymous");
  });
});

describe("failed logout truthfulness", () => {
  it("clears local state and stays unconfirmed when the request never reaches the server", async () => {
    let reachable = false;
    const api = installApi({
      logout: () => {
        if (!reachable) throw new TypeError("network unreachable");
        return new Response(null, { status: 204 });
      },
    });
    renderSession();
    await authenticated();

    await userEvent.click(screen.getByRole("button", { name: "Sign out" }));
    await waitFor(() =>
      expect(screen.getByTestId("session-state")).toHaveTextContent("anonymous"),
    );
    expect(screen.getByTestId("unconfirmed")).toHaveTextContent("true");
    expect(api.calls.filter((url) => url === "/api/v1/auth/logout")).toHaveLength(1);

    // Restore connectivity and retry: now the server confirms the revocation.
    reachable = true;
    await userEvent.click(screen.getByRole("button", { name: "Sign out" }));
    await waitFor(() =>
      expect(screen.getByTestId("unconfirmed")).toHaveTextContent("false"),
    );
    expect(api.calls.filter((url) => url === "/api/v1/auth/logout")).toHaveLength(2);
  });

  it("treats a response lost after the server commit as already revoked on retry", async () => {
    let serverRevoked = false;
    let attempts = 0;
    installApi({
      logout: () => {
        attempts += 1;
        if (attempts === 1) {
          serverRevoked = true;
          throw new TypeError("the response was lost after the server committed");
        }
        // The family is gone, so the API now reports no active session.
        return jsonResponse({ error: { code: "unauthenticated", message: "no" } }, 401);
      },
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
});

describe("logout outcome contract", () => {
  it("does not report a confirmed revocation when the server rejects the request", async () => {
    installApi({
      logout: () =>
        jsonResponse({ error: { code: "internal_error", message: "no" } }, 500),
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
