import { beforeEach, describe, expect, it } from "vitest";
import { screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { errorResponse, mockApi } from "../test/api";
import { jsonResponse, renderAt } from "../test/render";

const TOKEN = "a".repeat(64);
const ACCOUNT_ID = "11111111-1111-4111-8111-111111111111";
const SESSION = {
  accountId: ACCOUNT_ID,
  rotateAtMillis: Date.now() + 900_000,
  sessionExpiresAtMillis: Date.now() + 86_400_000,
};
const PRINCIPAL = {
  accountId: ACCOUNT_ID,
  displayName: "New listener",
  status: "active",
  capabilities: ["admin_jobs"],
  automationScopes: null,
  authenticatedAtMillis: Date.now(),
};

function acceptHandler(overrides: { status?: number } = {}) {
  return async (url: string, init?: RequestInit) => {
    if (url === "/api/v1/auth/invitations/accept") {
      expect(init?.method).toBe("POST");
      return overrides.status
        ? errorResponse(overrides.status, "invalid_invitation", "raw detail")
        : jsonResponse(SESSION);
    }
    if (url === "/api/v1/auth/principal") return jsonResponse(PRINCIPAL);
    throw new Error(`unexpected ${url}`);
  };
}

describe("invitation acceptance", () => {
  beforeEach(() => {
    document.cookie = "melodee_csrf=csrf-token; Path=/";
  });

  it("does not consume the token on render and only accepts on explicit action", async () => {
    const { calls } = mockApi(acceptHandler(), {
      principal: { displayName: "New listener", capabilities: ["admin_jobs"] },
    });
    renderAt(`/auth/invite?token=${TOKEN}`);
    expect(
      await screen.findByRole("heading", { name: "Accept your Melodee invitation" }),
    ).toBeInTheDocument();
    expect(
      calls.filter((call) => call.url === "/api/v1/auth/invitations/accept"),
    ).toHaveLength(0);
    const accept = screen.getByRole("button", { name: "Accept invitation" });
    await userEvent.click(accept);
    expect(await screen.findByText("Invitation accepted")).toBeInTheDocument();
    expect(
      await screen.findByText(/You are signed in as New listener/i),
    ).toBeInTheDocument();
    const acceptCalls = calls.filter(
      (call) => call.url === "/api/v1/auth/invitations/accept",
    );
    expect(acceptCalls).toHaveLength(1);
    expect(JSON.parse(String(acceptCalls[0]?.init?.body))).toEqual({ token: TOKEN });
    expect(window.location.pathname).toBe("/auth/invite");
    expect(window.location.search).toBe("?accepted=1");
    expect(window.location.href).not.toContain(TOKEN);
  });

  it("accepts a token supplied in the path route", async () => {
    const { calls } = mockApi(acceptHandler());
    renderAt(`/auth/invite/${TOKEN}`);
    await userEvent.click(
      await screen.findByRole("button", { name: "Accept invitation" }),
    );
    expect(await screen.findByText("Invitation accepted")).toBeInTheDocument();
    expect(
      calls.filter((call) => call.url === "/api/v1/auth/invitations/accept"),
    ).toHaveLength(1);
  });

  it("rejects a token with the wrong shape without contacting the server", async () => {
    const { calls } = mockApi(acceptHandler());
    renderAt("/auth/invite?token=not-a-token");
    expect(
      await screen.findByText(/does not have the expected format/i),
    ).toBeInTheDocument();
    expect(calls).toHaveLength(0);
    expect(
      screen.queryByRole("button", { name: "Accept invitation" }),
    ).not.toBeInTheDocument();
  });

  it("explains a missing token without consuming anything", async () => {
    const { calls } = mockApi(acceptHandler());
    renderAt("/auth/invite");
    expect(
      await screen.findByText(/needs a one-time invitation token/i),
    ).toBeInTheDocument();
    expect(calls).toHaveLength(0);
  });

  it("uses one non-enumerating state for invalid, expired, consumed or cancelled tokens", async () => {
    const { calls } = mockApi(acceptHandler({ status: 401 }));
    renderAt(`/auth/invite?token=${TOKEN}`);
    await userEvent.click(
      await screen.findByRole("button", { name: "Accept invitation" }),
    );
    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent(
      /invalid, expired, already used, or was cancelled/i,
    );
    expect(alert).toHaveTextContent(/Nothing was accepted/i);
    expect(alert).not.toHaveTextContent(/raw detail/i);
    expect(screen.queryByText("Invitation accepted")).not.toBeInTheDocument();
    expect(window.location.search).toContain(`token=${TOKEN}`);
    expect(calls.some((call) => call.url === "/api/v1/auth/principal")).toBe(false);
  });

  it("distinguishes temporary unavailability and allows a retry", async () => {
    const { calls } = mockApi(acceptHandler({ status: 503 }));
    renderAt(`/auth/invite?token=${TOKEN}`);
    await userEvent.click(
      await screen.findByRole("button", { name: "Accept invitation" }),
    );
    expect(await screen.findByText(/temporarily unavailable/i)).toBeInTheDocument();
    expect(screen.getByText(/has not been consumed/i)).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Accept invitation" })).toBeEnabled();
    expect(
      calls.filter((call) => call.url === "/api/v1/auth/invitations/accept"),
    ).toHaveLength(1);
  });

  it("prevents duplicate acceptance submission", async () => {
    let resolveAccept: (value: Response) => void = () => undefined;
    const { calls } = mockApi((url) => {
      if (url === "/api/v1/auth/invitations/accept") {
        return new Promise<Response>((resolve) => {
          resolveAccept = resolve;
        });
      }
      if (url === "/api/v1/auth/principal") return jsonResponse(PRINCIPAL);
      throw new Error(`unexpected ${url}`);
    });
    renderAt(`/auth/invite?token=${TOKEN}`);
    const accept = await screen.findByRole("button", { name: "Accept invitation" });
    await userEvent.click(accept);
    await userEvent.click(accept);
    expect(
      calls.filter((call) => call.url === "/api/v1/auth/invitations/accept"),
    ).toHaveLength(1);
    resolveAccept(jsonResponse(SESSION));
    expect(await screen.findByText("Invitation accepted")).toBeInTheDocument();
  });

  it("does not consume again when reloading the accepted state", async () => {
    const first = mockApi(acceptHandler());
    const rendered = renderAt(`/auth/invite?token=${TOKEN}`);
    await userEvent.click(
      await screen.findByRole("button", { name: "Accept invitation" }),
    );
    await screen.findByText("Invitation accepted");
    rendered.unmount();
    first.fetchMock.mockClear();

    const reload = mockApi(acceptHandler());
    renderAt("/auth/invite?accepted=1");
    expect(await screen.findByText("Invitation accepted")).toBeInTheDocument();
    expect(
      reload.calls.filter((call) => call.url === "/api/v1/auth/invitations/accept"),
    ).toHaveLength(0);
  });

  it("never claims acceptance without a session", async () => {
    mockApi(
      async () => {
        throw new Error("unexpected");
      },
      { session: "anonymous" },
    );
    renderAt("/auth/invite?accepted=1");
    expect(
      await screen.findByText(/No active Melodee session was found/i),
    ).toBeInTheDocument();
    expect(screen.queryByText("Invitation accepted")).not.toBeInTheDocument();
  });

  it("shows the accepted account capabilities and durable-method guidance", async () => {
    mockApi(
      async () => {
        throw new Error("unexpected");
      },
      { principal: { displayName: "New listener", capabilities: ["admin_jobs"] } },
    );
    renderAt("/auth/invite?accepted=1");
    expect(
      await screen.findByText(/You are signed in as New listener/i),
    ).toBeInTheDocument();
    expect(screen.getByText(/Manage jobs/i)).toBeInTheDocument();
    expect(screen.getByText("admin_jobs")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Add a verified email" })).toHaveAttribute(
      "href",
      "/auth/account/contacts",
    );
    expect(screen.getByRole("link", { name: "Add a passkey" })).toHaveAttribute(
      "href",
      "/auth/account/passkeys",
    );
    expect(
      screen.getByRole("link", { name: "Continue to your account" }),
    ).toHaveAttribute("href", "/auth/account");
  });

  it("offers only durable methods the server reports enabled", async () => {
    mockApi(
      async () => {
        throw new Error("unexpected");
      },
      {
        auth: {
          magicLink: { enabled: false },
          recovery: { enabled: false },
          passkey: { enabled: false },
        },
        principal: { displayName: "New listener" },
      },
    );
    renderAt("/auth/invite?accepted=1");
    await screen.findByText(/You are signed in as New listener/i);
    expect(
      screen.queryByRole("link", { name: "Add a verified email" }),
    ).not.toBeInTheDocument();
    expect(
      screen.queryByRole("link", { name: "Add a passkey" }),
    ).not.toBeInTheDocument();
    expect(
      screen.getByText(/until the operator configures email delivery/i),
    ).toBeInTheDocument();
    expect(
      screen.getByText(/until the operator configures WebAuthn/i),
    ).toBeInTheDocument();
    expect(
      screen.getByRole("link", { name: "Continue to your account" }),
    ).toBeInTheDocument();
  });

  it("retries loading the accepted account without consuming the token again", async () => {
    const { calls } = mockApi(
      async () => {
        throw new Error("unexpected");
      },
      {
        principal: { displayName: "New listener" },
        failPrincipalTimes: 1,
      },
    );
    renderAt("/auth/invite?accepted=1");
    await userEvent.click(await screen.findByRole("button", { name: "Try again" }));
    expect(
      await screen.findByText(/You are signed in as New listener/i),
    ).toBeInTheDocument();
    expect(
      calls.filter((call) => call.url === "/api/v1/auth/invitations/accept"),
    ).toHaveLength(0);
  });
});
