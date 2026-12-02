import { createTheme } from "@mantine/core";

// Official Melodee Operations primary family. Shade 7 (#4338ca) is the
// documented primary and passes AA for white text.
const melodee = [
  "#eeecff",
  "#ddd8ff",
  "#c2b9ff",
  "#a79aff",
  "#8d7cff",
  "#7364f0",
  "#5a4ade",
  "#4338ca",
  "#3730a3",
  "#2a2478",
] as const;

export const theme = createTheme({
  primaryColor: "melodee",
  primaryShade: 7,
  colors: { melodee },
  defaultRadius: "md",
  fontFamily:
    "Inter, system-ui, -apple-system, 'Segoe UI', Roboto, 'Helvetica Neue', Arial, sans-serif",
  headings: {
    fontFamily:
      "Inter, system-ui, -apple-system, 'Segoe UI', Roboto, 'Helvetica Neue', Arial, sans-serif",
    fontWeight: "650",
  },
  components: {
    // Inline links must be distinguishable without relying on colour alone.
    // Components that intentionally suppress the underline (the wordmark and
    // the account nav) pass `underline="never"` explicitly.
    Anchor: { defaultProps: { underline: "always" } },
  },
});
