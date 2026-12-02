import {
  componentValidators,
  operationValidators,
  type ValidatorNode,
} from "./validators.generated";

export type ValidationFailure = { path: string; expected: string };

const MAX_FAILURES = 8;
const MAX_DEPTH = 64;

/**
 * Validate a response body against the generated contract schema. Unknown extra
 * object properties are accepted so a forward-compatible additive server change
 * does not break the UI; missing required properties and wrong types are
 * rejected rather than coerced. This is a contract check, not an authorization
 * check.
 */
export function validateResponse(
  operationId: string,
  status: number,
  body: unknown,
): ValidationFailure[] {
  const schema = operationValidators[operationId]?.[String(status)];
  if (!schema) {
    return [
      {
        path: "$",
        expected: `a documented success schema for ${operationId} ${status}; none is registered`,
      },
    ];
  }
  const failures: ValidationFailure[] = [];
  check(body, schema, "$", failures, 0);
  return failures;
}

export function hasSuccessSchema(operationId: string, status: number): boolean {
  return Boolean(operationValidators[operationId]?.[String(status)]);
}

export function hasJsonBodySchema(operationId: string): boolean {
  const entry = operationValidators[operationId];
  if (!entry) return false;
  return Object.keys(entry).some((key) => /^\d{3}$/.test(key));
}

function fail(failures: ValidationFailure[], path: string, expected: string): boolean {
  if (failures.length === 0) failures.push({ path, expected });
  return false;
}

function describe(value: unknown): string {
  if (value === null) return "null";
  if (Array.isArray(value)) return "array";
  return typeof value;
}

function check(
  value: unknown,
  node: ValidatorNode,
  path: string,
  failures: ValidationFailure[],
  depth: number,
): boolean {
  if (failures.length >= MAX_FAILURES) return true;
  if (depth > MAX_DEPTH) return true;
  switch (node.t) {
    case "any":
      return true;
    case "null":
      return value === null ? true : fail(failures, path, "null");
    case "ref": {
      const target = componentValidators[node.n];
      if (!target) return fail(failures, path, `known schema ${node.n}`);
      return check(value, target, path, failures, depth + 1);
    }
    case "one": {
      let best: ValidationFailure[] | null = null;
      for (const option of node.s) {
        const attempt: ValidationFailure[] = [];
        check(value, option, path, attempt, depth + 1);
        if (attempt.length === 0) return true;
        if (!best || attempt.length < best.length) best = attempt;
      }
      if (best && best[0]) failures.push(best[0]);
      return false;
    }
    case "all": {
      let ok = true;
      for (const part of node.s) {
        if (!check(value, part, path, failures, depth + 1)) ok = false;
      }
      return ok;
    }
    case "const":
      return value === node.v ? true : fail(failures, path, JSON.stringify(node.v));
    case "enum":
      return node.e.includes(value)
        ? true
        : fail(failures, path, `one of ${node.e.join("|")}`);
    case "str":
      if (typeof value !== "string") return fail(failures, path, "string");
      if (node.e && !node.e.includes(value))
        return fail(failures, path, `one of ${node.e.join("|")}`);
      return true;
    case "int":
      if (!Number.isInteger(value)) return fail(failures, path, "integer");
      if (node.e && !node.e.includes(value))
        return fail(failures, path, `one of ${node.e.join("|")}`);
      return true;
    case "num":
      if (typeof value !== "number" || !Number.isFinite(value))
        return fail(failures, path, "number");
      return true;
    case "bool":
      if (typeof value !== "boolean") return fail(failures, path, "boolean");
      return true;
    case "arr": {
      if (!Array.isArray(value)) return fail(failures, path, "array");
      let ok = true;
      for (let index = 0; index < value.length; index += 1) {
        if (!check(value[index], node.i, `${path}[${index}]`, failures, depth + 1))
          ok = false;
        if (failures.length >= MAX_FAILURES) break;
      }
      return ok;
    }
    case "obj": {
      if (typeof value !== "object" || value === null || Array.isArray(value)) {
        return fail(failures, path, `object, received ${describe(value)}`);
      }
      const record = value as Record<string, unknown>;
      let ok = true;
      for (const required of node.r ?? []) {
        if (!(required in record)) {
          ok = fail(failures, `${path}.${required}`, "required property");
          if (failures.length >= MAX_FAILURES) return ok;
        }
      }
      for (const [key, child] of Object.entries(node.p ?? {})) {
        if (!(key in record)) continue;
        if (!check(record[key], child, `${path}.${key}`, failures, depth + 1))
          ok = false;
        if (failures.length >= MAX_FAILURES) break;
      }
      if (node.a && node.a !== true) {
        for (const [key, child] of Object.entries(record)) {
          if (node.p && key in node.p) continue;
          if (!check(child, node.a, `${path}.${key}`, failures, depth + 1)) ok = false;
          if (failures.length >= MAX_FAILURES) break;
        }
      }
      return ok;
    }
  }
}

export function describeValidationFailure(failure: ValidationFailure): string {
  return `${failure.path}: expected ${failure.expected}`;
}
