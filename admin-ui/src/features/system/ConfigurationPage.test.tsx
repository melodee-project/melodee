import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { screen } from "@testing-library/react";
import { renderWithProviders } from "../../test/render";
import { ConfigurationPage } from "./ConfigurationPage";
import type { ConfigurationReport } from "../../api/types";

const getAdminConfiguration = vi.fn();

vi.mock("../../api/endpoints", () => ({
  getAdminConfiguration: (...args: unknown[]) => getAdminConfiguration(...args),
}));

function report(): ConfigurationReport {
  return {
    generatedAtMillis: Date.UTC(2026, 11, 12, 18),
    source: "process environment (validated at startup)",
    restartRequired: true,
    sections: [
      {
        key: "server",
        title: "Server and edge",
        values: [
          {
            key: "MELODEE_PUBLIC_BASE_URL",
            configured: true,
            value: "https://music.example.test",
            secret: false,
          },
        ],
      },
      {
        key: "mail",
        title: "Authentication mail (SMTP)",
        values: [
          {
            key: "MELODEE_SMTP_PASSWORD",
            configured: true,
            value: null,
            secret: true,
            note: "Secret; never exposed.",
          },
        ],
      },
    ],
  };
}

beforeEach(() => {
  getAdminConfiguration.mockResolvedValue(report());
});

afterEach(() => {
  vi.clearAllMocks();
});

describe("system configuration", () => {
  it("shows effective values and never renders a secret", async () => {
    renderWithProviders(<ConfigurationPage />, { route: "/system/configuration" });

    expect(
      await screen.findByRole("heading", { level: 1, name: "Configuration" }),
    ).toBeInTheDocument();
    expect(screen.getByText("https://music.example.test")).toBeInTheDocument();
    expect(screen.getByText("Redacted secret (configured)")).toBeInTheDocument();
    expect(screen.getByText("Secret; never exposed.")).toBeInTheDocument();
    expect(screen.queryByText(/smtp-password-value/i)).not.toBeInTheDocument();
  });
});
