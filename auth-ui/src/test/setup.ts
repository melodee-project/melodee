import { installDiagnosticsGuard } from "./diagnostics";

import "@testing-library/jest-dom/vitest";
import { cleanup } from "@testing-library/react";
import { afterEach, vi } from "vitest";
import { resetContractDocumentCacheForTests } from "../api/capabilities";

Object.defineProperty(window, "matchMedia", {
  writable: true,
  value: vi.fn().mockImplementation((query: string) => ({
    matches: false,
    media: query,
    onchange: null,
    addListener: vi.fn(),
    removeListener: vi.fn(),
    addEventListener: vi.fn(),
    removeEventListener: vi.fn(),
    dispatchEvent: vi.fn(),
  })),
});

class ResizeObserverStub {
  observe() {}
  unobserve() {}
  disconnect() {}
}

Object.defineProperty(window, "ResizeObserver", {
  writable: true,
  value: ResizeObserverStub,
});

Object.defineProperty(window.HTMLElement.prototype, "scrollIntoView", {
  writable: true,
  value: vi.fn(),
});

// jsdom does not implement the CSS Font Loading API used by Mantine's
// autosizing textarea; provide the two listeners it registers.
if (!document.fonts) {
  Object.defineProperty(document, "fonts", {
    configurable: true,
    value: {
      addEventListener: vi.fn(),
      removeEventListener: vi.fn(),
    },
  });
}

afterEach(() => {
  cleanup();
  resetContractDocumentCacheForTests();
  window.localStorage.clear();
  window.sessionStorage.clear();
  document.cookie = "melodee_csrf=; Path=/; Max-Age=0";
  window.history.replaceState({}, "", "/");
});

// Fail on unexpected React act/nesting/console diagnostics, with narrow
// per-test allowances for deliberately exercised error paths.
installDiagnosticsGuard();
