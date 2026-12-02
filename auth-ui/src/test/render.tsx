import { render } from "@testing-library/react";
import { App } from "../app/App";
import { AppProviders } from "../app/providers";

export { emptyResponse, jsonResponse } from "./http";

export function renderAt(path: string, state: unknown = {}) {
  window.history.replaceState(state, "", path);
  return render(
    <AppProviders>
      <App />
    </AppProviders>,
  );
}
