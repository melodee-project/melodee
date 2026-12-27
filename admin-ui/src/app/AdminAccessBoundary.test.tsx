import { afterEach, describe, expect, it, vi } from "vitest";
import { act, render, screen, within } from "@testing-library/react";
import { createMemoryRouter, RouterProvider } from "react-router";
import { AppProviders } from "./providers";
import { AuthBoundary } from "./AuthBoundary";
import { useAdminAccess } from "../features/access/access-context";
import { capabilityMapFrom } from "../features/access/AdminAccessProvider";
import { jsonResponse } from "../test/http";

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

const ACCOUNT_ID = "3b07d244-0000-4000-8000-000000000900";

type PrincipalFailure = "unauthorized" | "forbidden" | "unavailable";

interface Api {
  capabilities: string[];
  principalFailure: PrincipalFailure | null;
  status: "active" | "disabled";
  automationScopes: string[] | null;
  calls: string[];
  principalCalls: () => number;
}

function installApi(
  options: {
    capabilities?: string[];
    principalFailure?: PrincipalFailure | null;
    status?: "active" | "disabled";
    automationScopes?: string[] | null;
  } = {},
): Api {
  const api: Api = {
    capabilities: options.capabilities ?? [],
    principalFailure: options.principalFailure ?? null,
    status: options.status ?? "active",
    automationScopes: options.automationScopes ?? null,
    calls: [],
    principalCalls: () =>
      api.calls.filter((url) => url === "/api/v1/auth/principal").length,
  };
  const fetchMock = vi.fn(async (input: RequestInfo | URL) => {
    const url = typeof input === "string" ? input : input.toString();
    api.calls.push(url);
    if (url === "/api/v1/auth/capabilities") return jsonResponse(AUTH_CAPABILITIES);
    if (url === "/api/v1/capabilities") return jsonResponse(SERVER_CAPABILITIES);
    if (url === "/healthz") {
      return jsonResponse({
        status: "ok",
        service: "melodee-api",
        version: "1.0.1",
        startedAtMillis: Date.now() - 60_000,
      });
    }
    if (url === "/api/v1/auth/principal") {
      if (api.principalFailure === "unauthorized") {
        return jsonResponse({ error: { code: "unauthenticated", message: "no" } }, 401);
      }
      if (api.principalFailure === "forbidden") {
        return jsonResponse({ error: { code: "forbidden", message: "no" } }, 403);
      }
      if (api.principalFailure === "unavailable") {
        return jsonResponse({ error: { code: "internal_error", message: "no" } }, 500);
      }
      return jsonResponse({
        accountId: ACCOUNT_ID,
        displayName: "Library administrator",
        status: api.status,
        capabilities: api.capabilities,
        automationScopes: api.automationScopes,
        authenticatedAtMillis: Date.UTC(2026, 10, 30, 12),
      });
    }
    return jsonResponse({ error: { code: "not_found", message: "no" } }, 404);
  });
  vi.stubGlobal("fetch", fetchMock);
  return api;
}

function Probe() {
  const access = useAdminAccess();
  return (
    <div>
      <h1>Dashboard Overview</h1>
      <button type="button" onClick={access.retry}>
        Recheck access
      </button>
    </div>
  );
}

function renderBoundary(path: string) {
  const router = createMemoryRouter(
    [
      {
        element: <AuthBoundary />,
        children: [
          { index: true, element: <Probe /> },
          { path: "*", element: <Probe /> },
        ],
      },
    ],
    { initialEntries: [path] },
  );
  return render(
    <AppProviders>
      <RouterProvider router={router} />
    </AppProviders>,
  );
}

afterEach(() => {
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

describe("administration authority", () => {
  it("derives authority from one principal call and makes no administrative probe", async () => {
    const api = installApi({
      capabilities: [
        "admin_jobs",
        "admin_catalog",
        "admin_storage",
        "admin_providers",
        "admin_reports",
        "admin_accounts",
      ],
    });
    renderBoundary("/");
    const nav = await screen.findByRole("navigation", { name: "Administration" });
    expect(within(nav).getByRole("link", { name: "Storage" })).toBeInTheDocument();
    expect(api.principalCalls()).toBe(1);
    // The header reads the signed-in account's own avatar after authorization;
    // that is a protected account read, not a capability probe.
    expect(
      api.calls.filter(
        (url) => url.startsWith("/api/v1/admin/") && !url.endsWith("/avatar"),
      ),
    ).toEqual([]);
  });

  it("renders reports-only navigation and denies a storage URL without a shell or read", async () => {
    const api = installApi({ capabilities: ["admin_reports"] });
    renderBoundary("/storage/volumes");
    expect(
      await screen.findByRole("heading", { name: "Access restricted" }),
    ).toBeInTheDocument();
    expect(screen.getByText("admin_storage")).toBeInTheDocument();
    // The route denial still names the identity the decision belongs to.
    expect(screen.getByText("Library administrator")).toBeInTheDocument();
    expect(screen.getByText(ACCOUNT_ID)).toBeInTheDocument();
    expect(
      screen.queryByRole("navigation", { name: "Administration" }),
    ).not.toBeInTheDocument();
    expect(screen.queryByText("Dashboard Overview")).not.toBeInTheDocument();
    expect(api.calls.filter((url) => url.startsWith("/api/v1/admin/"))).toEqual([]);
  });

  it("renders reports-only navigation without unrelated capabilities", async () => {
    installApi({ capabilities: ["admin_reports"] });
    renderBoundary("/reports/catalog");
    const nav = await screen.findByRole("navigation", { name: "Administration" });
    expect(within(nav).getByRole("link", { name: "Reports" })).toBeInTheDocument();
    // A reports group may link to its own Storage report; the Storage
    // administration area itself must be absent.
    expect(nav.querySelector('a[href="/storage/volumes"]')).toBeNull();
    expect(nav.querySelector('a[href="/access/accounts"]')).toBeNull();
    expect(nav.querySelector('a[href="/operations/jobs"]')).toBeNull();
    expect(nav.querySelector('a[href="/library/tracks"]')).toBeNull();
    expect(within(nav).getByRole("link", { name: "Devices" })).toBeInTheDocument();
    expect(within(nav).getByRole("link", { name: "System" })).toBeInTheDocument();
  });

  it("renders jobs-only navigation without other administration areas", async () => {
    installApi({ capabilities: ["admin_jobs"] });
    renderBoundary("/operations/jobs");
    const nav = await screen.findByRole("navigation", { name: "Administration" });
    expect(
      within(nav).getByRole("link", { name: "Ingest / Jobs" }),
    ).toBeInTheDocument();
    expect(
      within(nav).queryByRole("link", { name: "Storage" }),
    ).not.toBeInTheDocument();
    expect(
      within(nav).queryByRole("link", { name: "Reports" }),
    ).not.toBeInTheDocument();
    expect(
      within(nav).queryByRole("link", { name: "Users & Access" }),
    ).not.toBeInTheDocument();
    expect(
      within(nav).queryByRole("link", { name: "Library" }),
    ).not.toBeInTheDocument();
  });

  it("renders provider-only navigation with provider administration", async () => {
    installApi({ capabilities: ["admin_providers"] });
    renderBoundary("/integrations/providers");
    const nav = await screen.findByRole("navigation", { name: "Administration" });
    expect(
      within(nav).getByRole("link", { name: "API & Integrations" }),
    ).toBeInTheDocument();
    expect(
      within(nav).getByRole("link", { name: "Provider Circuits" }),
    ).toBeInTheDocument();
    expect(
      within(nav).queryByRole("link", { name: "Storage" }),
    ).not.toBeInTheDocument();
    expect(
      within(nav).queryByRole("link", { name: "Reports" }),
    ).not.toBeInTheDocument();
  });

  it("denies a dynamic playlist deep link without catalog authority and reads no playlist data", async () => {
    const api = installApi({ capabilities: ["admin_reports"] });
    renderBoundary("/library/playlists");
    expect(await screen.findByText("Access restricted")).toBeInTheDocument();
    expect(screen.queryByText("Dashboard Overview")).not.toBeInTheDocument();
    expect(
      api.calls.some(
        (url) =>
          url.includes("dynamic-playlists") ||
          url.includes("/playlists") ||
          url.includes("/mql/"),
      ),
    ).toBe(false);
  });

  it("keeps the provider-only provider URL allowed", async () => {
    installApi({ capabilities: ["admin_providers"] });
    renderBoundary("/integrations/providers");
    expect(
      await screen.findByRole("heading", { name: "Dashboard Overview" }),
    ).toBeInTheDocument();
    expect(
      screen.queryByRole("heading", { name: "Access restricted" }),
    ).not.toBeInTheDocument();
  });

  it("denies an ordinary authenticated account with a standalone page", async () => {
    installApi({ capabilities: [] });
    renderBoundary("/");
    expect(
      await screen.findByRole("heading", {
        name: "Administration access is not enabled",
      }),
    ).toBeInTheDocument();
    expect(
      screen.queryByRole("navigation", { name: "Administration" }),
    ).not.toBeInTheDocument();
  });

  it("names the denied account and what the server granted it", async () => {
    installApi({ capabilities: [] });
    renderBoundary("/");
    expect(await screen.findByText("Signed in as")).toBeInTheDocument();
    expect(screen.getByText("Library administrator")).toBeInTheDocument();
    expect(screen.getByText(ACCOUNT_ID)).toBeInTheDocument();
    expect(screen.getByText(/no administration capability/i)).toBeInTheDocument();
    expect(screen.getByText(/^Checked /)).toBeInTheDocument();
  });

  it("says when the denial belongs to an automation credential", async () => {
    installApi({
      capabilities: ["admin_reports"],
      automationScopes: ["reporting.read"],
    });
    renderBoundary("/");
    expect(await screen.findByText("Signed in as")).toBeInTheDocument();
    expect(screen.getByText("Library administrator")).toBeInTheDocument();
    expect(screen.getByText("reporting.read")).toBeInTheDocument();
    expect(
      screen.getByText(/^This session used an automation credential/),
    ).toBeInTheDocument();
  });

  it("never treats an unavailable principal check as authorization", async () => {
    installApi({ principalFailure: "unavailable" });
    renderBoundary("/");
    expect(
      await screen.findByRole("heading", {
        name: "Administration is temporarily unavailable",
      }),
    ).toBeInTheDocument();
    expect(
      screen.getByRole("button", { name: "Retry connection" }),
    ).toBeInTheDocument();
    expect(
      screen.queryByRole("navigation", { name: "Administration" }),
    ).not.toBeInTheDocument();
  });

  it("fails closed for a forbidden principal and an expired session", async () => {
    installApi({ principalFailure: "forbidden" });
    renderBoundary("/");
    expect(
      await screen.findByRole("heading", {
        name: "Administration access is not enabled",
      }),
    ).toBeInTheDocument();
    expect(screen.getByText(/returned no identity/i)).toBeInTheDocument();
  });

  it("fails closed for an automation-scope credential in the browser application", async () => {
    installApi({
      capabilities: ["admin_reports"],
      automationScopes: ["reporting.read"],
    });
    renderBoundary("/");
    expect(
      await screen.findByRole("heading", {
        name: "Administration access is not enabled",
      }),
    ).toBeInTheDocument();
    expect(
      screen.queryByRole("navigation", { name: "Administration" }),
    ).not.toBeInTheDocument();
  });

  it("fails closed for a disabled account", async () => {
    installApi({ capabilities: ["admin_reports"], status: "disabled" });
    renderBoundary("/");
    expect(await screen.findByText("Taking you to secure sign-in")).toBeInTheDocument();
    expect(
      screen.queryByRole("navigation", { name: "Administration" }),
    ).not.toBeInTheDocument();
  });

  it("updates presentation when a capability is removed", async () => {
    const api = installApi({
      capabilities: ["admin_jobs", "admin_catalog", "admin_storage", "admin_reports"],
    });
    renderBoundary("/");
    let nav = await screen.findByRole("navigation", { name: "Administration" });
    expect(within(nav).getByRole("link", { name: "Storage" })).toBeInTheDocument();

    api.capabilities = ["admin_catalog"];
    const { default: userEvent } = await import("@testing-library/user-event");
    await userEvent.click(screen.getByRole("button", { name: "Recheck access" }));

    nav = await screen.findByRole("navigation", { name: "Administration" });
    expect(
      within(nav).queryByRole("link", { name: "Storage" }),
    ).not.toBeInTheDocument();
    expect(within(nav).getByRole("link", { name: "Library" })).toBeInTheDocument();
  });

  it("keeps the authorized shell mounted during background focus revalidation", async () => {
    let now = 1_000_000;
    vi.spyOn(Date, "now").mockImplementation(() => now);
    let callCount = 0;
    let resolveSecondPrincipal: ((response: Response) => void) | null = null;
    vi.stubGlobal(
      "fetch",
      vi.fn(async (input: RequestInfo | URL) => {
        const url = typeof input === "string" ? input : input.toString();
        if (url === "/api/v1/auth/capabilities") return jsonResponse(AUTH_CAPABILITIES);
        if (url === "/api/v1/capabilities") return jsonResponse(SERVER_CAPABILITIES);
        if (url === "/api/v1/auth/principal") {
          callCount += 1;
          if (callCount === 1) {
            return jsonResponse({
              accountId: ACCOUNT_ID,
              displayName: "Library administrator",
              status: "active",
              capabilities: ["admin_catalog", "admin_storage"],
              automationScopes: null,
              authenticatedAtMillis: Date.UTC(2026, 10, 30, 12),
            });
          }
          return await new Promise<Response>((resolve) => {
            resolveSecondPrincipal = resolve;
          });
        }
        return jsonResponse({ error: { code: "not_found", message: "no" } }, 404);
      }),
    );

    renderBoundary("/");
    const nav = await screen.findByRole("navigation", { name: "Administration" });
    expect(within(nav).getByRole("link", { name: "Storage" })).toBeInTheDocument();
    expect(
      screen.getByRole("heading", { name: "Dashboard Overview" }),
    ).toBeInTheDocument();

    now += 31_000;
    await act(async () => {
      window.dispatchEvent(new Event("focus"));
    });

    expect(callCount).toBe(2);
    expect(
      screen.queryByText("Checking administration access"),
    ).not.toBeInTheDocument();
    expect(
      screen.getByRole("heading", { name: "Dashboard Overview" }),
    ).toBeInTheDocument();
    expect(
      screen.getByRole("navigation", { name: "Administration" }),
    ).toBeInTheDocument();

    await act(async () => {
      resolveSecondPrincipal?.(
        jsonResponse({
          accountId: ACCOUNT_ID,
          displayName: "Library administrator",
          status: "active",
          capabilities: ["admin_catalog"],
          automationScopes: null,
          authenticatedAtMillis: Date.UTC(2026, 10, 30, 12),
        }),
      );
    });

    const updatedNav = await screen.findByRole("navigation", {
      name: "Administration",
    });
    expect(
      within(updatedNav).queryByRole("link", { name: "Storage" }),
    ).not.toBeInTheDocument();
    expect(
      within(updatedNav).getByRole("link", { name: "Library" }),
    ).toBeInTheDocument();
  });

  it("still fails closed when background revalidation reports unauthorized", async () => {
    let now = 1_000_000;
    vi.spyOn(Date, "now").mockImplementation(() => now);
    let callCount = 0;
    let resolveSecondPrincipal: ((response: Response) => void) | null = null;
    vi.stubGlobal(
      "fetch",
      vi.fn(async (input: RequestInfo | URL) => {
        const url = typeof input === "string" ? input : input.toString();
        if (url === "/api/v1/auth/capabilities") return jsonResponse(AUTH_CAPABILITIES);
        if (url === "/api/v1/capabilities") return jsonResponse(SERVER_CAPABILITIES);
        if (url === "/api/v1/auth/principal") {
          callCount += 1;
          if (callCount === 1) {
            return jsonResponse({
              accountId: ACCOUNT_ID,
              displayName: "Library administrator",
              status: "active",
              capabilities: ["admin_catalog"],
              automationScopes: null,
              authenticatedAtMillis: Date.UTC(2026, 10, 30, 12),
            });
          }
          return await new Promise<Response>((resolve) => {
            resolveSecondPrincipal = resolve;
          });
        }
        return jsonResponse({ error: { code: "not_found", message: "no" } }, 404);
      }),
    );

    renderBoundary("/");
    await screen.findByRole("navigation", { name: "Administration" });

    now += 31_000;
    await act(async () => {
      window.dispatchEvent(new Event("focus"));
    });
    expect(callCount).toBe(2);
    expect(
      screen.getByRole("heading", { name: "Dashboard Overview" }),
    ).toBeInTheDocument();

    await act(async () => {
      resolveSecondPrincipal?.(
        jsonResponse({ error: { code: "forbidden", message: "revoked" } }, 403),
      );
    });

    expect(
      await screen.findByRole("heading", {
        name: "Administration access is not enabled",
      }),
    ).toBeInTheDocument();
    expect(
      screen.queryByRole("navigation", { name: "Administration" }),
    ).not.toBeInTheDocument();
  });
});

describe("principal capability mapping", () => {
  it("treats unknown capability names as denied and never as a grant", () => {
    const { map, granted } = capabilityMapFrom({
      accountId: ACCOUNT_ID,
      displayName: "Operator",
      status: "active",
      capabilities: ["admin_reports", "future_capability"],
      automationScopes: null,
      authenticatedAtMillis: null,
    });
    expect(granted).toBe(1);
    expect(map.admin_reports).toBe("granted");
    expect(map.admin_jobs).toBe("denied");
    expect(map.admin_accounts).toBe("denied");
  });
});
