import { createTheme, type CSSVariablesResolver } from "@mantine/core";

/** Mantine is bridged to the approved semantic tokens rather than introducing a
 * second palette. Feature code uses CSS custom properties from tokens.css; these
 * Mantine values keep its controls and focus treatment consistent with it. */
const indigo = [
  "#eeecff",
  "#dcd8ff",
  "#c0b7ff",
  "#a294f7",
  "#8374ef",
  "#6a5aeb",
  "#4338ca",
  "#3730a3",
  "#2e2787",
  "#241f6b",
] as const;

const graphite = [
  "#f1f3fa",
  "#c3ccdf",
  "#b4bed2",
  "#98a5bd",
  "#66728b",
  "#343b4e",
  "#252a3b",
  "#1e2231",
  "#191d2a",
  "#11131e",
] as const;

export const theme = createTheme({
  primaryColor: "indigo",
  primaryShade: { light: 6, dark: 5 },
  colors: { indigo, dark: graphite },
  defaultRadius: "sm",
  fontFamily: "Inter, -apple-system, BlinkMacSystemFont, 'Segoe UI', sans-serif",
  fontFamilyMonospace: "'JetBrains Mono', 'SFMono-Regular', Consolas, monospace",
  headings: {
    fontFamily: "Inter, -apple-system, BlinkMacSystemFont, 'Segoe UI', sans-serif",
    fontWeight: "700",
  },
  fontSizes: {
    xs: "11px",
    sm: "12px",
    md: "13px",
    lg: "14px",
    xl: "16px",
  },
  spacing: {
    xs: "4px",
    sm: "8px",
    md: "12px",
    lg: "16px",
    xl: "24px",
  },
  radius: { xs: "4px", sm: "6px", md: "8px", lg: "10px", xl: "12px" },
  components: {
    TextInput: { defaultProps: { size: "sm" } },
    Textarea: { defaultProps: { size: "sm", autosize: true } },
    NumberInput: { defaultProps: { size: "sm" } },
    Select: { defaultProps: { size: "sm", comboboxProps: { withinPortal: true } } },
    MultiSelect: {
      defaultProps: { size: "sm", comboboxProps: { withinPortal: true } },
    },
    PasswordInput: { defaultProps: { size: "sm" } },
    Checkbox: { defaultProps: { size: "sm" } },
    Switch: { defaultProps: { size: "sm" } },
    Modal: {
      defaultProps: {
        centered: true,
        transitionProps: { duration: 0 },
        overlayProps: { backgroundOpacity: 0.55 },
        radius: "lg",
      },
    },
    Tooltip: { defaultProps: { openDelay: 350, withArrow: true } },
    Menu: { defaultProps: { withinPortal: true, shadow: "md" } },
    Anchor: { defaultProps: { underline: "hover" } },
    Button: { defaultProps: { radius: "sm" } },
  },
});

const lightVariables: Record<string, string> = {
  "--mantine-color-body": "var(--surface)",
  "--mantine-color-text": "var(--text)",
  "--mantine-color-dimmed": "var(--muted)",
  "--mantine-color-placeholder": "var(--muted)",
  "--mantine-color-anchor": "var(--primary-text)",
  "--mantine-color-error": "var(--danger)",
  "--mantine-color-default": "var(--surface)",
  "--mantine-color-default-hover": "var(--hover)",
  "--mantine-color-default-color": "var(--text)",
  "--mantine-color-default-border": "var(--border-control)",
  "--mantine-color-default-filled": "var(--neutral-bg)",
  "--mantine-color-blue-light": "var(--info-bg)",
  "--mantine-color-red-light": "var(--danger-bg)",
  "--mantine-color-orange-light": "var(--warning-bg)",
  "--mantine-color-green-light": "var(--success-bg)",
};

export const cssVariablesResolver: CSSVariablesResolver = () => ({
  variables: {},
  light: lightVariables,
  dark: lightVariables,
});
