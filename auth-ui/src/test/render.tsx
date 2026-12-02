import { render } from "@testing-library/react";
import type { ReactNode } from "react";
import { App } from "../app/App";
import { AppProviders } from "../app/providers";

export { emptyResponse, jsonResponse } from "./http";

/** Render a component on the real Mantine provider chain without the app router. */
export function renderWithProviders(ui: ReactNode) {
  return render(<AppProviders>{ui}</AppProviders>);
}

export function renderAt(path: string, state: unknown = {}) {
  window.history.replaceState(state, "", path);
  return render(
    <AppProviders>
      <App />
    </AppProviders>,
  );
}
