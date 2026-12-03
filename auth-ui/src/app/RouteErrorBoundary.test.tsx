import { Suspense, lazy } from "react";
import { describe, expect, it } from "vitest";
import { screen } from "@testing-library/react";
import { renderWithProviders } from "../test/render";
import { RouteErrorBoundary } from "./RouteErrorBoundary";
import {
  allowDiagnostic,
  clearRecordedDiagnostics,
  expectNoUnexpectedDiagnostics,
} from "../test/diagnostics";

function Explodes(): never {
  throw new Error("Failed to fetch dynamically imported module: /assets/page.js");
}

const BrokenChunk = lazy(() =>
  Promise.reject(
    new Error("Failed to fetch dynamically imported module: /assets/page.js"),
  ),
);

describe("route failure boundary", () => {
  it("catches a chunk that fails to load and offers a manual reload", async () => {
    renderWithProviders(
      <RouteErrorBoundary>
        <Suspense fallback={<p>Loading…</p>}>
          <BrokenChunk />
        </Suspense>
      </RouteErrorBoundary>,
    );
    expect(
      await screen.findByRole("heading", { name: "This page could not be loaded" }),
    ).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Reload page" })).toBeInTheDocument();
    // Without a per-test allowance the guard fails this test: an uncaught
    // chunk-load diagnostic is never silently accepted.
    expect(() => expectNoUnexpectedDiagnostics()).toThrow(
      /Failed to fetch dynamically imported module/,
    );
    // Acknowledge the deliberate fault injection so the afterEach guard is clean.
    clearRecordedDiagnostics();
  });

  it("catches a render failure instead of leaving a blank document", () => {
    allowDiagnostic(/Failed to fetch dynamically imported module/);
    allowDiagnostic(/The above error occurred/);
    renderWithProviders(
      <RouteErrorBoundary>
        <Explodes />
      </RouteErrorBoundary>,
    );
    expect(
      screen.getByRole("heading", { name: "This page could not be loaded" }),
    ).toBeInTheDocument();
  });
});
