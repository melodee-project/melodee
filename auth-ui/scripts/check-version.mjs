#!/usr/bin/env node
// Release/version coherence gate for CalVer and the declared API contract.
import { readFile } from "node:fs/promises";
import { fileURLToPath } from "node:url";
import path from "node:path";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const pkg = JSON.parse(await readFile(path.join(root, "package.json"), "utf8"));
const lock = JSON.parse(await readFile(path.join(root, "package-lock.json"), "utf8"));
const metadata = JSON.parse(
  await readFile(path.join(root, "release-metadata.json"), "utf8"),
);
const versionFile = (await readFile(path.join(root, "VERSION"), "utf8")).trim();
const provenance = JSON.parse(
  await readFile(path.join(root, "contracts/openapi/PROVENANCE.json"), "utf8"),
);

const problems = [];
const calver =
  /^(?<year>\d{4})\.(?<month>[1-9]|1[0-2])\.(?<patch>\d+)(?:-rc\.(?<rc>\d+))?$/;
const parsed = calver.exec(versionFile);
if (!parsed?.groups) {
  problems.push(
    `VERSION ${versionFile} is not CalVer YYYY.M.PATCH (unpadded month) with optional -rc.N`,
  );
} else {
  if (parsed.groups.patch !== String(Number(parsed.groups.patch))) {
    problems.push("CalVer patch must be a plain non-negative integer");
  }
  if (parsed.groups.year === "0000") problems.push("CalVer year is invalid");
}
if (pkg.version !== versionFile) {
  problems.push(`package.json version ${pkg.version} != VERSION ${versionFile}`);
}
if (lock.packages?.[""]?.version !== versionFile) {
  problems.push(
    `package-lock.json root version ${lock.packages?.[""]?.version} != VERSION ${versionFile}`,
  );
}
if (metadata.version !== versionFile) {
  problems.push(
    `release-metadata version ${metadata.version} != VERSION ${versionFile}`,
  );
}
if (!["release-candidate", "initial-release"].includes(metadata.releaseStatus)) {
  problems.push(
    "releaseStatus must be release-candidate or the owner-authorized initial-release",
  );
}
if (metadata.releaseStatus === "initial-release" && !metadata.releaseDate) {
  problems.push("initial-release must carry its release date");
}
if (metadata.releaseStatus === "release-candidate" && metadata.releaseDate !== null) {
  problems.push("do not assign a release date before the actual release");
}
if (metadata.supportedApiContract !== ">=1.0.0 <2.0.0") {
  problems.push(
    `unexpected supportedApiContract ${metadata.supportedApiContract}; review the API contract`,
  );
}
if (
  metadata.contractBaseline?.version !== provenance.contractVersion ||
  metadata.contractBaseline?.commit !== provenance.upstreamCommit ||
  metadata.contractBaseline?.artifactSha256 !== provenance.artifactSha256
) {
  problems.push("release-metadata contract baseline differs from contract provenance");
}
if (
  !Array.isArray(metadata.requiredCapabilities) ||
  metadata.requiredCapabilities.length === 0
) {
  problems.push("release-metadata must declare required capabilities explicitly");
}

const dockerfile = await readFile(path.join(root, "Dockerfile"), "utf8");
for (const label of [
  "org.opencontainers.image.version",
  "org.opencontainers.image.revision",
  "io.melodee.api-contract",
  "io.melodee.release-status",
]) {
  if (!dockerfile.includes(label))
    problems.push(`Dockerfile is missing label ${label}`);
}

if (problems.length) {
  for (const problem of problems) console.error(`version:check: ${problem}`);
  process.exit(1);
}
console.log(
  `version:check: OK (${versionFile}, API ${metadata.supportedApiContract}, ${metadata.requiredCapabilities.length} capabilities)`,
);
