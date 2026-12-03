import { beforeEach, describe, expect, it } from "vitest";
import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { errorResponse, mockApi } from "../test/api";
import { emptyResponse, jsonResponse, renderAt } from "../test/render";
import { SUPPORTED_SCOPE_IDS, describeScope } from "../features/device/scopes";

const ACCOUNT_A = "11111111-1111-4111-8111-111111111111";
const ACCOUNT_B = "22222222-2222-4222-8222-222222222222";

function approval(overrides: Record<string, unknown> = {}) {
  return {
    accountId: ACCOUNT_A,
    clientId: "melodee-cli",
    scopes: ["catalog.read"],
    expiresAtMs: Date.now() + 600_000,
    ...overrides,
  };
}

describe("device approval", () => {
  beforeEach(() => {
    document.cookie = "melodee_csrf=csrf-token; Path=/";
  });

  it("shows exactly the reviewed request and requires explicit consent", async () => {
    const { calls } = mockApi(async (url) => {
      if (url.startsWith("/api/v1/auth/device/approval")) {
        expect(url).toContain("userCode=ABCDEFGH");
        return jsonResponse(approval());
      }
      if (url === "/api/v1/auth/device/approve") {
        return jsonResponse({ scopes: ["catalog.read"] });
      }
      throw new Error(`unexpected ${url}`);
    });
    renderAt("/auth/device");
    await userEvent.type(await screen.findByLabelText(/Device code/i), "abcd efgh");
    await userEvent.click(screen.getByRole("button", { name: "Look up request" }));
    expect(await screen.findByText(ACCOUNT_A)).toBeInTheDocument();
    expect(screen.getAllByText("melodee-cli").length).toBeGreaterThan(0);
    expect(screen.getByText("Melodee CLI")).toBeInTheDocument();
    expect(screen.getByText("catalog.read")).toBeInTheDocument();
    expect(screen.getByText(/Read the music catalog/i)).toBeInTheDocument();
    expect(screen.getByText(window.location.origin)).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Approve device" })).toBeDisabled();

    await userEvent.click(screen.getByLabelText(/explicitly consent to grant them/i));
    await userEvent.click(screen.getByRole("button", { name: "Approve device" }));
    await screen.findByText("Device approved");
    const approve = calls.find((call) => call.url === "/api/v1/auth/device/approve");
    expect(JSON.parse(String(approve?.init?.body))).toEqual({
      userCode: "ABCDEFGH",
      clientId: "melodee-cli",
      scopes: ["catalog.read"],
    });
    expect((approve?.init?.headers as Headers).get("X-CSRF-Token")).toBe("csrf-token");
    expect(approve?.init?.credentials).toBe("include");
  });

  it("reports a grant whose client or scopes changed after review", async () => {
    mockApi(async (url) => {
      if (url.startsWith("/api/v1/auth/device/approval")) {
        return jsonResponse(approval());
      }
      if (url === "/api/v1/auth/device/approve") {
        return errorResponse(
          422,
          "invalid_device_request",
          "the reviewed scopes do not match this grant",
        );
      }
      throw new Error(`unexpected ${url}`);
    });
    renderAt("/auth/device");
    await userEvent.type(await screen.findByLabelText(/Device code/i), "ABCD-EFGH");
    await userEvent.click(screen.getByRole("button", { name: "Look up request" }));
    await userEvent.click(
      await screen.findByLabelText(/explicitly consent to grant them/i),
    );
    await userEvent.click(screen.getByRole("button", { name: "Approve device" }));
    expect(
      await screen.findByText(/changed after you reviewed it/i),
    ).toBeInTheDocument();
    expect(screen.queryByText("Device approved")).not.toBeInTheDocument();
    expect(screen.getByLabelText(/Device code/i)).toBeInTheDocument();
  });

  it("denies without consent and does not approve", async () => {
    const { calls } = mockApi(async (url) => {
      if (url.startsWith("/api/v1/auth/device/approval")) {
        return jsonResponse(approval({ scopes: ["operations.write"] }));
      }
      if (url === "/api/v1/auth/device/deny") return emptyResponse(204);
      throw new Error(`unexpected ${url}`);
    });
    renderAt("/auth/device");
    await userEvent.type(await screen.findByLabelText(/Device code/i), "DENY-CODE");
    await userEvent.click(screen.getByRole("button", { name: "Look up request" }));
    await screen.findByText("operations.write");
    expect(screen.getAllByText(/Elevated access/i).length).toBeGreaterThan(0);
    await userEvent.click(screen.getByRole("button", { name: "Deny" }));
    await screen.findByText("Device denied");
    expect(calls.some((call) => call.url === "/api/v1/auth/device/deny")).toBe(true);
    expect(calls.some((call) => call.url === "/api/v1/auth/device/approve")).toBe(
      false,
    );
    expect(screen.getByText(/No credential was issued/i)).toBeInTheDocument();
    expect(screen.getByText(/denying grants no access/i)).toBeInTheDocument();
  });

  it("resets consent and the snapshot when the device code changes", async () => {
    mockApi(async (url) => {
      if (url.includes("userCode=AAAAAAAA")) return jsonResponse(approval());
      if (url.includes("userCode=BBBBBBBB")) {
        return jsonResponse(
          approval({ accountId: ACCOUNT_B, scopes: ["catalog.favorite.write"] }),
        );
      }
      throw new Error(`unexpected ${url}`);
    });
    renderAt("/auth/device");
    const input = await screen.findByLabelText(/Device code/i);
    await userEvent.type(input, "AAAAAAAA");
    await userEvent.click(screen.getByRole("button", { name: "Look up request" }));
    await screen.findByText(ACCOUNT_A);
    await userEvent.click(screen.getByLabelText(/explicitly consent to grant them/i));
    await userEvent.clear(input);
    await userEvent.type(input, "BBBBBBBB");
    expect(screen.queryByText(ACCOUNT_A)).not.toBeInTheDocument();
    expect(screen.queryByText(/explicitly consent/i)).not.toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Look up request" }));
    await screen.findByText(ACCOUNT_B);
    expect(
      screen.getByLabelText(/explicitly consent to grant them/i),
    ).not.toBeChecked();
    expect(screen.getByRole("button", { name: "Approve device" })).toBeDisabled();
  });

  it("ignores a stale lookup response after a newer lookup", async () => {
    let resolveFirst: (value: Response) => void = () => undefined;
    let resolveSecond: (value: Response) => void = () => undefined;
    mockApi((url) => {
      if (url.includes("userCode=AAAAAAAA")) {
        return new Promise<Response>((resolve) => {
          resolveFirst = resolve;
        });
      }
      if (url.includes("userCode=BBBBBBBB")) {
        return new Promise<Response>((resolve) => {
          resolveSecond = resolve;
        });
      }
      throw new Error(`unexpected ${url}`);
    });
    renderAt("/auth/device");
    const input = await screen.findByLabelText(/Device code/i);
    await userEvent.type(input, "AAAAAAAA");
    await userEvent.click(screen.getByRole("button", { name: "Look up request" }));
    await userEvent.clear(input);
    await userEvent.type(input, "BBBBBBBB");
    await userEvent.click(screen.getByRole("button", { name: "Look up request" }));
    resolveFirst(jsonResponse(approval()));
    await waitFor(() => expect(screen.queryByText(ACCOUNT_A)).not.toBeInTheDocument());
    resolveSecond(jsonResponse(approval({ accountId: ACCOUNT_B })));
    expect(await screen.findByText(ACCOUNT_B)).toBeInTheDocument();
  });

  it("never approves an expired request locally", async () => {
    mockApi(async () => jsonResponse(approval({ expiresAtMs: Date.now() - 1_000 })));
    renderAt("/auth/device");
    await userEvent.type(await screen.findByLabelText(/Device code/i), "EXPIRED1");
    await userEvent.click(screen.getByRole("button", { name: "Look up request" }));
    expect(
      await screen.findByText(/This device request has expired/i),
    ).toBeInTheDocument();
    expect(screen.queryByText(ACCOUNT_A)).not.toBeInTheDocument();
  });

  it("blocks approval when a permission is unknown", async () => {
    mockApi(async () =>
      jsonResponse(approval({ scopes: ["catalog.read", "future.scope"] })),
    );
    renderAt("/auth/device");
    await userEvent.type(await screen.findByLabelText(/Device code/i), "UNKNOWN1");
    await userEvent.click(screen.getByRole("button", { name: "Look up request" }));
    expect((await screen.findAllByText(/does not understand/i)).length).toBeGreaterThan(
      0,
    );
    expect(screen.getByRole("button", { name: "Approve device" })).toBeDisabled();
    expect(screen.getByLabelText(/explicitly consent to grant them/i)).toBeDisabled();
  });

  it("prompts a step-up and never auto-approves after it", async () => {
    const { calls } = mockApi(async (url) => {
      if (url.startsWith("/api/v1/auth/device/approval")) {
        return jsonResponse(approval());
      }
      if (url === "/api/v1/auth/device/approve") {
        return errorResponse(403, "reauthentication_required");
      }
      throw new Error(`unexpected ${url}`);
    });
    renderAt("/auth/device");
    await userEvent.type(await screen.findByLabelText(/Device code/i), "STEPUP12");
    await userEvent.click(screen.getByRole("button", { name: "Look up request" }));
    await screen.findByText(ACCOUNT_A);
    await userEvent.click(screen.getByLabelText(/explicitly consent to grant them/i));
    await userEvent.click(screen.getByRole("button", { name: "Approve device" }));
    const dialog = await screen.findByRole("dialog");
    expect(
      within(dialog).getByRole("heading", { level: 2, name: "Confirm it's you" }),
    ).toBeInTheDocument();
    expect(within(dialog).queryByRole("heading", { level: 3 })).not.toBeInTheDocument();
    expect(screen.queryByText("Device approved")).not.toBeInTheDocument();
    await userEvent.click(
      within(dialog).getByRole("button", { name: "Email me a sign-in link" }),
    );
    await waitFor(() => expect(window.location.pathname).toBe("/auth/login"));
    expect(
      calls.filter((call) => call.url === "/api/v1/auth/device/approve"),
    ).toHaveLength(1);
  });

  it("asks for sign-in on a 401 lookup without rendering another form", async () => {
    mockApi(
      async (url) => {
        if (url === "/api/v1/auth/refresh")
          return errorResponse(401, "unauthenticated");
        return errorResponse(401, "unauthenticated");
      },
      { session: "anonymous" },
    );
    renderAt("/auth/device");
    expect(await screen.findByText(/You are not signed in/i)).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Sign out" })).not.toBeInTheDocument();
    await userEvent.type(await screen.findByLabelText(/Device code/i), "SESSION1");
    await userEvent.click(screen.getByRole("button", { name: "Look up request" }));
    expect(
      await screen.findByText(/does not have an active Melodee session/i),
    ).toBeInTheDocument();
    expect(
      screen.getByRole("button", { name: "Sign in to Melodee" }),
    ).toBeInTheDocument();
    expect(screen.queryByText("raw detail")).not.toBeInTheDocument();
  });

  it("does not report sign-out success when the request fails", async () => {
    mockApi(async () => {
      throw new TypeError("network down");
    });
    renderAt("/auth/device");
    await userEvent.click(await screen.findByRole("button", { name: "Sign out" }));
    expect(
      await screen.findByText(/Sign out could not be confirmed/i),
    ).toBeInTheDocument();
    expect(window.location.pathname).toBe("/auth/device");
  });

  it("navigates only after a confirmed sign-out", async () => {
    mockApi(async (url) => {
      if (url === "/api/v1/auth/logout") return emptyResponse(204);
      throw new Error(`unexpected ${url}`);
    });
    renderAt("/auth/device");
    await userEvent.click(await screen.findByRole("button", { name: "Sign out" }));
    expect(await screen.findByText("You have signed out.")).toBeInTheDocument();
    expect(window.location.pathname).toBe("/auth/login");
  });

  it("prevents double submission of an approval", async () => {
    let resolveApprove: (value: Response) => void = () => undefined;
    const { calls } = mockApi((url) => {
      if (url.startsWith("/api/v1/auth/device/approval")) {
        return Promise.resolve(jsonResponse(approval()));
      }
      if (url === "/api/v1/auth/device/approve") {
        return new Promise<Response>((resolve) => {
          resolveApprove = resolve;
        });
      }
      throw new Error(`unexpected ${url}`);
    });
    renderAt("/auth/device");
    await userEvent.type(await screen.findByLabelText(/Device code/i), "DOUBLE12");
    await userEvent.click(screen.getByRole("button", { name: "Look up request" }));
    await screen.findByText(ACCOUNT_A);
    await userEvent.click(screen.getByLabelText(/explicitly consent to grant them/i));
    await userEvent.click(screen.getByRole("button", { name: "Approve device" }));
    await userEvent.click(screen.getByRole("button", { name: "Approve device" }));
    expect(
      calls.filter((call) => call.url === "/api/v1/auth/device/approve"),
    ).toHaveLength(1);
    resolveApprove(jsonResponse({ scopes: ["catalog.read"] }));
    await screen.findByText("Device approved");
  });

  it("does not claim a decision when the transport outcome is unknown", async () => {
    mockApi(async (url) => {
      if (url.startsWith("/api/v1/auth/device/approval")) {
        return jsonResponse(approval());
      }
      if (url === "/api/v1/auth/device/approve") {
        throw new TypeError("connection reset");
      }
      throw new Error(`unexpected ${url}`);
    });
    renderAt("/auth/device");
    await userEvent.type(await screen.findByLabelText(/Device code/i), "AMBIGUOUS");
    await userEvent.click(screen.getByRole("button", { name: "Look up request" }));
    await screen.findByText(ACCOUNT_A);
    await userEvent.click(screen.getByLabelText(/explicitly consent to grant them/i));
    await userEvent.click(screen.getByRole("button", { name: "Approve device" }));
    expect(
      await screen.findByText(/result could not be confirmed/i),
    ).toBeInTheDocument();
    expect(screen.queryByText("Device approved")).not.toBeInTheDocument();
  });

  it("reports an already-invalid session on logout without claiming success", async () => {
    mockApi(async (url) => {
      if (url === "/api/v1/auth/refresh") return errorResponse(401, "unauthenticated");
      return errorResponse(401, "unauthenticated");
    });
    renderAt("/auth/device");
    await userEvent.click(await screen.findByRole("button", { name: "Sign out" }));
    expect(await screen.findByText("You were already signed out.")).toBeInTheDocument();
  });

  it("reports an unknown or expired code without a review", async () => {
    mockApi(async () => errorResponse(404, "not_found", "device code not found"));
    renderAt("/auth/device");
    await userEvent.type(await screen.findByLabelText(/Device code/i), "UNKNOWN9");
    await userEvent.click(screen.getByRole("button", { name: "Look up request" }));
    expect(await screen.findByText(/unknown or has expired/i)).toBeInTheDocument();
    expect(screen.queryByText("Review this request")).not.toBeInTheDocument();
    expect(screen.queryByText("Device approved")).not.toBeInTheDocument();
  });

  it("reports lookup rate limiting without a review", async () => {
    mockApi(async () =>
      errorResponse(429, "too_many_device_attempts", "too many attempts"),
    );
    renderAt("/auth/device");
    await userEvent.type(await screen.findByLabelText(/Device code/i), "RATELIM1");
    await userEvent.click(screen.getByRole("button", { name: "Look up request" }));
    expect(
      await screen.findByText(/Too many device approval attempts/i),
    ).toBeInTheDocument();
    expect(screen.queryByText("Review this request")).not.toBeInTheDocument();
  });

  it("presents every supported scope as a human outcome with its exact identifier", async () => {
    mockApi(async (url) => {
      if (url.startsWith("/api/v1/auth/device/approval")) {
        return jsonResponse(approval({ scopes: [...SUPPORTED_SCOPE_IDS] }));
      }
      throw new Error(`unexpected ${url}`);
    });
    renderAt("/auth/device");
    await userEvent.type(await screen.findByLabelText(/Device code/i), "ALLSCOPE");
    await userEvent.click(screen.getByRole("button", { name: "Look up request" }));
    await screen.findByText("Review this request");
    for (const scope of SUPPORTED_SCOPE_IDS) {
      const description = describeScope(scope);
      if (!description) throw new Error(`missing reviewed scope ${scope}`);
      expect(screen.getByText(scope)).toBeInTheDocument();
      expect(screen.getByText(description.label)).toBeInTheDocument();
      expect(screen.getByText(description.description)).toBeInTheDocument();
    }
    expect(screen.queryByText("Unknown permission")).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Approve device" })).toBeDisabled();
  });

  it("clears consent when client, scopes or expiry change on a new lookup", async () => {
    let lookups = 0;
    mockApi(async (url) => {
      if (!url.startsWith("/api/v1/auth/device/approval")) {
        throw new Error(`unexpected ${url}`);
      }
      lookups += 1;
      return jsonResponse(
        lookups === 1
          ? approval()
          : approval({
              clientId: "melodee-automation",
              scopes: ["providers.read"],
              expiresAtMs: Date.now() + 900_000,
            }),
      );
    });
    renderAt("/auth/device");
    const input = await screen.findByLabelText(/Device code/i);
    await userEvent.type(input, "CHANGING");
    await userEvent.click(screen.getByRole("button", { name: "Look up request" }));
    await screen.findByText("Review this request");
    const consent = screen.getByLabelText(/explicitly consent to grant them/i);
    await userEvent.click(consent);
    expect(consent).toBeChecked();
    expect(screen.getByRole("button", { name: "Approve device" })).toBeEnabled();

    await userEvent.click(screen.getByRole("button", { name: "Look up request" }));
    await screen.findByText("View provider health");
    expect(screen.queryByText("Read the music catalog")).not.toBeInTheDocument();
    expect(screen.getAllByText("melodee-automation").length).toBeGreaterThan(0);
    expect(
      screen.getByLabelText(/explicitly consent to grant them/i),
    ).not.toBeChecked();
    expect(screen.getByRole("button", { name: "Approve device" })).toBeDisabled();
  });

  it("allows keyboard consent and announces the approved decision", async () => {
    mockApi(async (url) => {
      if (url.startsWith("/api/v1/auth/device/approval")) {
        return jsonResponse(approval());
      }
      if (url === "/api/v1/auth/device/approve") {
        return jsonResponse({ scopes: ["catalog.read"] });
      }
      throw new Error(`unexpected ${url}`);
    });
    renderAt("/auth/device");
    await userEvent.type(await screen.findByLabelText(/Device code/i), "KEYBOARD");
    await userEvent.click(screen.getByRole("button", { name: "Look up request" }));
    const consent = await screen.findByLabelText(/explicitly consent to grant them/i);
    consent.focus();
    await userEvent.keyboard(" ");
    expect(consent).toBeChecked();
    await userEvent.click(screen.getByRole("button", { name: "Approve device" }));
    const announcement = await screen.findByRole("status");
    expect(announcement).toHaveTextContent("Device approved");
    expect(announcement).toHaveTextContent("No credential is shown here");
  });
});
