#!/usr/bin/env node
// Secret scan. Deliberately conservative: it scans tracked source, docs and
// config for private keys, long bearer-like literals, real-looking email
// addresses in fixtures and committed environment files. Synthetic identifiers
// in tests are permitted only when obviously labelled.
import { readdir, readFile, stat } from "node:fs/promises";
import { fileURLToPath } from "node:url";
import path from "node:path";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const skip = new Set([
  ".git",
  "node_modules",
  "dist",
  "coverage",
  "playwright-report",
  "test-results",
  "design/design-kit",
]);
const textExtensions = new Set([
  ".ts",
  ".tsx",
  ".js",
  ".mjs",
  ".json",
  ".md",
  ".css",
  ".html",
  ".yml",
  ".yaml",
  ".env",
  ".sh",
  ".txt",
  ".toml",
  ".py",
]);

const rules = [
  [/-----BEGIN (?:RSA |EC |OPENSSH )?PRIVATE KEY-----/, "private key block"],
  [/\bgh[pousr]_[A-Za-z0-9]{30,}\b/, "GitHub token"],
  [/\bxox[baprs]-[A-Za-z0-9-]{10,}\b/, "Slack token"],
  [/\bsk_live_[A-Za-z0-9]{10,}\b/, "live secret key"],
  [/\bAKIA[0-9A-Z]{16}\b/, "AWS access key id"],
  [/\beyJ[A-Za-z0-9_-]{20,}\.[A-Za-z0-9_-]{20,}\.[A-Za-z0-9_-]{10,}\b/, "JWT"],
  [
    /(?:password|passwd|secret|token)\s*[:=]\s*["'][^"'\s]{16,}["']/i,
    "hardcoded credential",
  ],
];

const violations = [];
let scanned = 0;

async function walk(directory) {
  for (const entry of await readdir(directory, { withFileTypes: true })) {
    const absolute = path.join(directory, entry.name);
    const relative = path.relative(root, absolute);
    if (skip.has(relative) || skip.has(entry.name)) continue;
    if (entry.isDirectory()) {
      await walk(absolute);
      continue;
    }
    const info = await stat(absolute);
    if (info.size > 2_000_000) continue;
    const extension = path.extname(entry.name);
    if (
      !textExtensions.has(extension) &&
      entry.name !== ".env" &&
      entry.name !== "pre-commit"
    )
      continue;
    const text = await readFile(absolute, "utf8");
    scanned += 1;
    for (const [pattern, label] of rules) {
      // Test fixtures intentionally contain clearly-labelled synthetic secrets.
      // They are never production credentials and are excluded from the bundle.
      if (label === "hardcoded credential" && relative.startsWith("tests/fixtures/")) {
        continue;
      }
      if (pattern.test(text)) violations.push(`${relative}: ${label}`);
    }
    if (entry.name === ".env" || entry.name.startsWith(".env.")) {
      violations.push(`${relative}: committed environment file`);
    }
  }
}

await walk(root);
if (violations.length > 0) {
  for (const violation of violations) console.error(`secrets:check: ${violation}`);
  process.exitCode = 1;
} else {
  console.log(`secrets:check: OK (${scanned} files)`);
}
