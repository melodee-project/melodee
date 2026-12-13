import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { screen } from "@testing-library/react";
import { renderWithProviders } from "../../test/render";
import { DoctorPage } from "./DoctorPage";
import type { DoctorReport } from "../../api/types";

const getAdminDoctor = vi.fn();

vi.mock("../../api/endpoints", () => ({
  getAdminDoctor: (...args: unknown[]) => getAdminDoctor(...args),
}));

function report(): DoctorReport {
  return {
    generatedAtMillis: Date.UTC(2026, 11, 12, 18),
    overall: "degraded",
    checks: [
      {
        key: "database",
        title: "Database connectivity",
        status: "ok",
        summary: "PostgreSQL accepted a bounded query",
        latencyMs: 3,
      },
      {
        key: "storage",
        title: "Storage volumes",
        status: "warn",
        summary: "One volume is missing",
        detail: "missing=1",
        remediation: "Mount the missing volume.",
      },
      {
        key: "mail",
        title: "Authentication mail",
        status: "not_configured",
        summary: "SMTP is not configured",
      },
    ],
  };
}

beforeEach(() => {
  getAdminDoctor.mockResolvedValue(report());
});

afterEach(() => {
  vi.clearAllMocks();
});

describe("system doctor", () => {
  it("renders the aggregate status, every check and its remediation", async () => {
    renderWithProviders(<DoctorPage />, { route: "/system/doctor" });

    expect(
      await screen.findByRole("heading", { level: 1, name: "System Doctor" }),
    ).toBeInTheDocument();
    expect(screen.getByText("The system is degraded")).toBeInTheDocument();
    expect(
      screen.getByRole("table", { name: "System doctor checks" }),
    ).toBeInTheDocument();
    expect(screen.getByText("Storage volumes")).toBeInTheDocument();
    expect(screen.getByText("Mount the missing volume.")).toBeInTheDocument();
    expect(screen.getByText("3 ms")).toBeInTheDocument();
    expect(screen.getAllByText("Not configured").length).toBeGreaterThanOrEqual(1);
  });
});
