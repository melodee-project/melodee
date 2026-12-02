#!/usr/bin/env node
// Dependency integrity gate: deterministic lockfile, no git/file/URL specs,
// no install scripts in runtime dependencies, and no duplicate React copies.
import { readFile } from "node:fs/promises";
import { existsSync } from "node:fs";
import { fileURLToPath } from "node:url";
import path from "node:path";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const pkg = JSON.parse(await readFile(path.join(root, "package.json"), "utf8"));
const lockPath = path.join(root, "package-lock.json");
const failures = [];

if (!existsSync(lockPath)) failures.push("package-lock.json is missing");
const lock = JSON.parse(await readFile(lockPath, "utf8"));
if (lock.lockfileVersion !== 3)
  failures.push(`unexpected lockfile version ${lock.lockfileVersion}`);

for (const section of ["dependencies", "devDependencies"]) {
  for (const [name, spec] of Object.entries(pkg[section] ?? {})) {
    if (/^(?:git|https?|file|link):/.test(spec) || spec.includes("github:")) {
      failures.push(`${name}: non-registry spec ${spec}`);
    }
    if (!lock.packages?.[`node_modules/${name}`])
      failures.push(`${name}: absent from lockfile`);
  }
}

for (const [name, manifest] of Object.entries(lock.packages ?? {})) {
  if (!name.startsWith("node_modules/")) continue;
  if (manifest.hasInstallScript && manifest.dev !== true) {
    failures.push(`${name}: runtime dependency has an install script`);
  }
}

const reactEntries = Object.keys(lock.packages ?? {}).filter(
  (name) => name === "node_modules/react" || name.endsWith("/node_modules/react"),
);
if (reactEntries.length > 1)
  failures.push(`duplicate React installations: ${reactEntries.join(", ")}`);

if (failures.length > 0) {
  for (const failure of failures) console.error(`deps:check: ${failure}`);
  process.exitCode = 1;
} else {
  console.log(
    `deps:check: OK (${Object.keys(lock.packages ?? {}).length} locked packages)`,
  );
}
