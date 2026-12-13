import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, render, screen, waitFor } from "@testing-library/react";
import { HeaderAvatar } from "./HeaderAvatar";
import { avatarInitials } from "../shared/avatar";
import { ApiError } from "../api/errors";

type AvatarImpl = (accountId: string) => Promise<Blob>;

const mocks = vi.hoisted(() => ({
  getAdminAccountAvatar: vi.fn(),
  access: {
    principal: {
      accountId: "11111111-1111-4111-8111-111111111111",
      displayName: "Ava Stone",
    } as { accountId: string; displayName: string } | null,
  },
  capability: "granted" as "granted" | "denied" | "unknown",
}));

let avatarImpl: AvatarImpl = () => Promise.reject(new Error("unexpected"));
mocks.getAdminAccountAvatar.mockImplementation((accountId: string) =>
  avatarImpl(accountId),
);

vi.mock("../features/access/access-context", () => ({
  useAdminAccess: () => ({ principal: mocks.access.principal }),
}));
vi.mock("../features/capabilities/CapabilitiesProvider", () => ({
  useCapabilities: () => ({ check: () => mocks.capability }),
}));
vi.mock("../api/endpoints", () => ({
  getAdminAccountAvatar: mocks.getAdminAccountAvatar,
}));

beforeEach(() => {
  mocks.access.principal = {
    accountId: "11111111-1111-4111-8111-111111111111",
    displayName: "Ava Stone",
  };
  mocks.capability = "granted";
  mocks.getAdminAccountAvatar.mockClear();
  avatarImpl = () => Promise.reject(new Error("unexpected"));
});

afterEach(() => {
  cleanup();
});

describe("avatarInitials", () => {
  it("uses the first and last word for a multi-word name", () => {
    expect(avatarInitials("Ava Marie Stone")).toBe("AS");
  });

  it("uses two letters for a single-word name", () => {
    expect(avatarInitials("Prince")).toBe("PR");
  });

  it("has a safe placeholder for an empty name", () => {
    expect(avatarInitials("   ")).toBe("?");
  });
});

describe("header avatar", () => {
  it("shows the account's custom avatar as an inline image", async () => {
    avatarImpl = () => Promise.resolve(new Blob(["png"], { type: "image/png" }));
    render(<HeaderAvatar />);

    const image = await screen.findByTestId("header-avatar-image");
    expect(image.getAttribute("src")).toMatch(/^data:image\/png/);
    expect(mocks.getAdminAccountAvatar).toHaveBeenCalledWith(
      "11111111-1111-4111-8111-111111111111",
    );
    expect(screen.queryByTestId("header-avatar-initials")).toBeNull();
  });

  it("falls back to initials when no custom avatar exists", async () => {
    avatarImpl = () =>
      Promise.reject(new ApiError({ kind: "http", status: 404, code: "not_found" }));
    render(<HeaderAvatar />);

    const initials = await screen.findByTestId("header-avatar-initials");
    expect(initials).toHaveTextContent("AS");
  });

  it("does not read the avatar without admin_accounts and shows initials", () => {
    mocks.capability = "denied";
    render(<HeaderAvatar />);

    expect(screen.getByTestId("header-avatar-initials")).toHaveTextContent("AS");
    expect(mocks.getAdminAccountAvatar).not.toHaveBeenCalled();
  });

  it("reacts to a late principal", async () => {
    mocks.access.principal = null;
    avatarImpl = () => Promise.resolve(new Blob(["png"], { type: "image/png" }));
    const { rerender } = render(<HeaderAvatar />);
    expect(screen.getByTestId("header-avatar-initials")).toHaveTextContent("?");

    mocks.access.principal = {
      accountId: "22222222-2222-4222-8222-222222222222",
      displayName: "Ben Okoye",
    };
    rerender(<HeaderAvatar />);

    await waitFor(() => {
      expect(screen.getByTestId("header-avatar-image")).toBeInTheDocument();
    });
    expect(mocks.getAdminAccountAvatar).toHaveBeenCalledWith(
      "22222222-2222-4222-8222-222222222222",
    );
  });
});
