import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { errorResponse, mockApi } from "../test/api";
import { emptyResponse, jsonResponse, renderAt } from "../test/render";

const PASSKEY_A = {
  id: "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa",
  label: "Work laptop",
  createdAtMillis: 1_700_000_000_000,
  lastUsedAtMillis: 1_700_000_500_000,
  signCount: 2,
  transports: "internal",
  backedUp: true,
  credentialId: "credential-id-a",
  objectId: "protected-object-a",
};
const PASSKEY_B = {
  id: "bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb",
  label: null,
  createdAtMillis: 1_700_000_100_000,
  lastUsedAtMillis: null,
  signCount: 0,
  transports: "usb,hybrid",
  backedUp: false,
};

const CHALLENGE = {
  challenge: "AQID",
  rp: { id: "localhost", name: "Melodee" },
  user: { id: "AQID", name: "account", displayName: "Melodee Account" },
  pubKeyCredParams: [{ type: "public-key", alg: -7 }],
  timeout: 60_000,
  authenticatorSelection: { residentKey: "preferred", userVerification: "required" },
  attestation: "none",
};

function fakeCredential(): Credential {
  return {
    type: "public-key",
    id: "AQID",
    response: {
      attestationObject: new Uint8Array([1]).buffer,
      clientDataJSON: new Uint8Array([2]).buffer,
      getTransports: () => ["internal"],
    },
  } as unknown as Credential;
}

const originalCredentials = Object.getOwnPropertyDescriptor(navigator, "credentials");

function installWebAuthn(
  create: (options?: CredentialCreationOptions) => Promise<Credential | null>,
): void {
  vi.stubGlobal("PublicKeyCredential", class PublicKeyCredentialStub {});
  Object.defineProperty(navigator, "credentials", {
    configurable: true,
    value: { create: vi.fn(create), get: vi.fn() },
  });
}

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

function listHandler(
  passkeys: unknown[],
  extra?: (url: string, init?: RequestInit) => Response | undefined,
) {
  return async (url: string, init?: RequestInit) => {
    if (url === "/api/v1/auth/passkeys") return jsonResponse(passkeys);
    const response = extra?.(url, init);
    if (response) return response;
    throw new Error(`unexpected ${url}`);
  };
}

describe("passkey management", () => {
  it("lists safe server metadata, labels and timestamps without protected ids", async () => {
    mockApi(listHandler([PASSKEY_A, PASSKEY_B]));
    renderAt("/auth/account/passkeys");
    expect(await screen.findByText("Work laptop")).toBeInTheDocument();
    expect(screen.getByText("Unlabelled passkey")).toBeInTheDocument();
    expect(screen.getAllByText("This device").length).toBeGreaterThan(0);
    expect(screen.getByText("USB security key, Phone or tablet")).toBeInTheDocument();
    expect(screen.getAllByText(/Backed up|This device/).length).toBeGreaterThan(0);
    expect(screen.getAllByText("Not recorded").length).toBeGreaterThan(0);
    expect(screen.queryByText(PASSKEY_A.credentialId)).not.toBeInTheDocument();
    expect(screen.queryByText(PASSKEY_A.objectId)).not.toBeInTheDocument();
    expect(screen.queryByText(PASSKEY_B.id)).not.toBeInTheDocument();
  });

  it("requests sign-in when the cookie session is absent", async () => {
    mockApi(async (url) => {
      if (url === "/api/v1/auth/passkeys") {
        return errorResponse(401, "unauthenticated");
      }
      if (url === "/api/v1/auth/refresh") {
        return errorResponse(401, "unauthenticated");
      }
      throw new Error(`unexpected ${url}`);
    });
    renderAt("/auth/account/passkeys");
    expect(await screen.findByText("Sign in to continue")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("link", { name: "Sign in to Melodee" }));
    await waitFor(() => expect(window.location.pathname).toBe("/auth/login"));
    expect(window.sessionStorage.getItem("melodee.auth.continuation")).toBe(
      "/auth/account/passkeys",
    );
  });

  it("reports a forbidden session without inventing passkeys", async () => {
    mockApi(async () => errorResponse(403, "forbidden"));
    renderAt("/auth/account/passkeys");
    expect(
      await screen.findByText(/passkeys could not be loaded/i),
    ).toBeInTheDocument();
    expect(screen.queryByText("No passkeys registered")).not.toBeInTheDocument();
  });

  it("disables enrollment when WebAuthn is unavailable and never calls the API", async () => {
    const { calls } = mockApi(listHandler([]));
    renderAt("/auth/account/passkeys");
    await screen.findByText(/No passkeys registered/i);
    expect(screen.getByRole("button", { name: "Add a passkey" })).toBeDisabled();
    expect(screen.getByText(/does not expose the WebAuthn APIs/i)).toBeInTheDocument();
    expect(calls.map((call) => call.url)).toEqual(["/api/v1/auth/passkeys"]);
  });

  it("adds a passkey only after the server confirms the ceremony", async () => {
    installWebAuthn(async () => fakeCredential());
    let finishResolve: (value: Response) => void = () => undefined;
    let listCount = 0;
    mockApi(async (url, init) => {
      if (url === "/api/v1/auth/passkeys") {
        listCount += 1;
        return jsonResponse(listCount === 1 ? [] : [PASSKEY_A]);
      }
      if (url === "/api/v1/auth/passkeys/register/start") {
        return jsonResponse(CHALLENGE);
      }
      if (url === "/api/v1/auth/passkeys/register/finish") {
        expect(init?.method).toBe("POST");
        expect((init?.headers as Headers).get("X-CSRF-Token")).toBe("csrf-token");
        expect(JSON.parse(String(init?.body))).toMatchObject({
          id: "AQID",
          transports: ["internal"],
        });
        return new Promise<Response>((resolve) => {
          finishResolve = resolve;
        });
      }
      throw new Error(`unexpected ${url}`);
    });
    renderAt("/auth/account/passkeys");
    await screen.findByText(/No passkeys registered/i);
    await userEvent.click(screen.getByRole("button", { name: "Add a passkey" }));
    expect(screen.queryByText(/Passkey added/i)).not.toBeInTheDocument();
    finishResolve(
      jsonResponse({
        id: PASSKEY_A.id,
        credentialId: PASSKEY_A.credentialId,
        signCount: 0,
        backedUp: true,
      }),
    );
    expect(await screen.findByText(/Passkey added/i)).toBeInTheDocument();
    expect(await screen.findByText("Work laptop")).toBeInTheDocument();
  });

  it("prompts a genuine recent-auth step-up before enrollment and does not claim success", async () => {
    installWebAuthn(async () => fakeCredential());
    mockApi(async (url) => {
      if (url === "/api/v1/auth/passkeys") return jsonResponse([]);
      if (url === "/api/v1/auth/passkeys/register/start") {
        return errorResponse(403, "reauthentication_required");
      }
      throw new Error(`unexpected ${url}`);
    });
    renderAt("/auth/account/passkeys");
    await screen.findByText(/No passkeys registered/i);
    await userEvent.click(screen.getByRole("button", { name: "Add a passkey" }));
    const dialog = await screen.findByRole("dialog");
    expect(within(dialog).getByText("Confirm it's you")).toBeInTheDocument();
    expect(
      within(dialog).getByRole("button", { name: "Use a passkey" }),
    ).toBeInTheDocument();
    expect(screen.queryByText(/Passkey added/i)).not.toBeInTheDocument();
    await userEvent.click(
      within(dialog).getByRole("button", { name: "Email me a sign-in link" }),
    );
    await waitFor(() => expect(window.location.pathname).toBe("/auth/login"));
    expect(window.location.search).toContain("reauth=1");
  });

  it("edits a user-visible label with an explicit save", async () => {
    let listCount = 0;
    let putBody: unknown;
    mockApi(async (url, init) => {
      if (url === "/api/v1/auth/passkeys") {
        listCount += 1;
        return jsonResponse(
          listCount === 1 ? [PASSKEY_B] : [{ ...PASSKEY_B, label: "Living room key" }],
        );
      }
      if (url === `/api/v1/auth/passkeys/${PASSKEY_B.id}`) {
        expect(init?.method).toBe("PUT");
        putBody = JSON.parse(String(init?.body));
        return emptyResponse(204);
      }
      throw new Error(`unexpected ${url}`);
    });
    renderAt("/auth/account/passkeys");
    await screen.findByText("Unlabelled passkey");
    await userEvent.click(screen.getByRole("button", { name: "Edit label" }));
    const input = await screen.findByLabelText("Label");
    await userEvent.clear(input);
    await userEvent.type(input, "Living room key");
    await userEvent.click(screen.getByRole("button", { name: "Save label" }));
    expect(await screen.findByText(/label updated/i)).toBeInTheDocument();
    expect(putBody).toEqual({ label: "Living room key" });
    expect(await screen.findByText("Living room key")).toBeInTheDocument();
  });

  it("removes a passkey only after an explicit confirmation", async () => {
    let listCount = 0;
    mockApi(async (url, init) => {
      if (url === "/api/v1/auth/passkeys") {
        listCount += 1;
        return jsonResponse(listCount === 1 ? [PASSKEY_A] : []);
      }
      if (url === `/api/v1/auth/passkeys/${PASSKEY_A.id}`) {
        expect(init?.method).toBe("DELETE");
        return emptyResponse(204);
      }
      throw new Error(`unexpected ${url}`);
    });
    renderAt("/auth/account/passkeys");
    await screen.findByText("Work laptop");
    await userEvent.click(screen.getByRole("button", { name: "Remove" }));
    expect(await screen.findByText("Remove this passkey?")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Remove passkey" }));
    expect(await screen.findByText(/Passkey removed/i)).toBeInTheDocument();
    expect(screen.queryByText("Work laptop")).not.toBeInTheDocument();
  });

  it("does not remove the last usable sign-in path", async () => {
    mockApi(async (url) => {
      if (url === "/api/v1/auth/passkeys") return jsonResponse([PASSKEY_A]);
      return errorResponse(409, "last_usable_path");
    });
    renderAt("/auth/account/passkeys");
    await screen.findByText("Work laptop");
    await userEvent.click(screen.getByRole("button", { name: "Remove" }));
    await screen.findByText("Remove this passkey?");
    await userEvent.click(screen.getByRole("button", { name: "Remove passkey" }));
    expect(await screen.findByText(/last usable sign-in path/i)).toBeInTheDocument();
    expect(screen.getByText("Work laptop")).toBeInTheDocument();
  });

  it("handles cancellation of the authenticator prompt", async () => {
    installWebAuthn(
      (options) =>
        new Promise<Credential | null>((_resolve, reject) => {
          options?.signal?.addEventListener("abort", () => {
            reject(new DOMException("cancelled", "AbortError"));
          });
        }),
    );
    mockApi(async (url) => {
      if (url === "/api/v1/auth/passkeys") return jsonResponse([]);
      if (url === "/api/v1/auth/passkeys/register/start") {
        return jsonResponse(CHALLENGE);
      }
      throw new Error(`unexpected ${url}`);
    });
    renderAt("/auth/account/passkeys");
    await screen.findByText(/No passkeys registered/i);
    await userEvent.click(screen.getByRole("button", { name: "Add a passkey" }));
    await userEvent.click(await screen.findByRole("button", { name: "Cancel" }));
    expect(await screen.findByText(/cancelled/i)).toBeInTheDocument();
    expect(screen.queryByText(/Passkey added/i)).not.toBeInTheDocument();
  });

  it("reports an unavailable authenticator without claiming enrollment", async () => {
    installWebAuthn(async () => {
      throw new DOMException("no authenticator", "NotAllowedError");
    });
    mockApi(async (url) => {
      if (url === "/api/v1/auth/passkeys") return jsonResponse([]);
      if (url === "/api/v1/auth/passkeys/register/start") {
        return jsonResponse(CHALLENGE);
      }
      throw new Error(`unexpected ${url}`);
    });
    renderAt("/auth/account/passkeys");
    await screen.findByText(/No passkeys registered/i);
    await userEvent.click(screen.getByRole("button", { name: "Add a passkey" }));
    expect(
      await screen.findByText(/cancelled, timed out, or no authenticator/i),
    ).toBeInTheDocument();
    expect(screen.queryByText(/Passkey added/i)).not.toBeInTheDocument();
  });

  it("explains the operator prerequisite when protected storage is not writable", async () => {
    mockApi(listHandler([]), {
      auth: { passkey: { enabled: true, protectedStorageWritable: false } },
    });
    renderAt("/auth/account/passkeys");
    expect(
      await screen.findByText(/no writable protected storage volume/i),
    ).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Add a passkey" })).toBeDisabled();
  });
});
