import { beforeEach, describe, expect, it } from "vitest";
import { screen, within } from "@testing-library/react";
import { mockApi } from "../test/api";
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
const PASSKEY = {
  id: "66666666-6666-4666-8666-666666666666",
  label: "Laptop",
  createdAtMillis: 1_700_000_000_000,
  lastUsedAtMillis: null,
  signCount: 1,
  transports: "internal",
  backedUp: true,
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
    expect(await screen.findByText(/verified email address/i)).toBeInTheDocument();
    const main = screen.getByRole("main");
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

  it("shows setup in progress after bootstrap until a durable method is added", async () => {
    mockApi(
      overviewHandler({ contacts: [], passkeys: [], identities: [], sessions: [] }),
    );
    renderAt("/auth/account?bootstrap=1");
    expect(await screen.findByText("Setup in progress")).toBeInTheDocument();
    expect(screen.getByText(/no durable sign-in method yet/i)).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Add a verified email" })).toHaveAttribute(
      "href",
      "/auth/account/contacts",
    );
    expect(screen.getByRole("link", { name: "Add a passkey" })).toHaveAttribute(
      "href",
      "/auth/account/passkeys",
    );
    expect(screen.getByText(/Account recovery:/i)).toBeInTheDocument();
  });

  it("warns a passkey-only account that no recovery alternative exists", async () => {
    mockApi(
      overviewHandler({
        contacts: [],
        passkeys: [PASSKEY],
        identities: [],
      }),
    );
    renderAt("/auth/account");
    expect(await screen.findByText("Recovery not ready")).toBeInTheDocument();
    expect(
      screen.getByText(/Only passkeys are registered and no verified email address/i),
    ).toBeInTheDocument();
    expect(screen.getByText(/no supported recovery alternative/i)).toBeInTheDocument();
    expect(
      screen.getByRole("link", { name: "Add a verified email" }),
    ).toBeInTheDocument();
  });

  it("shows recoverably configured completion with a verified alternative", async () => {
    mockApi(overviewHandler({ passkeys: [PASSKEY] }));
    renderAt("/auth/account");
    expect(await screen.findByText("Recovery ready")).toBeInTheDocument();
    expect(screen.getByText("Sign-in and recovery are ready")).toBeInTheDocument();
    expect(
      screen.queryByText(/no supported recovery alternative/i),
    ).not.toBeInTheDocument();
  });

  it("explains actionable mail and storage prerequisites instead of inventing methods", async () => {
    mockApi(
      overviewHandler({ contacts: [], passkeys: [], identities: [], sessions: [] }),
      {
        auth: {
          magicLink: { enabled: false },
          recovery: { enabled: false },
          passkey: { enabled: true, protectedStorageWritable: false },
        },
      },
    );
    renderAt("/auth/account");
    expect(
      await screen.findByText(/Email delivery is not configured/i),
    ).toBeInTheDocument();
    expect(
      screen.getByText(/no writable protected storage volume/i),
    ).toBeInTheDocument();
    expect(
      screen.queryByRole("link", { name: "Add a verified email" }),
    ).not.toBeInTheDocument();
    expect(
      screen.queryByRole("link", { name: "Add a passkey" }),
    ).not.toBeInTheDocument();
  });

  it("shows recovery completion context", async () => {
    mockApi(overviewHandler());
    renderAt("/auth/account?recovered=1");
    expect(await screen.findByText(/Account recovery completed/i)).toBeInTheDocument();
  });

  it("requires sign-in without account navigation or reads when the session is absent", async () => {
    const mock = mockApi(
      async (url) => {
        throw new Error(`unexpected account read: ${url}`);
      },
      { session: "anonymous" },
    );
    renderAt("/auth/account");
    expect(await screen.findByText("Sign in to continue")).toBeInTheDocument();
    expect(
      screen.queryByRole("navigation", { name: "Account sections" }),
    ).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Sign out" })).not.toBeInTheDocument();
    expect(
      mock.calls.filter((call) => call.url.startsWith("/api/v1/auth/")).length,
    ).toBe(0);
  });
});
