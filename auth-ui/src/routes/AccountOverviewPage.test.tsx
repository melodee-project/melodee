import { beforeEach, describe, expect, it } from "vitest";
import { screen, within } from "@testing-library/react";
import { errorResponse, mockApi } from "../test/api";
import { jsonResponse, renderAt } from "../test/render";

const CONTACT = {
  id: "33333333-3333-4333-8333-333333333333",
  email: "listener@example.test",
  verified: true,
};
const SESSION = {
  id: "55555555-5555-4555-8555-555555555555",
  method: "magic_link",
  issuedAtMillis: 1_700_000_000_000,
  rotateAtMillis: 1_700_000_900_000,
  absoluteExpiryMillis: 1_700_086_400_000,
  current: true,
};

function overviewHandler(
  overrides: {
    contacts?: unknown[];
    identities?: unknown[];
    passkeys?: unknown[];
    sessions?: unknown[];
  } = {},
) {
  return async (url: string) => {
    if (url === "/api/v1/auth/contacts") {
      return jsonResponse(overrides.contacts ?? [CONTACT]);
    }
    if (url === "/api/v1/auth/identities") {
      return jsonResponse(overrides.identities ?? []);
    }
    if (url === "/api/v1/auth/passkeys") {
      return jsonResponse(overrides.passkeys ?? []);
    }
    if (url === "/api/v1/auth/sessions") {
      return jsonResponse(overrides.sessions ?? [SESSION]);
    }
    throw new Error(`unexpected ${url}`);
  };
}

describe("account overview", () => {
  beforeEach(() => {
    document.cookie = "melodee_csrf=csrf-token; Path=/";
  });

  it("summarises real server data without inventing a display name", async () => {
    mockApi(overviewHandler());
    renderAt("/auth/account");
    const main = await screen.findByRole("main");
    expect(within(main).getByText(/verified email address/i)).toBeInTheDocument();
    expect(within(main).getByText(/passkeys registered/i)).toBeInTheDocument();
    expect(within(main).getAllByText(/linked identities/i).length).toBeGreaterThan(0);
    expect(within(main).getByText(/signed in with magic_link/i)).toBeInTheDocument();
    expect(within(main).getByRole("heading", { name: "Sessions" })).toBeInTheDocument();
    expect(screen.queryByText(/welcome/i)).not.toBeInTheDocument();
  });

  it("warns when the account has no usable sign-in method", async () => {
    mockApi(
      overviewHandler({
        contacts: [{ ...CONTACT, verified: false }],
        sessions: [],
      }),
    );
    renderAt("/auth/account");
    expect(
      await screen.findByText(/no verified contact, passkey or linked identity/i),
    ).toBeInTheDocument();
  });

  it("shows recovery completion context", async () => {
    mockApi(overviewHandler());
    renderAt("/auth/account?recovered=1");
    expect(await screen.findByText(/Account recovery completed/i)).toBeInTheDocument();
  });

  it("requires sign-in when the session is absent", async () => {
    mockApi(async (url) => {
      if (url === "/api/v1/auth/refresh") return errorResponse(401, "unauthenticated");
      return errorResponse(401, "unauthenticated");
    });
    renderAt("/auth/account");
    expect(await screen.findByText("Sign in to continue")).toBeInTheDocument();
  });
});
