import {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useMemo,
  useState,
  type ReactNode,
} from "react";
import { MantineProvider } from "@mantine/core";
import { cssVariablesResolver, theme } from "./theme";

export type AppearanceMode = "system" | "light" | "dark";
export type ResolvedTheme = "light" | "dark";

const STORAGE_KEY = "melodee-admin-ui.appearance";
const THEME_MEDIA = "(prefers-color-scheme: dark)";

type AppearanceContextValue = {
  mode: AppearanceMode;
  resolved: ResolvedTheme;
  setMode: (mode: AppearanceMode) => void;
};

const AppearanceContext = createContext<AppearanceContextValue | null>(null);

function readStoredMode(): AppearanceMode {
  try {
    const stored = localStorage.getItem(STORAGE_KEY);
    if (stored === "light" || stored === "dark" || stored === "system") return stored;
  } catch {
    // Storage may be disabled; system is the safe default.
  }
  return "system";
}

function systemTheme(): ResolvedTheme {
  if (typeof window === "undefined" || !window.matchMedia) return "light";
  return window.matchMedia(THEME_MEDIA).matches ? "dark" : "light";
}

export function AppearanceProvider({ children }: { children: ReactNode }) {
  const [mode, setModeState] = useState<AppearanceMode>(() => readStoredMode());
  const [system, setSystem] = useState<ResolvedTheme>(() => systemTheme());
  const resolved: ResolvedTheme = mode === "system" ? system : mode;

  useEffect(() => {
    const media = window.matchMedia(THEME_MEDIA);
    const listener = (event: MediaQueryListEvent) => {
      setSystem(event.matches ? "dark" : "light");
    };
    media.addEventListener("change", listener);
    return () => media.removeEventListener("change", listener);
  }, []);

  useEffect(() => {
    document.documentElement.dataset.theme = resolved;
    document.documentElement.dataset.themeMode = mode;
  }, [resolved, mode]);

  const setMode = useCallback((next: AppearanceMode) => {
    setModeState(next);
    try {
      localStorage.setItem(STORAGE_KEY, next);
    } catch {
      // Persisting a non-sensitive preference is optional.
    }
  }, []);

  const value = useMemo(() => ({ mode, resolved, setMode }), [mode, resolved, setMode]);

  return (
    <AppearanceContext.Provider value={value}>
      <MantineProvider
        theme={theme}
        forceColorScheme={resolved}
        defaultColorScheme={resolved}
        cssVariablesResolver={cssVariablesResolver}
        withCssVariables
        withGlobalClasses={false}
      >
        {children}
      </MantineProvider>
    </AppearanceContext.Provider>
  );
}

export function useAppearance(): AppearanceContextValue {
  const context = useContext(AppearanceContext);
  if (!context) throw new Error("useAppearance must be used inside AppearanceProvider");
  return context;
}
