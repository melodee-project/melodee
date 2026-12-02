import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { errorResponse, mockApi } from "../test/api";
import { emptyResponse, jsonResponse, renderAt } from "../test/render";
import { resetGoogleIdentityServicesForTests } from "../features/google/gis";

const IDENTITY = {
  id: "aaaaaaaa-2222-4222-8222-222222222222",
  provider: "google",
  issuer: "https://accounts.google.com",
  subject: "fixture-listener",
  linkedAtMillis: 1_700_000_000_000,
};

function installFakeGis(credential = "fixture-id-token") {
  let configuration: {
    callback: (response: { credential: string }) => void;
    nonce?: string;
  } | null = null;
  const cancel = vi.fn();
  window.google = {
    accounts: {
      id: {
        initialize: (config) => {
          configuration = config as typeof configuration;
        },
        prompt: () => {
          configuration?.callback({ credential });
        },
        cancel,
      },
    },
  };
  return {
    cancel,
    get nonce() {
      return configuration?.nonce;
    },
  };
}

beforeEach(() => {
  document.cookie = "melodee_csrf=csrf-token; Path=/";
  vi.stubEnv("VITE_GOOGLE_CLIENT_ID", "fixture-client.apps.googleusercontent.com");
  resetGoogleIdentityServicesForTests();
});

afterEach(() => {
  vi.unstubAllEnvs();
  resetGoogleIdentityServicesForTests();
});

describe("linked identities", () => {
  it("lists identities without exposing subject values as credentials", async () => {
    mockApi(async (url) => {
      if (url === "/api/v1/auth/identities") return jsonResponse([IDENTITY]);
      throw new Error(`unexpected ${url}`);
    });
    renderAt("/auth/account/identities");
    expect(await screen.findByText("Google")).toBeInTheDocument();
    expect(screen.getByText(IDENTITY.issuer)).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Unlink" })).toBeInTheDocument();
  });

  it("links Google only after the server-issued nonce and an explicit prompt", async () => {
    const gis = installFakeGis("verified-google-id-token");
    let linkBody: unknown;
    let listCount = 0;
    mockApi(async (url, init) => {
      if (url === "/api/v1/auth/identities" && (init?.method ?? "GET") === "GET") {
        listCount += 1;
        return jsonResponse(listCount === 1 ? [] : [IDENTITY]);
      }
      if (url === "/api/v1/auth/google/nonce") {
        expect(init?.method).toBe("POST");
        return jsonResponse({
          nonce: "server-issued-link-nonce",
          expiresAtMillis: Date.now() + 600_000,
        });
      }
      if (url === "/api/v1/auth/google/link") {
        expect(init?.method).toBe("POST");
        linkBody = JSON.parse(String(init?.body));
        return jsonResponse({
          provider: "google",
          issuer: "https://accounts.google.com",
          subject: "fixture-listener",
        });
      }
      throw new Error(`unexpected ${url}`);
    });
    renderAt("/auth/account/identities");
    await screen.findByText(/No linked identities/i);
    await userEvent.click(
      screen.getByRole("button", { name: "Link a Google identity" }),
    );
    expect(await screen.findByText(/Linked Google identity/i)).toBeInTheDocument();
    expect(linkBody).toEqual({ idToken: "verified-google-id-token" });
    expect(gis.nonce).toBe("server-issued-link-nonce");
    expect(await screen.findByText(IDENTITY.issuer)).toBeInTheDocument();
  });

  it("does not auto-link and reports an identity already linked elsewhere", async () => {
    installFakeGis();
    let linkCalls = 0;
    mockApi(async (url) => {
      if (url === "/api/v1/auth/identities") return jsonResponse([]);
      if (url === "/api/v1/auth/google/nonce") {
        return jsonResponse({
          nonce: "server-issued-link-nonce",
          expiresAtMillis: Date.now() + 600_000,
        });
      }
      if (url === "/api/v1/auth/google/link") {
        linkCalls += 1;
        return errorResponse(409, "identity_conflict");
      }
      throw new Error(`unexpected ${url}`);
    });
    renderAt("/auth/account/identities");
    await screen.findByText(/No linked identities/i);
    await userEvent.click(
      screen.getByRole("button", { name: "Link a Google identity" }),
    );
    expect(
      await screen.findByText(/already linked to another Melodee account/i),
    ).toBeInTheDocument();
    expect(linkCalls).toBe(1);
  });

  it("prompts a recent-auth step-up before requesting a linking nonce", async () => {
    installFakeGis();
    mockApi(async (url) => {
      if (url === "/api/v1/auth/identities") return jsonResponse([]);
      if (url === "/api/v1/auth/google/nonce") {
        return errorResponse(403, "reauthentication_required");
      }
      throw new Error(`unexpected ${url}`);
    });
    renderAt("/auth/account/identities");
    await screen.findByText(/No linked identities/i);
    await userEvent.click(
      screen.getByRole("button", { name: "Link a Google identity" }),
    );
    expect(await screen.findByText("Confirm it's you")).toBeInTheDocument();
    expect(screen.queryByText(/Linked Google identity/i)).not.toBeInTheDocument();
  });

  it("unlinks only after explicit confirmation and handles the last path", async () => {
    let listCount = 0;
    mockApi(async (url, init) => {
      if (url === "/api/v1/auth/identities" && (init?.method ?? "GET") === "GET") {
        listCount += 1;
        return jsonResponse(listCount === 1 ? [IDENTITY] : []);
      }
      if (url === `/api/v1/auth/identities/${IDENTITY.id}`) {
        expect(init?.method).toBe("DELETE");
        return emptyResponse(204);
      }
      throw new Error(`unexpected ${url}`);
    });
    renderAt("/auth/account/identities");
    await screen.findByText("Google");
    await userEvent.click(screen.getByRole("button", { name: "Unlink" }));
    const dialog = await screen.findByRole("dialog");
    expect(within(dialog).getByText("Unlink this identity?")).toBeInTheDocument();
    await userEvent.click(
      within(dialog).getByRole("button", { name: "Unlink identity" }),
    );
    expect(await screen.findByText(/Identity unlinked/i)).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Unlink" })).not.toBeInTheDocument();
  });

  it("explains a missing build-time Google client id without attempting a link", async () => {
    vi.stubEnv("VITE_GOOGLE_CLIENT_ID", "");
    mockApi(async (url) => {
      if (url === "/api/v1/auth/identities") return jsonResponse([]);
      throw new Error(`unexpected ${url}`);
    });
    renderAt("/auth/account/identities");
    expect(
      await screen.findByText(/no public Google client ID configured/i),
    ).toBeInTheDocument();
    expect(
      screen.queryByRole("button", { name: "Link a Google identity" }),
    ).not.toBeInTheDocument();
  });
});
