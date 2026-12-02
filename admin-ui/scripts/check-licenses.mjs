#!/usr/bin/env node
// Production dependency licence allowlist.
import { readFile } from "node:fs/promises";
import { fileURLToPath } from "node:url";
import path from "node:path";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const allowed = new Set([
  "MIT",
  "ISC",
  "BSD-2-Clause",
  "BSD-3-Clause",
  "Apache-2.0",
  "0BSD",
  "CC0-1.0",
  "MIT OR Apache-2.0",
  "MIT/Apache-2.0",
  "(MIT OR Apache-2.0)",
  "BlueOak-1.0.0",
  "Unlicense",
  "CC-BY-4.0",
  "Python-2.0",
]);
const pkg = JSON.parse(await readFile(path.join(root, "package.json"), "utf8"));
const failures = [];
for (const name of Object.keys(pkg.dependencies ?? {})) {
  const manifest = JSON.parse(
    await readFile(path.join(root, "node_modules", name, "package.json"), "utf8"),
  );
  const license =
    typeof manifest.license === "string"
      ? manifest.license
      : (manifest.license?.type ?? manifest.licenses?.[0]?.type);
  if (!license) {
    failures.push(`${name}: missing licence metadata`);
    continue;
  }
  if (!allowed.has(license)) failures.push(`${name}: ${license} not allowlisted`);
}
if (failures.length > 0) {
  for (const failure of failures) console.error(`licenses:check: ${failure}`);
  process.exitCode = 1;
} else {
  console.log(
    `licenses:check: OK (${Object.keys(pkg.dependencies ?? {}).length} runtime packages)`,
  );
}
