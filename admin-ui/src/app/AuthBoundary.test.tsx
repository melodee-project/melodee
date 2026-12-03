import { describe, expect, it } from "vitest";
import { screen } from "@testing-library/react";
import { renderWithProviders } from "../test/render";
import { AuthLoadingScreen } from "./AuthBoundary";

describe("administration boundary identity", () => {
  it("uses Melodee product identity instead of an internal application name", () => {
    renderWithProviders(<AuthLoadingScreen />);
    expect(screen.getByText("Melodee")).toBeInTheDocument();
    expect(screen.getByText("Music Server Administration")).toBeInTheDocument();
    expect(screen.queryByText(/melodee-admin-ui/i)).not.toBeInTheDocument();
    expect(screen.getByRole("status")).toHaveTextContent(/Verifying your session/);
  });
});
