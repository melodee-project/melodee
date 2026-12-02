import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { errorResponse, mockApi } from "../test/api";
import { jsonResponse, renderAt } from "../test/render";

const originalCredentials = Object.getOwnPropertyDescriptor(navigator, "credentials");

function installWebAuthn(
  get: (options?: CredentialRequestOptions) => Promise<Credential | null>,
): void {
  vi.stubGlobal("PublicKeyCredential", class PublicKeyCredentialStub {});
  Object.defineProperty(navigator, "credentials", {
    configurable: true,
    value: { create: vi.fn(), get: vi.fn(get) },
  });
}

function assertionCredential(): Credential {
  return {
    type: "public-key",
    id: "AQID",
    response: {
      authenticatorData: new Uint8Array([1]).buffer,
      signature: new Uint8Array([2]).buffer,
      clientDataJSON: new Uint8Array([3]).buffer,
      userHandle: new Uint8Array([4]).buffer,
    },
  } as unknown as Credential;
}

const CHALLENGE = {
  challenge: "AQID",
  rpId: "localhost",
  timeout: 60_000,
  userVerification: "required",
};

beforeEach(() => {
  document.cookie = "melodee_csrf=csrf-token; Path=/";
});

afterEach(() => {
  vi.unstubAllGlobals();
  if (originalCredentials) {
    Object.defineProperty(navigator, "credentials", originalCredentials);
  } else {
    Reflect.deleteProperty(navigator, "credentials");
  }
});

describe("sign-in request", () => {
  it("uses neutral feedback and never reveals whether an account exists", async () => {
    const { calls } = mockApi(async (url, init) => {
      if (url !== "/api/v1/auth/magic-links") throw new Error(`unexpected ${url}`);
      expect(init?.method).toBe("POST");
      expect(init?.credentials).toBe("include");
      expect((init?.headers as Headers).get("X-CSRF-Token")).toBe("csrf-token");
      expect(JSON.parse(String(init?.body))).toEqual({
        email: "listener@example.test",
      });
      return jsonResponse({ status: "accepted" }, 202);
    });
    renderAt("/auth/login");
    await userEvent.type(
      await screen.findByLabelText(/Email address/i),
      "listener@example.test",
    );
    await userEvent.click(screen.getByRole("button", { name: "Send sign-in link" }));
    await waitFor(() =>
      expect(screen.getByText(/If that address can sign in/i)).toBeInTheDocument(),
    );
    expect(calls).toHaveLength(1);
  });

  it("shows a shape error without echoing server detail", async () => {
    mockApi(async () => errorResponse(400, "invalid_email", "raw detail"));
    renderAt("/auth/login");
    await userEvent.type(await screen.findByLabelText(/Email address/i), "not-email");
    await userEvent.click(screen.getByRole("button", { name: "Send sign-in link" }));
    expect(await screen.findByRole("alert")).toHaveTextContent(
      "Enter a valid email address.",
    );
    expect(screen.queryByText("raw detail")).not.toBeInTheDocument();
  });

  it("reports rate limiting without account enumeration", async () => {
    mockApi(async () => errorResponse(429, "rate_limited", "raw detail"));
    renderAt("/auth/login");
    await userEvent.type(
      await screen.findByLabelText(/Email address/i),
      "unknown@example.test",
    );
    await userEvent.click(screen.getByRole("button", { name: "Send sign-in link" }));
    expect(await screen.findByRole("alert")).toHaveTextContent(
      /Too many sign-in requests/i,
    );
  });

  it("remembers only a safe local continuation", async () => {
    mockApi(async () => jsonResponse({ status: "accepted" }, 202));
    renderAt("/auth/login?continue=%2Fauth%2Fdevice");
    await userEvent.type(
      await screen.findByLabelText(/Email address/i),
      "listener@example.test",
    );
    await userEvent.click(screen.getByRole("button", { name: "Send sign-in link" }));
    await waitFor(() =>
      expect(window.sessionStorage.getItem("melodee.auth.continuation")).toBe(
        "/auth/device",
      ),
    );
  });

  it("ignores a hostile continuation and clears a stale target", async () => {
    window.sessionStorage.setItem("melodee.auth.continuation", "/admin/library/tracks");
    mockApi(async () => jsonResponse({ status: "accepted" }, 202));
    renderAt("/auth/login?continue=https%3A%2F%2Fevil.example");
    // Wait for capability discovery to settle so the provider update happens
    // inside the test rather than after it.
    expect(await screen.findByLabelText(/Email address/i)).toBeInTheDocument();
    expect(window.sessionStorage.getItem("melodee.auth.continuation")).toBeNull();
  });

  it("offers a clear installation setup entry during bootstrap", async () => {
    mockApi(async () => undefined, {
      auth: {
        bootstrap: "pending",
        magicLink: { enabled: false },
        recovery: { enabled: false },
        passkey: { enabled: false },
        google: { enabled: false },
      },
    });
    renderAt("/auth/login?continue=%2Fadmin%2Flibrary%2Ftracks%3Ftab%3Dquality");
    expect(
      await screen.findByRole("heading", {
        name: "Set up this Melodee installation",
      }),
    ).toBeInTheDocument();
    const setup = screen.getByRole("link", {
      name: "Continue installation setup",
    });
    expect(setup).toHaveAttribute(
      "href",
      "/auth/bootstrap?continue=%2Fadmin%2Flibrary%2Ftracks%3Ftab%3Dquality",
    );
  });

  it("explains the operator step when the installation has no account", async () => {
    mockApi(async () => undefined, {
      auth: {
        bootstrap: "uninitialized",
        magicLink: { enabled: false },
        recovery: { enabled: false },
        passkey: { enabled: false },
        google: { enabled: false },
      },
    });
    renderAt("/auth/login");
    expect(await screen.findByText(/no administrator yet/i)).toBeInTheDocument();
    expect(
      screen.queryByText(/No browser sign-in method is enabled/i),
    ).not.toBeInTheDocument();
  });

  it("offers only enabled methods and explains disabled email", async () => {
    mockApi(async () => undefined, {
      auth: {
        magicLink: { enabled: false },
        recovery: { enabled: false },
        passkey: { enabled: false },
        google: { enabled: false },
      },
    });
    renderAt("/auth/login");
    expect(
      await screen.findByText(/No browser sign-in method is enabled/i),
    ).toBeInTheDocument();
    expect(screen.queryByLabelText(/Email address/i)).not.toBeInTheDocument();
    expect(
      screen.queryByRole("button", { name: "Continue with Google" }),
    ).not.toBeInTheDocument();
  });

  it("shows a disabled passkey method when the server capability is off", async () => {
    mockApi(async () => undefined, {
      auth: {
        passkey: { enabled: false },
        google: { enabled: false },
        magicLink: { enabled: false },
        recovery: { enabled: false },
      },
    });
    renderAt("/auth/login");
    expect(
      await screen.findByText(/No browser sign-in method is enabled/i),
    ).toBeInTheDocument();
    expect(
      screen.queryByRole("button", { name: "Sign in with a passkey" }),
    ).not.toBeInTheDocument();
  });

  it("signs in with a discoverable passkey and enters the account", async () => {
    installWebAuthn(async () => assertionCredential());
    const { calls } = mockApi(async (url, init) => {
      if (url === "/api/v1/auth/passkeys/sign-in/start") {
        return jsonResponse(CHALLENGE);
      }
      if (url === "/api/v1/auth/passkeys/sign-in/finish") {
        expect(init?.method).toBe("POST");
        return jsonResponse({
          accountId: "11111111-1111-4111-8111-111111111111",
          rotateAtMillis: Date.now() + 900_000,
          sessionExpiresAtMillis: Date.now() + 86_400_000,
          token: "must-not-be-read",
        });
      }
      throw new Error(`unexpected ${url}`);
    });
    renderAt("/auth/login");
    await userEvent.click(
      await screen.findByRole("button", { name: "Sign in with a passkey" }),
    );
    await waitFor(() => expect(window.location.pathname).toBe("/auth/account"));
    expect(calls.map((call) => call.url)).toEqual([
      "/api/v1/auth/passkeys/sign-in/start",
      "/api/v1/auth/passkeys/sign-in/finish",
    ]);
    expect(window.localStorage.length).toBe(0);
    expect(window.sessionStorage.getItem("melodee.auth.token")).toBeNull();
  });

  it("reports a cancelled passkey prompt without navigating", async () => {
    installWebAuthn(async () => {
      throw new DOMException("cancelled", "NotAllowedError");
    });
    mockApi(async (url) => {
      if (url === "/api/v1/auth/passkeys/sign-in/start") {
        return jsonResponse(CHALLENGE);
      }
      throw new Error(`unexpected ${url}`);
    });
    renderAt("/auth/login");
    await userEvent.click(
      await screen.findByRole("button", { name: "Sign in with a passkey" }),
    );
    expect(await screen.findByRole("alert")).toHaveTextContent(/cancelled/i);
    expect(window.location.pathname).toBe("/auth/login");
  });

  it("offers only enabled alternatives after a passkey failure", async () => {
    installWebAuthn(async () => {
      throw new DOMException("cancelled", "NotAllowedError");
    });
    mockApi(
      async (url) => {
        if (url === "/api/v1/auth/passkeys/sign-in/start") {
          return jsonResponse(CHALLENGE);
        }
        throw new Error(`unexpected ${url}`);
      },
      {
        auth: {
          magicLink: { enabled: false },
          recovery: { enabled: false },
          google: { enabled: false },
          passkey: { enabled: true },
        },
      },
    );
    renderAt("/auth/login");
    await userEvent.click(
      await screen.findByRole("button", { name: "Sign in with a passkey" }),
    );
    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent(/cancelled/i);
    expect(alert).toHaveTextContent(/No other browser sign-in method is enabled/i);
    expect(alert).not.toHaveTextContent(/emailed link/i);
    expect(alert).not.toHaveTextContent(/Google/i);
    expect(alert).not.toHaveTextContent(/recover your account/i);
    expect(screen.queryByLabelText(/Email address/i)).not.toBeInTheDocument();
    expect(screen.queryByText(/Continue with Google/i)).not.toBeInTheDocument();
  });

  it("keeps the validated continuation after cancellation and shows enabled methods", async () => {
    installWebAuthn(async () => {
      throw new DOMException("cancelled", "NotAllowedError");
    });
    mockApi(async (url) => {
      if (url === "/api/v1/auth/passkeys/sign-in/start") {
        return jsonResponse(CHALLENGE);
      }
      if (url === "/api/v1/auth/magic-links") {
        return jsonResponse({ status: "accepted" }, 202);
      }
      throw new Error(`unexpected ${url}`);
    });
    renderAt("/auth/login?continue=%2Fauth%2Fdevice");
    await waitFor(() =>
      expect(window.sessionStorage.getItem("melodee.auth.continuation")).toBe(
        "/auth/device",
      ),
    );
    await userEvent.click(
      await screen.findByRole("button", { name: "Sign in with a passkey" }),
    );
    expect(await screen.findByRole("alert")).toHaveTextContent(
      /sign in with an emailed link/i,
    );
    expect(window.sessionStorage.getItem("melodee.auth.continuation")).toBe(
      "/auth/device",
    );
    await userEvent.type(
      screen.getByLabelText(/Email address/i),
      "listener@example.test",
    );
    await userEvent.click(screen.getByRole("button", { name: "Send sign-in link" }));
    await waitFor(() =>
      expect(screen.getByText(/If that address can sign in/i)).toBeInTheDocument(),
    );
    expect(window.sessionStorage.getItem("melodee.auth.continuation")).toBe(
      "/auth/device",
    );
  });

  it("distinguishes API unavailability from a cancelled passkey prompt", async () => {
    installWebAuthn(async () => assertionCredential());
    const { calls } = mockApi(async (url) => {
      if (url === "/api/v1/auth/passkeys/sign-in/start") {
        return errorResponse(503, "passkeys_unavailable", "raw detail");
      }
      throw new Error(`unexpected ${url}`);
    });
    renderAt("/auth/login");
    await userEvent.click(
      await screen.findByRole("button", { name: "Sign in with a passkey" }),
    );
    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent(/service is unavailable/i);
    expect(alert).not.toHaveTextContent(/cancelled/i);
    expect(alert).toHaveTextContent(/You can retry/i);
    expect(
      calls.some((call) => call.url === "/api/v1/auth/passkeys/sign-in/finish"),
    ).toBe(false);
    expect(window.location.pathname).toBe("/auth/login");
  });

  it("never signs in when the server rejects a genuine passkey verification", async () => {
    installWebAuthn(async () => assertionCredential());
    const { calls } = mockApi(async (url) => {
      if (url === "/api/v1/auth/passkeys/sign-in/start") {
        return jsonResponse(CHALLENGE);
      }
      if (url === "/api/v1/auth/passkeys/sign-in/finish") {
        return errorResponse(422, "invalid_assertion", "raw detail");
      }
      throw new Error(`unexpected ${url}`);
    });
    renderAt("/auth/login");
    await userEvent.click(
      await screen.findByRole("button", { name: "Sign in with a passkey" }),
    );
    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent(/did not accept this passkey/i);
    expect(alert).toHaveTextContent(/You can retry/i);
    expect(alert).not.toHaveTextContent(/raw detail/i);
    expect(window.location.pathname).toBe("/auth/login");
    expect(sessionStorage.getItem("melodee.auth.token")).toBeNull();
    expect(calls.map((call) => call.url)).toEqual([
      "/api/v1/auth/passkeys/sign-in/start",
      "/api/v1/auth/passkeys/sign-in/finish",
    ]);
  });

  it("links to Google sign-in only when a browser return URL is configured", async () => {
    mockApi(async () => undefined);
    renderAt("/auth/login");
    const google = await screen.findByRole("link", { name: "Continue with Google" });
    expect(google).toHaveAttribute("href", "/api/v1/auth/google/sign-in/start");
  });

  it("explains native-only Google configuration", async () => {
    mockApi(async () => undefined, {
      auth: { google: { enabled: true, browserReturnUrl: null } },
    });
    renderAt("/auth/login");
    expect(
      await screen.findByText(/Google is configured for native apps/i),
    ).toBeInTheDocument();
    expect(
      screen.queryByRole("link", { name: "Continue with Google" }),
    ).not.toBeInTheDocument();
  });

  it("describes a completed sign-out truthfully", async () => {
    mockApi(async () => undefined);
    renderAt("/auth/login?signedOut=1");
    expect(await screen.findByText("You have signed out.")).toBeInTheDocument();
  });

  it("fails closed when the served release version is unsupported", async () => {
    mockApi(async () => undefined, { api: { version: "2.0.0" } });
    renderAt("/auth/login");
    expect(await screen.findByText(/incompatible version/i)).toBeInTheDocument();
    expect(screen.queryByLabelText(/Email address/i)).not.toBeInTheDocument();
  });

  it("negotiates compatibility without downloading the OpenAPI document", async () => {
    const { fetchMock, calls } = mockApi(async () => undefined);
    renderAt("/auth/login");
    expect(await screen.findByLabelText(/Email address/i)).toBeInTheDocument();
    const requested = fetchMock.mock.calls.map((call) => String(call[0]));
    expect(requested).toContain("/healthz");
    expect(requested).toContain("/api/v1/auth/capabilities");
    expect(requested).not.toContain("/api/v1/openapi.json");
    expect(calls.map((call) => call.url)).toEqual([]);
  });

  it("shows the unavailable state when the public version probe cannot be reached", async () => {
    mockApi(async () => undefined, {
      api: { version: "1.0.1" },
      failLiveness: true,
    });
    renderAt("/auth/login");
    expect(
      await screen.findByText(/Sign-in is temporarily unavailable/i),
    ).toBeInTheDocument();
    expect(screen.queryByLabelText(/Email address/i)).not.toBeInTheDocument();
  });
});
