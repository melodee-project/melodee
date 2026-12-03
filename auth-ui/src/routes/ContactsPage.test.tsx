import { beforeEach, describe, expect, it } from "vitest";
import { screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { errorResponse, mockApi } from "../test/api";
import { jsonResponse, renderAt } from "../test/render";
import { emptyResponse } from "../test/http";

const CONTACT = {
  id: "33333333-3333-4333-8333-333333333333",
  email: "listener@example.test",
  verified: true,
};
const UNVERIFIED = {
  id: "44444444-4444-4444-8444-444444444444",
  email: "new@example.test",
  verified: false,
};

describe("contacts", () => {
  beforeEach(() => {
    document.cookie = "melodee_csrf=csrf-token; Path=/";
  });

  it("lists verified and unverified contacts with explicit verification actions", async () => {
    mockApi(async (url) => {
      if (url === "/api/v1/auth/contacts") return jsonResponse([CONTACT, UNVERIFIED]);
      throw new Error(`unexpected ${url}`);
    });
    renderAt("/auth/account/contacts");
    expect(await screen.findByText(CONTACT.email)).toBeInTheDocument();
    expect(screen.getByText(UNVERIFIED.email)).toBeInTheDocument();
    expect(screen.getByText("Verified")).toBeInTheDocument();
    expect(screen.getByText("Unverified")).toBeInTheDocument();
    expect(
      screen.getByRole("button", { name: "Send verification again" }),
    ).toBeInTheDocument();
  });

  it("adds a contact with neutral feedback and reloads", async () => {
    let listCount = 0;
    const { calls } = mockApi(async (url, init) => {
      if (url === "/api/v1/auth/contacts" && (init?.method ?? "GET") === "GET") {
        listCount += 1;
        return jsonResponse(listCount === 1 ? [] : [UNVERIFIED]);
      }
      if (url === "/api/v1/auth/contacts" && init?.method === "POST") {
        expect((init.headers as Headers).get("X-CSRF-Token")).toBe("csrf-token");
        expect(JSON.parse(String(init.body))).toEqual({ email: "new@example.test" });
        return jsonResponse({ status: "accepted" }, 202);
      }
      throw new Error(`unexpected ${url} ${init?.method}`);
    });
    renderAt("/auth/account/contacts");
    await screen.findByText(/No contacts yet/i);
    await userEvent.type(screen.getByLabelText(/Email address/i), "new@example.test");
    await userEvent.click(
      screen.getByRole("button", { name: "Send verification email" }),
    );
    expect(
      await screen.findByText(/verification email has been sent/i),
    ).toBeInTheDocument();
    expect(await screen.findByText(UNVERIFIED.email)).toBeInTheDocument();
    expect(calls.filter((call) => call.init?.method === "POST")).toHaveLength(1);
  });

  it("uses an explicit recent-auth step-up instead of claiming success", async () => {
    const { calls } = mockApi(async (url, init) => {
      if (url === "/api/v1/auth/contacts" && (init?.method ?? "GET") === "GET") {
        return jsonResponse([]);
      }
      if (url === "/api/v1/auth/contacts" && init?.method === "POST") {
        return errorResponse(403, "reauthentication_required");
      }
      throw new Error(`unexpected ${url}`);
    });
    renderAt("/auth/account/contacts");
    await screen.findByText(/No contacts yet/i);
    await userEvent.type(screen.getByLabelText(/Email address/i), "new@example.test");
    await userEvent.click(
      screen.getByRole("button", { name: "Send verification email" }),
    );
    const dialog = await screen.findByRole("dialog");
    expect(within(dialog).getByText("Confirm it's you")).toBeInTheDocument();
    expect(
      screen.queryByText(/verification email has been sent/i),
    ).not.toBeInTheDocument();
    await userEvent.click(
      within(dialog).getByRole("button", { name: "Email me a sign-in link" }),
    );
    expect(window.location.pathname).toBe("/auth/login");
    expect(calls.filter((call) => call.init?.method === "POST")).toHaveLength(1);
  });

  it("reports an unavailable address without exposing server detail", async () => {
    mockApi(async (url, init) => {
      if (url === "/api/v1/auth/contacts" && (init?.method ?? "GET") === "GET") {
        return jsonResponse([]);
      }
      return errorResponse(409, "contact_unavailable", "address already used");
    });
    renderAt("/auth/account/contacts");
    await screen.findByText(/No contacts yet/i);
    await userEvent.type(screen.getByLabelText(/Email address/i), "taken@example.test");
    await userEvent.click(
      screen.getByRole("button", { name: "Send verification email" }),
    );
    expect(await screen.findByRole("alert")).toHaveTextContent(
      /cannot be added to this account/i,
    );
    expect(screen.queryByText("address already used")).not.toBeInTheDocument();
  });

  it("requires sign-in when the session is absent", async () => {
    mockApi(async (url) => {
      if (url === "/api/v1/auth/refresh") return errorResponse(401, "unauthenticated");
      return errorResponse(401, "unauthenticated");
    });
    renderAt("/auth/account/contacts");
    expect(await screen.findByText("Sign in to continue")).toBeInTheDocument();
  });
});

describe("contact retirement", () => {
  beforeEach(() => {
    document.cookie = "melodee_csrf=csrf-token; Path=/";
  });

  it("removes the owner's contact after explicit confirmation and reloads methods", async () => {
    let listCount = 0;
    const { calls } = mockApi(async (url, init) => {
      if (url === "/api/v1/auth/contacts" && (init?.method ?? "GET") === "GET") {
        listCount += 1;
        return jsonResponse(listCount === 1 ? [CONTACT, UNVERIFIED] : [UNVERIFIED]);
      }
      if (url === `/api/v1/auth/contacts/${CONTACT.id}` && init?.method === "DELETE") {
        expect((init.headers as Headers).get("X-CSRF-Token")).toBe("csrf-token");
        return emptyResponse(204);
      }
      throw new Error(`unexpected ${url} ${init?.method}`);
    });
    renderAt("/auth/account/contacts");
    const row = (await screen.findByText(CONTACT.email)).closest("tr");
    expect(row).not.toBeNull();
    await userEvent.click(
      within(row as HTMLElement).getByRole("button", { name: "Remove" }),
    );
    expect(await screen.findByText("Remove this contact?")).toBeInTheDocument();
    expect(
      screen.getByText(/no longer be able to receive Melodee sign-in/i),
    ).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Remove contact" }));
    expect(
      await screen.findByText(/Contact removed\. It can no longer receive/i),
    ).toBeInTheDocument();
    expect(screen.queryByText(CONTACT.email)).not.toBeInTheDocument();
    expect(screen.getByText(UNVERIFIED.email)).toBeInTheDocument();
    expect(calls.filter((call) => call.init?.method === "DELETE")).toHaveLength(1);
  });

  it("explains a last-usable-path refusal and keeps the contact", async () => {
    mockApi(async (url, init) => {
      if (url === "/api/v1/auth/contacts" && (init?.method ?? "GET") === "GET") {
        return jsonResponse([CONTACT]);
      }
      if (url === `/api/v1/auth/contacts/${CONTACT.id}` && init?.method === "DELETE") {
        return errorResponse(409, "last_usable_path");
      }
      throw new Error(`unexpected ${url} ${init?.method}`);
    });
    renderAt("/auth/account/contacts");
    await screen.findByText(CONTACT.email);
    await userEvent.click(screen.getByRole("button", { name: "Remove" }));
    await screen.findByText("Remove this contact?");
    await userEvent.click(screen.getByRole("button", { name: "Remove contact" }));
    expect(await screen.findByRole("alert")).toHaveTextContent(
      /last usable sign-in path/i,
    );
    expect(screen.getByText(CONTACT.email)).toBeInTheDocument();
    expect(screen.queryByText(/Contact removed/i)).not.toBeInTheDocument();
  });

  it("requires recent authentication before removing a contact", async () => {
    mockApi(async (url, init) => {
      if (url === "/api/v1/auth/contacts" && (init?.method ?? "GET") === "GET") {
        return jsonResponse([CONTACT]);
      }
      if (url === `/api/v1/auth/contacts/${CONTACT.id}` && init?.method === "DELETE") {
        return errorResponse(403, "reauthentication_required");
      }
      throw new Error(`unexpected ${url} ${init?.method}`);
    });
    renderAt("/auth/account/contacts");
    await screen.findByText(CONTACT.email);
    await userEvent.click(screen.getByRole("button", { name: "Remove" }));
    await screen.findByText("Remove this contact?");
    await userEvent.click(screen.getByRole("button", { name: "Remove contact" }));
    expect(await screen.findByText("Confirm it's you")).toBeInTheDocument();
    expect(window.location.pathname).toBe("/auth/account/contacts");
    expect(screen.queryByText(/Contact removed/i)).not.toBeInTheDocument();
  });
});
