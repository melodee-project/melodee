#!/usr/bin/env node
// Repository secret/privacy hygiene gate. This is not a replacement for a
// dedicated scanner; it enforces the invariants this UI must never violate.
import { execFileSync } from "node:child_process";
import { readFile, stat } from "node:fs/promises";
import { fileURLToPath } from "node:url";
import path from "node:path";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const ALLOWLISTED_SHA256 = new Set([
  "8b1bf3f6cfbd753098e25e9e3e83fb8169c0b240c36c3a02fd0bd6917a8331f9",
]);
const TEXT_EXTENSIONS = new Set([
  ".ts",
  ".tsx",
  ".js",
  ".jsx",
  ".mjs",
  ".cjs",
  ".json",
  ".md",
  ".html",
  ".css",
  ".yml",
  ".yaml",
  ".conf",
  ".template",
  ".sh",
  ".sql",
  ".rs",
]);
const SKIP_PATHS = [
  "package-lock.json",
  "src/api/schema.d.ts",
  "contracts/openapi/v1/openapi.json",
  "contracts/openapi/PROVENANCE.json",
];

function testLike(file) {
  return (
    /(^|\/)(?:test|tests|scripts)\//.test(file) ||
    /\.test\.(?:ts|tsx|js|jsx)$/.test(file)
  );
}

function trackedFiles() {
  try {
    return execFileSync(
      "git",
      ["ls-files", "-z", "--cached", "--others", "--exclude-standard"],
      {
        cwd: root,
        encoding: "utf8",
      },
    )
      .split("\0")
      .filter(Boolean);
  } catch {
    return [];
  }
}

const files = trackedFiles().filter(
  (file) => !SKIP_PATHS.some((skip) => file === skip || file.startsWith(`${skip}/`)),
);

const findings = [];
const checks = [
  {
    name: "private key material",
    pattern: /-----BEGIN (?:RSA |EC |OPENSSH |PGP )?PRIVATE KEY-----/g,
  },
  {
    name: "bearer credential",
    pattern: /\bAuthorization\s*:\s*Bearer\s+[A-Za-z0-9._~+/-]{20,}/gi,
  },
  {
    name: "automation token assignment",
    pattern: /\bMELODEE_(?:TEST_)?AUTOMATION_TOKEN\s*[=:]\s*["']?[A-Fa-f0-9]{32,}/g,
  },
  {
    name: "cloud/provider key",
    pattern:
      /\b(?:AKIA[0-9A-Z]{16}|gh[pousr]_[A-Za-z0-9]{30,}|xox[baprs]-[A-Za-z0-9-]{10,})\b/g,
  },
  {
    name: "session/access token field",
    pattern:
      /["'](?:accessToken|sessionToken|refreshToken)["']\s*:\s*["'][A-Za-z0-9._~+/-]{24,}["']/g,
  },
  {
    name: "non-reserved email address",
    pattern:
      /\b[A-Za-z0-9._%+-]+@(?!example\.(?:test|com|org)|[^@\s]+\.test\b)[A-Za-z0-9.-]+\.[A-Za-z]{2,}\b/g,
  },
  {
    name: "cross-origin API build variable",
    pattern: /\bVITE_API_BASE_URL\b/g,
    sourceOnly: true,
  },
  {
    name: "browser persistent token storage",
    pattern: /\b(?:localStorage|indexedDB)\s*[.((]/g,
    appSourceOnly: true,
  },
];

for (const file of files) {
  const absolute = path.join(root, file);
  let info;
  try {
    info = await stat(absolute);
  } catch {
    continue;
  }
  if (!info.isFile() || info.size > 512 * 1024) continue;
  if (!TEXT_EXTENSIONS.has(path.extname(file))) continue;
  const text = await readFile(absolute, "utf8");
  for (const check of checks) {
    if (check.sourceOnly && !/\.(?:ts|tsx|js|jsx|mjs|html|conf|template)$/.test(file)) {
      continue;
    }
    if (check.appSourceOnly && testLike(file)) continue;
    check.pattern.lastIndex = 0;
    for (const match of text.matchAll(check.pattern)) {
      const value = match[0];
      const hex = /^[a-f0-9]{64}$/i.exec(value)?.[0];
      if (hex && ALLOWLISTED_SHA256.has(hex.toLowerCase())) continue;
      const line = text.slice(0, match.index).split("\n").length;
      findings.push(`${file}:${line}: ${check.name}`);
    }
  }
}

// sessionStorage is allowed only for the non-secret, allowlisted continuation
// path. Everything else must keep auth material out of browser persistence.
const allowedSessionStorage = new Set(["src/api/continuation.ts"]);
for (const file of files) {
  if (!/\.(?:ts|tsx|js|jsx|mjs)$/.test(file)) continue;
  if (allowedSessionStorage.has(file) || testLike(file)) continue;
  const text = await readFile(path.join(root, file), "utf8").catch(() => "");
  if (/\bsessionStorage\b/.test(text)) {
    findings.push(`${file}: sessionStorage outside the continuation allowlist`);
  }
}

if (findings.length) {
  for (const finding of findings) console.error(`secrets:check: ${finding}`);
  process.exit(1);
}
console.log(`secrets:check: OK (${files.length} repository text files scanned)`);
