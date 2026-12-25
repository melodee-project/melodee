import { afterEach } from "vitest";
import { installDiagnosticsGuard } from "./diagnostics";

import "@testing-library/jest-dom/vitest";

// The shared session protocol keeps only non-secret coordination markers in
// same-origin storage; each test starts from a clean browser storage state.
afterEach(() => {
  try {
    window.localStorage.clear();
  } catch {
    // Storage can be unavailable in a hardened test environment.
  }
});

// jsdom does not implement matchMedia or scrollIntoView; both are needed by the
// shell and Mantine's focus management. These stubs are test-only.
if (!window.matchMedia) {
  Object.defineProperty(window, "matchMedia", {
    writable: true,
    value: (query: string) => ({
      matches: false,
      media: query,
      onchange: null,
      addListener: () => undefined,
      removeListener: () => undefined,
      addEventListener: () => undefined,
      removeEventListener: () => undefined,
      dispatchEvent: () => false,
    }),
  });
}

if (!Element.prototype.scrollIntoView) {
  Element.prototype.scrollIntoView = () => undefined;
}

// Fail on unexpected React act/nesting/console diagnostics, with narrow
// per-test allowances for deliberately exercised error paths.
installDiagnosticsGuard();

// jsdom has no ResizeObserver; Mantine's Select/ScrollArea needs one.
if (!globalThis.ResizeObserver) {
  class ResizeObserverStub {
    observe(): void {}
    unobserve(): void {}
    disconnect(): void {}
  }
  Object.defineProperty(globalThis, "ResizeObserver", {
    configurable: true,
    writable: true,
    value: ResizeObserverStub,
  });
}

// jsdom does not implement document.fonts; Mantine Textarea autosize listens on it.
if (!("fonts" in document) || !document.fonts) {
  Object.defineProperty(document, "fonts", {
    configurable: true,
    writable: true,
    value: {
      addEventListener: () => undefined,
      removeEventListener: () => undefined,
      dispatchEvent: () => false,
    },
  });
}
