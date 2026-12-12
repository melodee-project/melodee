import { afterEach, describe, expect, it, vi } from "vitest";
import { screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { renderWithProviders } from "../../test/render";
import { SignInInvitationPanel } from "./SignInInvitationPanel";
import { expectNoUnexpectedDiagnostics } from "../../test/diagnostics";
import type { AdminAccount } from "../../api/types";

const ACCOUNT_ID = "11111111-1111-4111-8111-111111111111";

function account(overrides: Partial<AdminAccount> = {}): AdminAccount {
  return {
    id: ACCOUNT_ID,
    displayName: "Angie Imported",
    status: "active",
    createdAtMillis: Date.now() - 86_400_000,
    activeSessions: 0,
    verifiedContacts: 0,
    passkeys: 0,
    capabilities: ["admin_reports"],
    ...overrides,
  };
}

function jsonResponse(body: unknown, status = 200): Response {
  return new Response(JSON.stringify(body), {
    status,
    headers: { "content-type": "application/json" },
  });
}

function mockApi(handler: () => Response) {
  const calls: { url: string; init?: RequestInit }[] = [];
  vi.stubGlobal(
    "fetch",
    vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
      const url = typeof input === "string" ? input : input.toString();
      calls.push({ url, init });
      return handler();
    }),
  );
  return { calls };
}

afterEach(() => {
  vi.unstubAllGlobals();
});

describe("sign-in invitation panel", () => {
  it("issues a replacement token for a never-enrolled account and shows it once", async () => {
    const { calls } = mockApi(() =>
      jsonResponse(
        {
          id: "22222222-2222-4222-8222-222222222222",
          accountId: ACCOUNT_ID,
          displayName: "Angie Imported",
          accountStatus: "active",
          capabilities: ["admin_reports"],
          invitedBy: "Library administrator",
          createdAtMillis: Date.now(),
          expiresAtMillis: Date.now() + 86_400_000,
          status: "pending",
          signInReady: false,
          enrollmentToken: "a".repeat(64),
          enrollmentPath: `/auth/invite?token=${"a".repeat(64)}`,
        },
        201,
      ),
    );
    const onChanged = vi.fn();
    renderWithProviders(
      <SignInInvitationPanel account={account()} onChanged={onChanged} />,
    );

    const button = screen.getByRole("button", { name: /send sign-in invitation/i });
    await userEvent.click(button);

    expect(await screen.findByText(/one-time enrollment token/i)).toBeInTheDocument();
    expect(
      screen.getByText(`/auth/invite?token=${"a".repeat(64)}`),
    ).toBeInTheDocument();
    expect(screen.getByText("a".repeat(64))).toBeInTheDocument();
    expect(screen.getByText(/cannot be retrieved again/i)).toBeInTheDocument();
    expect(calls[0]?.url).toBe(`/api/v1/admin/accounts/${ACCOUNT_ID}/invitations`);
    expect(calls[0]?.init?.method).toBe("POST");
    expect(calls[0]?.init?.body).toBe("{}");
    await waitFor(() => expect(onChanged).toHaveBeenCalled());
    expectNoUnexpectedDiagnostics();
  });

  it("does not offer an invitation to an account that already has a sign-in path", () => {
    renderWithProviders(
      <SignInInvitationPanel
        account={account({ verifiedContacts: 1 })}
        onChanged={() => {}}
      />,
    );
    expect(
      screen.queryByRole("button", { name: /send sign-in invitation/i }),
    ).toBeNull();
    expect(
      screen.getByText(/already has a verified contact or passkey/i),
    ).toBeInTheDocument();
  });

  it("does not offer an invitation to a disabled account", () => {
    renderWithProviders(
      <SignInInvitationPanel
        account={account({ status: "disabled" })}
        onChanged={() => {}}
      />,
    );
    expect(
      screen.queryByRole("button", { name: /send sign-in invitation/i }),
    ).toBeNull();
    expect(
      screen.getByText(/Enable it before issuing an invitation/i),
    ).toBeInTheDocument();
  });

  it("shows the server conflict when the account is already enrolled", async () => {
    mockApi(() =>
      jsonResponse(
        {
          error: {
            code: "sign_in_path_exists",
            message:
              "the account already has a verified contact, passkey or linked identity",
          },
        },
        409,
      ),
    );
    renderWithProviders(
      <SignInInvitationPanel account={account()} onChanged={() => {}} />,
    );

    await userEvent.click(
      screen.getByRole("button", { name: /send sign-in invitation/i }),
    );

    await waitFor(() =>
      expect(
        screen.getByText(/this account already has a sign-in path/i),
      ).toBeInTheDocument(),
    );
    expect(
      screen.getByRole("button", { name: /re-read the account/i }),
    ).toBeInTheDocument();
    expect(screen.queryByText(/one-time enrollment token/i)).toBeNull();
  });
});
