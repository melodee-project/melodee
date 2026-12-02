#!/usr/bin/env node
// Offline dependency review: deterministic lockfile shape, no non-registry
// sources, no unmet peers, and coherent framework versions. Network advisory
// audits are a separate operator command (`npm audit`), not part of this gate.
import { execFileSync } from "node:child_process";
import { readFile } from "node:fs/promises";
import { fileURLToPath } from "node:url";
import path from "node:path";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const pkg = JSON.parse(await readFile(path.join(root, "package.json"), "utf8"));
const lock = JSON.parse(await readFile(path.join(root, "package-lock.json"), "utf8"));

const problems = [];

if (lock.lockfileVersion !== 3) {
  problems.push(
    `package-lock.json lockfileVersion ${lock.lockfileVersion} (expected 3)`,
  );
}
if (lock.packages?.[""]?.name !== pkg.name) {
  problems.push("package-lock.json root package does not match package.json");
}

for (const [name, spec] of Object.entries({
  ...pkg.dependencies,
  ...pkg.devDependencies,
})) {
  if (/^(file|link|git|git\+|https?:)/.test(spec) || spec.includes("/")) {
    problems.push(`${name} uses a non-registry source: ${spec}`);
  }
}

const direct = { ...pkg.dependencies, ...pkg.devDependencies };
for (const [name, spec] of Object.entries(direct)) {
  const locked = lock.packages?.[`node_modules/${name}`]?.version;
  if (!locked) {
    problems.push(`${name} is not locked`);
    continue;
  }
  if (/^\d/.test(spec) && locked !== spec) {
    problems.push(`${name} locked at ${locked}, package.json pins ${spec}`);
  }
}

if (pkg.dependencies.react !== pkg.dependencies["react-dom"]) {
  problems.push("react and react-dom ranges differ");
}
if (pkg.dependencies["@mantine/core"] !== pkg.dependencies["@mantine/hooks"]) {
  problems.push("@mantine/core and @mantine/hooks ranges differ");
}

try {
  const output = execFileSync("npm", ["ls", "--all", "--json"], {
    cwd: root,
    encoding: "utf8",
    stdio: ["ignore", "pipe", "pipe"],
  });
  const tree = JSON.parse(output);
  if (tree.problems?.length) {
    problems.push(...tree.problems);
  }
} catch (error) {
  problems.push(`npm ls failed: ${error.message}`);
}

if (problems.length) {
  for (const problem of problems) console.error(`deps:check: ${problem}`);
  process.exit(1);
}
console.log(
  `deps:check: OK (${Object.keys(direct).length} direct dependencies, lockfile v3)`,
);
