#!/usr/bin/env node
// Offline production dependency license review. Network vulnerability audits are
// a separate operator command; this gate makes the license set explicit.
import { execFileSync } from "node:child_process";
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import path from "node:path";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const ALLOWED = new Set([
  "MIT",
  "ISC",
  "Apache-2.0",
  "BSD-2-Clause",
  "BSD-3-Clause",
  "0BSD",
  "CC0-1.0",
  "Unlicense",
  "MPL-2.0",
]);

let tree;
try {
  tree = JSON.parse(
    execFileSync("npm", ["ls", "--omit=dev", "--all", "--json"], {
      cwd: root,
      encoding: "utf8",
      stdio: ["ignore", "pipe", "pipe"],
    }),
  );
} catch (error) {
  console.error(`licenses:check: npm ls failed: ${error.message}`);
  process.exit(1);
}

const seen = new Set();
const findings = [];

function isAllowed(license) {
  if (typeof license !== "string") return false;
  const expression = license.replaceAll("(", "").replaceAll(")", "").trim();
  if (expression === "") return false;
  return expression
    .split(/\s+(?:OR|AND)\s+|\s*\/\s*/i)
    .map((part) => part.trim())
    .filter(Boolean)
    .every((part) => ALLOWED.has(part));
}

function licenseOf(name, entry) {
  if (entry.license) return entry.license;
  try {
    const manifest = JSON.parse(
      readFileSync(path.join(root, "node_modules", name, "package.json"), "utf8"),
    );
    return manifest.license;
  } catch {
    return undefined;
  }
}

function walk(dependencies) {
  for (const [name, entry] of Object.entries(dependencies ?? {})) {
    const key = `${name}@${entry.version ?? "unknown"}`;
    if (seen.has(key)) continue;
    seen.add(key);
    const license = licenseOf(name, entry);
    if (!license) {
      findings.push(`${key}: no license field`);
    } else if (!isAllowed(license)) {
      findings.push(`${key}: ${JSON.stringify(license)} is not in the allowlist`);
    }
    walk(entry.dependencies);
  }
}

walk(tree.dependencies);
if (findings.length) {
  for (const finding of findings) console.error(`licenses:check: ${finding}`);
  process.exit(1);
}
console.log(
  `licenses:check: OK (${seen.size} production packages; ${ALLOWED.size} allowed license identifiers)`,
);
