import { beforeEach, describe, expect, it } from "vitest";
import { screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { errorResponse, mockApi } from "../test/api";
import { emptyResponse, renderAt } from "../test/render";
import { resetOneTimeTokenCaptureForTests } from "../features/auth/one-time-token";

describe("contact verification", () => {
  beforeEach(() => {
    resetOneTimeTokenCaptureForTests();
    document.cookie = "melodee_csrf=csrf-token; Path=/";
  });

  it("does not verify on render and removes the token from the URL", async () => {
    const { calls } = mockApi(async () => {
      throw new Error("must not call the API before confirmation");
    });
    renderAt("/auth/contacts/verify?token=verify-token");
    expect(
      await screen.findByRole("button", { name: "Verify this email address" }),
    ).toBeEnabled();
    expect(calls).toHaveLength(0);
    expect(window.location.search).toBe("");
    expect(window.location.href).not.toContain("verify-token");
  });

  it("verifies exactly once on explicit action", async () => {
    const { calls } = mockApi(async (url, init) => {
      expect(url).toBe("/api/v1/auth/contacts/verify");
      expect(init?.method).toBe("POST");
      expect(JSON.parse(String(init?.body))).toEqual({ token: "verify-token" });
      return emptyResponse(204);
    });
    renderAt("/auth/contacts/verify?token=verify-token");
    await userEvent.click(
      await screen.findByRole("button", { name: "Verify this email address" }),
    );
    expect(await screen.findByText(/Email address verified/i)).toBeInTheDocument();
    expect(calls).toHaveLength(1);
  });

  it("reports an expired or used verification link", async () => {
    mockApi(async () => errorResponse(409, "contact_unavailable"));
    renderAt("/auth/contacts/verify?token=used");
    await userEvent.click(
      await screen.findByRole("button", { name: "Verify this email address" }),
    );
    expect(await screen.findByRole("alert")).toHaveTextContent(
      /invalid, expired or already used/i,
    );
  });

  it("requires a new link when the token is missing", async () => {
    mockApi(async () => undefined);
    renderAt("/auth/contacts/verify");
    expect(
      await screen.findByRole("button", { name: "Verify this email address" }),
    ).toBeDisabled();
  });
});
