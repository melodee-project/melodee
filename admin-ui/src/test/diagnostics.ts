import { afterEach, beforeEach } from "vitest";

/**
 * Fail a test when React or the UI emits an unexpected diagnostic.
 *
 * Passing suites previously accepted `act(...)` synchronization warnings and
 * invalid-DOM nesting errors because they only went to stderr. This guard records
 * every `console.error`/`console.warn` call made during a test and fails the test
 * afterwards unless the diagnostic was explicitly expected. Error-path tests stay
 * testable: they declare a narrow allowance with `allowDiagnostic(/…/)` instead of
 * silencing the console globally.
 */

interface Diagnostic {
  method: "error" | "warn";
  text: string;
}

let recorded: Diagnostic[] = [];
let allowed: RegExp[] = [];
let installed = false;

function stringify(value: unknown): string {
  if (value instanceof Error) return `${value.name}: ${value.message}`;
  if (typeof value === "string") return value;
  try {
    return JSON.stringify(value);
  } catch {
    return String(value);
  }
}

/**
 * Format console arguments, including React's printf-style `%s` placeholders
 * (`console.error("In HTML, %s cannot be a descendant of <%s>.", ...)`).
 */
function format(args: unknown[]): string {
  const [first, ...rest] = args;
  if (typeof first === "string" && first.includes("%s")) {
    let index = 0;
    const substituted = first.replace(/%s/g, () =>
      index < rest.length ? stringify(rest[index++]) : "%s",
    );
    return [substituted, ...rest.slice(index).map(stringify)].join(" ");
  }
  return args.map(stringify).join(" ");
}

function record(method: Diagnostic["method"], args: unknown[]): void {
  recorded.push({ method, text: format(args) });
}

export function installDiagnosticsGuard(): void {
  if (installed) return;
  installed = true;
  const originalError = console.error.bind(console);
  const originalWarn = console.warn.bind(console);

  beforeEach(() => {
    recorded = [];
    allowed = [];
    console.error = (...args: unknown[]) => {
      record("error", args);
      originalError(...args);
    };
    console.warn = (...args: unknown[]) => {
      record("warn", args);
      originalWarn(...args);
    };
  });

  afterEach(() => {
    console.error = originalError;
    console.warn = originalWarn;
    const unexpected = recorded.filter(
      (diagnostic) => !allowed.some((pattern) => pattern.test(diagnostic.text)),
    );
    recorded = [];
    allowed = [];
    if (unexpected.length > 0) {
      throw new Error(
        `Unexpected React/UI diagnostics (${unexpected.length}):\n${unexpected
          .map((diagnostic) => `[${diagnostic.method}] ${diagnostic.text}`)
          .join("\n")}`,
      );
    }
  });
}

/** Allow one expected diagnostic for the current test. */
export function allowDiagnostic(pattern: RegExp): void {
  allowed.push(pattern);
}

/** Assert now (inside the test) that no unexpected diagnostic was emitted. */
export function expectNoUnexpectedDiagnostics(): void {
  const unexpected = recorded.filter(
    (diagnostic) => !allowed.some((pattern) => pattern.test(diagnostic.text)),
  );
  if (unexpected.length > 0) {
    throw new Error(
      `Unexpected React/UI diagnostics (${unexpected.length}):\n${unexpected
        .map((diagnostic) => `[${diagnostic.method}] ${diagnostic.text}`)
        .join("\n")}`,
    );
  }
}

/** Forget recorded diagnostics so the afterEach guard stays satisfied. */
export function clearRecordedDiagnostics(): void {
  recorded = [];
  allowed = [];
}
