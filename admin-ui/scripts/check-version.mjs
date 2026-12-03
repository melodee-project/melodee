#!/usr/bin/env node
// Version and release-metadata consistency gate.
import { readFile } from "node:fs/promises";
import { fileURLToPath } from "node:url";
import path from "node:path";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const fail = (message) => {
  console.error(`version:check: ${message}`);
  process.exitCode = 1;
};

const pkg = JSON.parse(await readFile(path.join(root, "package.json"), "utf8"));
const metadata = JSON.parse(
  await readFile(path.join(root, "release-metadata.json"), "utf8"),
);
const provenance = JSON.parse(
  await readFile(path.join(root, "contracts/openapi/PROVENANCE.json"), "utf8"),
);
const versionFile = (await readFile(path.join(root, "VERSION"), "utf8")).trim();

for (const [label, actual, expected] of [
  ["VERSION", versionFile, pkg.version],
  ["release-metadata.application", metadata.application, pkg.name],
  [
    "release-metadata.supportedApiContract",
    metadata.supportedApiContract,
    provenance.contractVersion,
  ],
  [
    "release-metadata.apiUpstreamCommit",
    metadata.apiUpstreamCommit,
    provenance.upstreamCommit,
  ],
]) {
  if (actual !== expected) fail(`${label} is ${actual}, expected ${expected}`);
}
if (!metadata.releaseStatus || !metadata.publication)
  fail("release status is incomplete");
if (
  metadata.apiUpstreamCommit !== null &&
  !/^[0-9a-f]{40}$/.test(metadata.apiUpstreamCommit)
)
  fail("API commit is not a full SHA or null for a consolidated content origin");
if (
  provenance.publicationStatus === "published" ||
  provenance.productionQualification === "qualified"
) {
  fail("this repository must not claim publication or production qualification");
}
if (!process.exitCode) {
  console.log(
    `version:check: OK (${pkg.version}, API ${metadata.supportedApiContract}, ${metadata.releaseStatus})`,
  );
}
