import { beforeEach, describe, expect, it } from "vitest";
import { screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { errorResponse, mockApi } from "../test/api";
import { jsonResponse, renderAt } from "../test/render";

const CHALLENGE = "a".repeat(64);

describe("installation bootstrap", () => {
  beforeEach(() => {
    document.cookie = "melodee_csrf=csrf-token; Path=/";
  });

  it("offers bootstrap only while a challenge is pending", async () => {
    mockApi(async () => undefined, { auth: { bootstrap: "complete" } });
    renderAt("/auth/bootstrap");
    expect(await screen.findByText(/already set up/i)).toBeInTheDocument();
    expect(screen.queryByLabelText(/Bootstrap challenge/i)).not.toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Go to sign in" })).toHaveAttribute(
      "href",
      "/auth/login",
    );
    expect(
      screen.getByRole("link", { name: "Review sign-in readiness" }),
    ).toHaveAttribute("href", "/auth/account");
  });

  it("explains mail and storage prerequisites before the owner signs out", async () => {
    mockApi(async () => undefined, {
      auth: {
        bootstrap: "pending",
        magicLink: { enabled: false },
        recovery: { enabled: false },
        passkey: { enabled: true, protectedStorageWritable: false },
      },
    });
    renderAt("/auth/bootstrap");
    expect(await screen.findByText("Before you sign out")).toBeInTheDocument();
    expect(screen.getByText(/Email delivery is not configured/i)).toBeInTheDocument();
    expect(
      screen.getByText(/no writable protected storage volume/i),
    ).toBeInTheDocument();
    expect(
      screen.getByText(/no universal bypass when every method is lost/i),
    ).toBeInTheDocument();
    expect(screen.getByLabelText(/Bootstrap challenge/i)).toBeInTheDocument();
  });

  it("explains the operator step when no challenge is pending", async () => {
    mockApi(async () => undefined, { auth: { bootstrap: "uninitialized" } });
    renderAt("/auth/bootstrap");
    expect(
      await screen.findByText(/must run the local Melodee installation setup command/i),
    ).toBeInTheDocument();
  });

  it("validates the challenge format before calling the API", async () => {
    const { calls } = mockApi(async () => undefined, {
      auth: { bootstrap: "pending" },
    });
    renderAt("/auth/bootstrap");
    await userEvent.type(await screen.findByLabelText(/Bootstrap challenge/i), "abc");
    await userEvent.click(screen.getByRole("button", { name: "Complete bootstrap" }));
    expect(await screen.findByText(/64-character hexadecimal/i)).toBeInTheDocument();
    expect(calls).toHaveLength(0);
  });

  it("consumes a pending challenge exactly once and enters the account", async () => {
    const { calls } = mockApi(
      async (url, init) => {
        if (url === "/api/v1/auth/bootstrap") {
          expect(init?.method).toBe("POST");
          expect(JSON.parse(String(init?.body))).toEqual({ code: CHALLENGE });
          return jsonResponse({
            accountId: "11111111-1111-4111-8111-111111111111",
            rotateAtMillis: Date.now() + 900_000,
            sessionExpiresAtMillis: Date.now() + 86_400_000,
          });
        }
        if (url === "/api/v1/auth/contacts") return jsonResponse([]);
        if (url === "/api/v1/auth/identities") return jsonResponse([]);
        if (url === "/api/v1/auth/passkeys") return jsonResponse([]);
        if (url === "/api/v1/auth/sessions") return jsonResponse([]);
        throw new Error(`unexpected ${url}`);
      },
      { auth: { bootstrap: "pending" } },
    );
    renderAt("/auth/bootstrap");
    await userEvent.type(
      await screen.findByLabelText(/Bootstrap challenge/i),
      CHALLENGE,
    );
    await userEvent.click(screen.getByRole("button", { name: "Complete bootstrap" }));
    expect(
      await screen.findByText(/Installation bootstrap completed/i),
    ).toBeInTheDocument();
    expect(window.location.pathname).toBe("/auth/account");
    expect(calls.filter((call) => call.url === "/api/v1/auth/bootstrap")).toHaveLength(
      1,
    );
  });

  it("does not claim success when the installation is already complete", async () => {
    mockApi(async () => errorResponse(409, "bootstrap_complete"), {
      auth: { bootstrap: "pending" },
    });
    renderAt("/auth/bootstrap");
    await userEvent.type(
      await screen.findByLabelText(/Bootstrap challenge/i),
      CHALLENGE,
    );
    await userEvent.click(screen.getByRole("button", { name: "Complete bootstrap" }));
    expect(await screen.findByText(/already set up/i)).toBeInTheDocument();
    expect(window.location.pathname).toBe("/auth/bootstrap");
    expect(screen.queryByLabelText(/Bootstrap challenge/i)).not.toBeInTheDocument();
    expect(
      screen.getByRole("link", { name: "Review sign-in readiness" }),
    ).toBeInTheDocument();
    expect(
      screen.queryByRole("button", { name: "Complete bootstrap" }),
    ).not.toBeInTheDocument();
  });
});
