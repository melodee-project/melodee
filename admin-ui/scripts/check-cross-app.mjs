#!/usr/bin/env node
// Cross-application consistency check for the duplicated security contracts.
//
// The repository deliberately has no shared workspace package, so the Melodee
// Admin UI and Auth UI each compile their own copy of the continuation contract
// and the browser session protocol. Those two copies MUST stay byte-identical:
// a one-sided change could open a redirect or reintroduce the cross-tab refresh
// race that revokes a session family. This check runs in both applications and
// fails on any divergence, so a one-sided change cannot ship.
//
// In an independently built container image the sibling application directory is
// absent. The check then reports an explicit skip instead of failing a build
// that cannot possibly contain the other application; the repository gate always
// has both directories present and therefore always enforces the invariant.

import { createHash } from "node:crypto";
import { readFile } from "node:fs/promises";
import path from "node:path";
import { fileURLToPath } from "node:url";

const scriptDirectory = path.dirname(fileURLToPath(import.meta.url));
const applicationRoot = path.dirname(scriptDirectory);
const applicationName = path.basename(applicationRoot);
const siblingName = applicationName === "admin-ui" ? "auth-ui" : "admin-ui";
const siblingRoot = path.resolve(applicationRoot, "..", siblingName);

const SHARED_FILES = [
  "scripts/check-cross-app.mjs",
  "src/shared/continuation-contract.ts",
  "src/shared/continuation-vectors.json",
  "src/shared/session-protocol.ts",
  "src/shared/session-protocol.test.ts",
];

const VECTOR_SECTIONS = [
  "parse",
  "adminContinuation",
  "authAdminContinuation",
  "authContinuation",
];

function digest(text) {
  return createHash("sha256").update(text, "utf8").digest("hex");
}

async function readText(file) {
  try {
    return await readFile(file, "utf8");
  } catch {
    return null;
  }
}

function fail(message) {
  console.error(`cross-app-contract: FAIL — ${message}`);
  process.exitCode = 1;
}

async function main() {
  const local = new Map();
  for (const relative of SHARED_FILES) {
    const text = await readText(path.join(applicationRoot, relative));
    if (text === null) {
      fail(`${applicationName} is missing required shared contract ${relative}`);
      return;
    }
    local.set(relative, text);
  }

  const vectors = JSON.parse(local.get("src/shared/continuation-vectors.json"));
  for (const section of VECTOR_SECTIONS) {
    if (!Array.isArray(vectors[section]) || vectors[section].length === 0) {
      fail(`continuation vectors have no "${section}" cases`);
      return;
    }
  }

  const siblingPackage = await readText(path.join(siblingRoot, "package.json"));
  if (siblingPackage === null) {
    console.log(
      `cross-app-contract: SKIP — ${siblingName} is not present in this build; ` +
        "the repository gate runs this check with both applications.",
    );
    return;
  }

  let mismatches = 0;
  for (const relative of SHARED_FILES) {
    const other = await readText(path.join(siblingRoot, relative));
    if (other === null) {
      console.error(
        `cross-app-contract: ${siblingName} is missing ${relative}; ` +
          "both applications must carry the identical shared contract",
      );
      mismatches += 1;
      continue;
    }
    const mine = local.get(relative);
    if (other !== mine) {
      console.error(
        `cross-app-contract: ${relative} differs between admin-ui and auth-ui ` +
          `(${digest(mine).slice(0, 12)} vs ${digest(other).slice(0, 12)})`,
      );
      mismatches += 1;
    }
  }

  if (mismatches > 0) {
    fail(
      `${mismatches} shared contract file(s) diverged; update both applications in one change`,
    );
    return;
  }
  console.log(
    `cross-app-contract: PASS — ${SHARED_FILES.length} shared contract file(s) are byte-identical ` +
      `between admin-ui and auth-ui (${vectors.parse.length} parse vectors)`,
  );
}

await main();
