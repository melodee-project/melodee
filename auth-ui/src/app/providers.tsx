import { MantineProvider } from "@mantine/core";
import type { CSSVariablesResolver } from "@mantine/core";
import type { ReactNode } from "react";
import { theme } from "./theme";

/**
 * Light-variant controls use a tinted background with coloured text. Mantine's
 * default light text shades are close to the 4.5:1 boundary on those tints, so
 * use darker AA text shades in the light scheme. The Melodee primary family is
 * tinted with the official Operations palette.
 */
const cssVariablesResolver: CSSVariablesResolver = () => ({
  variables: {},
  light: {
    "--mantine-color-melodee-light-color": "#3730a3",
    "--mantine-primary-color-light-color": "#3730a3",
    "--mantine-color-red-light-color": "#a61e1e",
    "--mantine-color-orange-light-color": "#8a3a00",
    "--mantine-color-yellow-light-color": "#5c3d00",
    "--mantine-color-gray-light-color": "#212529",
    "--mantine-color-blue-light-color": "#1864ab",
  },
  dark: {},
});

export function AppProviders({ children }: { children: ReactNode }) {
  return (
    <MantineProvider
      theme={theme}
      defaultColorScheme="auto"
      cssVariablesResolver={cssVariablesResolver}
    >
      {children}
    </MantineProvider>
  );
}
