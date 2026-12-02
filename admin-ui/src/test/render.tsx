import type { ReactNode } from "react";
import { render } from "@testing-library/react";
import { MantineProvider } from "@mantine/core";
import { MemoryRouter } from "react-router";
import { theme } from "../app/theme";
import { ToastProvider } from "../design-system/Toast";

export function renderWithProviders(ui: ReactNode, options: { route?: string } = {}) {
  return render(
    <MantineProvider theme={theme} forceColorScheme="light">
      <ToastProvider>
        <MemoryRouter initialEntries={[options.route ?? "/"]}>{ui}</MemoryRouter>
      </ToastProvider>
    </MantineProvider>,
  );
}
