#!/usr/bin/env node
// Builds the machine-readable and human route/operation/capability matrix from
// the pinned OpenAPI artifact and the design screen inventory. This is evidence,
// not a runtime dependency. Run with `node scripts/generate-contract-matrix.mjs`.
import { readFile, writeFile, mkdir } from "node:fs/promises";
import { fileURLToPath } from "node:url";
import path from "node:path";

const check = process.argv.includes("--check");
const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");

async function emit(relativePath, content) {
  const target = path.join(root, relativePath);
  if (!check) {
    await writeFile(target, content);
    return;
  }
  const current = await readFile(target, "utf8").catch(() => null);
  if (current !== content) {
    console.error(
      `contract-matrix: generated ${relativePath} is stale; run \`npm run contract:generate:matrix\``,
    );
    process.exitCode = 1;
  }
}
const document = JSON.parse(
  await readFile(path.join(root, "contracts/openapi/v1/openapi.json"), "utf8"),
);
const provenance = JSON.parse(
  await readFile(path.join(root, "contracts/openapi/PROVENANCE.json"), "utf8"),
);
const inventory = JSON.parse(
  await readFile(
    path.join(root, "design/design-kit/design/screen-inventory.json"),
    "utf8",
  ),
);
const schemas = document.components.schemas;

/** Capability required by the committed API handler, derived from the routing
 * prefix documented in melodee-api `src/http/api`. Non-admin operations require
 * no administrative capability; authenticated catalog reads need a session. */
function capabilityFor(method, servicePath) {
  if (!servicePath.startsWith("/api/v1/admin/")) return null;
  if (servicePath === "/api/v1/admin/metrics") return "admin_jobs";
  if (
    servicePath.startsWith("/api/v1/admin/jobs") ||
    servicePath.startsWith("/api/v1/admin/job-controls") ||
    servicePath.startsWith("/api/v1/admin/job-schedules") ||
    servicePath.startsWith("/api/v1/admin/notifications")
  ) {
    return "admin_jobs";
  }
  if (servicePath.startsWith("/api/v1/admin/reports/")) return "admin_reports";
  if (servicePath === "/api/v1/admin/now-playing") return "admin_reports";
  if (
    servicePath === "/api/v1/admin/configuration" ||
    servicePath === "/api/v1/admin/doctor"
  ) {
    return "admin_jobs";
  }
  if (servicePath.startsWith("/api/v1/admin/storage/")) return "admin_storage";
  if (servicePath.startsWith("/api/v1/admin/accounts")) return "admin_accounts";
  if (servicePath.startsWith("/api/v1/admin/providers/")) return "admin_providers";
  return "admin_catalog";
}

/** Automation scope required by melodee-api `required_automation_scope` for a
 * scoped token. Interactive browser sessions are capability-gated only; the UI
 * uses cookies and never stores a bearer credential. */
function automationScopeFor(method, servicePath) {
  if (servicePath.startsWith("/api/v1/auth/")) return null;
  if (servicePath === "/api/v1/admin/now-playing") {
    return method === "GET" ? "reporting.read" : null;
  }
  if (servicePath.startsWith("/api/v1/admin/reports/")) {
    return method === "GET"
      ? "reporting.read"
      : method === "POST"
        ? "operations.write"
        : null;
  }
  if (
    servicePath === "/api/v1/admin/configuration" ||
    servicePath === "/api/v1/admin/doctor"
  ) {
    return method === "GET" ? "operations.read" : null;
  }
  if (servicePath.startsWith("/api/v1/admin/providers/circuits")) {
    return method === "GET"
      ? "operations.read"
      : method === "DELETE"
        ? "operations.write"
        : null;
  }
  if (
    servicePath.startsWith("/api/v1/admin/job-controls") ||
    servicePath.startsWith("/api/v1/admin/job-schedules") ||
    servicePath.startsWith("/api/v1/admin/jobs/")
  ) {
    return method === "GET" ? "operations.read" : "operations.write";
  }
  if (servicePath === "/api/v1/admin/metrics") return "operations.read";
  if (servicePath === "/api/v1/admin/reviews/bulk-delete") {
    // Queue-driven catalog deletion is interactive-only.
    return null;
  }
  if (
    servicePath.startsWith("/api/v1/admin/accounts") ||
    servicePath.startsWith("/api/v1/admin/storage/")
  ) {
    return method === "GET" ? "operations.read" : "operations.write";
  }
  if (
    servicePath.startsWith("/api/v1/admin/artworks/") ||
    servicePath.startsWith("/api/v1/admin/corrections/") ||
    servicePath.startsWith("/api/v1/admin/reviews") ||
    servicePath.startsWith("/api/v1/admin/tracks/") ||
    servicePath.startsWith("/api/v1/admin/releases/") ||
    servicePath.startsWith("/api/v1/admin/artists/") ||
    servicePath.startsWith("/api/v1/admin/artist-merges") ||
    servicePath.startsWith("/api/v1/admin/match-decisions") ||
    servicePath.startsWith("/api/v1/admin/merges/") ||
    servicePath.startsWith("/api/v1/admin/legacy/") ||
    servicePath.startsWith("/api/v1/admin/quality/")
  ) {
    return method === "GET" ? "catalog.admin.read" : "catalog.admin.write";
  }
  if (servicePath === "/api/v1/tracks/random") {
    // Random eligible Tracks share the autoplay/listener policy.
    return method === "GET" ? "listener.read" : null;
  }
  if (
    method === "GET" &&
    (servicePath === "/api/v1/capabilities" ||
      servicePath.startsWith("/api/v1/artists") ||
      servicePath.startsWith("/api/v1/releases") ||
      servicePath.startsWith("/api/v1/tracks") ||
      servicePath === "/api/v1/favorites" ||
      servicePath === "/api/v1/search")
  ) {
    return "catalog.read";
  }
  if (method !== "GET" && servicePath.endsWith("/favorite"))
    return "catalog.favorite.write";
  if (method === "POST" && servicePath === "/api/v1/plays") return "playback.report";
  return null;
}

function resolveRef(ref) {
  return ref.replace("#/components/schemas/", "");
}

function compactSchema(schema, depth = 0) {
  if (!schema) return { type: "unknown" };
  if (schema.$ref) {
    const name = resolveRef(schema.$ref);
    if (depth >= 3) return { $ref: name };
    const target = schemas[name] ?? {};
    return { $ref: name, ...compactSchema(target, depth + 1) };
  }
  if (schema.allOf) {
    const merged = { type: "object", properties: {}, required: [] };
    for (const part of schema.allOf) {
      const value = compactSchema(part, depth + 1);
      Object.assign(merged.properties, value.properties ?? {});
      merged.required.push(...(value.required ?? []));
    }
    return merged;
  }
  if (schema.oneOf)
    return { oneOf: schema.oneOf.map((part) => compactSchema(part, depth + 1)) };
  if (schema.anyOf)
    return { anyOf: schema.anyOf.map((part) => compactSchema(part, depth + 1)) };
  const output = { type: schema.type ?? (schema.enum ? "enum" : "unknown") };
  if (schema.nullable) output.nullable = true;
  if (schema.enum) output.enum = schema.enum;
  if (schema.format) output.format = schema.format;
  if (schema.items) output.items = compactSchema(schema.items, depth + 1);
  if (schema.properties) {
    output.properties = Object.fromEntries(
      Object.entries(schema.properties).map(([key, value]) => [
        key,
        compactSchema(value, depth + 1),
      ]),
    );
    if (schema.required) output.required = schema.required;
  }
  if (schema.additionalProperties) {
    output.additionalProperties =
      schema.additionalProperties === true
        ? true
        : compactSchema(schema.additionalProperties, depth + 1);
  }
  return output;
}

const operations = new Map();
for (const [servicePath, item] of Object.entries(document.paths)) {
  for (const method of ["get", "post", "put", "patch", "delete"]) {
    const operation = item[method];
    if (!operation?.operationId) continue;
    const params = (operation.parameters ?? []).map((parameter) => ({
      name: parameter.name,
      in: parameter.in,
      required: Boolean(parameter.required),
      schema: compactSchema(parameter.schema ?? {}),
    }));
    const body = operation.requestBody
      ? Object.fromEntries(
          Object.entries(operation.requestBody.content ?? {}).map(([type, media]) => [
            type,
            compactSchema(media.schema ?? {}),
          ]),
        )
      : null;
    const success = Object.entries(operation.responses ?? {})
      .filter(([code]) => /^2/.test(code))
      .map(([code, response]) => ({
        code,
        content: Object.fromEntries(
          Object.entries(response.content ?? {}).map(([type, media]) => [
            type,
            compactSchema(media.schema ?? {}),
          ]),
        ),
      }));
    operations.set(operation.operationId, {
      operationId: operation.operationId,
      method: method.toUpperCase(),
      path: servicePath,
      tags: operation.tags ?? [],
      summary: operation.summary ?? null,
      capability: capabilityFor(method.toUpperCase(), servicePath),
      automationScope: automationScopeFor(method.toUpperCase(), servicePath),
      security: operation.security ?? [],
      parameters: params,
      requestBody: body,
      responses: success,
      documentedSuccessBody: success.some(
        ({ content }) => Object.keys(content).length > 0,
      ),
    });
  }
}

const referenced = new Set(inventory.flatMap((screen) => screen.ops));
const screens = inventory.map((screen) => ({
  id: screen.id,
  title: screen.title,
  route: screen.route,
  scope: screen.scope,
  state: screen.state,
  ops: screen.ops.map((operationId) => {
    const operation = operations.get(operationId);
    if (!operation) throw new Error(`missing operation ${operationId}`);
    return operation;
  }),
}));

const output = {
  schema: "melodee-admin-ui-operation-matrix/1",
  generatedFrom: {
    contractVersion: provenance.contractVersion,
    artifactSha256: provenance.artifactSha256,
    upstreamCommit: provenance.upstreamCommit,
  },
  capabilityRegistry: [
    "admin_jobs",
    "admin_catalog",
    "admin_storage",
    "admin_providers",
    "admin_reports",
    "admin_accounts",
  ],
  automationScopes: [
    "catalog.read",
    "catalog.favorite.write",
    "playback.report",
    "reporting.read",
    "operations.read",
    "operations.write",
    "catalog.admin.read",
    "catalog.admin.write",
  ],
  screens,
  referencedOperationCount: referenced.size,
};

if (!check) {
  await mkdir(path.join(root, "design/evidence/implementation"), { recursive: true });
}
await emit(
  "design/evidence/implementation/operation-contracts.json",
  `${JSON.stringify(output, null, 2)}\n`,
);

const lines = [
  "# Route → operation → capability matrix",
  "",
  `Generated from the pinned OpenAPI ${provenance.contractVersion} artifact` +
    ` (\`${provenance.artifactSha256}\`, ` +
    (provenance.upstreamCommit
      ? `upstream \`${provenance.upstreamCommit.slice(0, 7)}\`).`
      : "consolidated content origin)."),
  "",
  "Capability and automation-scope columns are derived from the committed",
  "`melodee-api` `src/http/api` routing prefixes and `required_automation_scope`.",
  "The admin UI authenticates with the API-owned browser cookie and cannot use",
  "automation scopes; these columns document the backend boundary and are not",
  "credentials the UI holds. The principal read establishes presentation authority;",
  "the server still enforces every request and a 403 is the enforcement result.",
  "",
  "| Screen | Route | Scope | Capability | Operation | Method | Path | Success body documented |",
  "|---|---|---|---|---|---|---|---|",
];
for (const screen of screens) {
  for (const operation of screen.ops) {
    lines.push(
      `| ${screen.id} | \`${screen.route}\` | ${screen.scope} | ` +
        `${operation.capability ?? "session"} | \`${operation.operationId}\` | ` +
        `${operation.method} | \`${operation.path}\` | ${operation.documentedSuccessBody ? "yes" : "**no**"} |`,
    );
  }
}

const undocumented = [...referenced]
  .map((id) => operations.get(id))
  .filter((operation) => !operation.documentedSuccessBody);
lines.push("", "## Operations without documented success bodies", "");
lines.push(
  `${undocumented.length} of ${referenced.size} referenced operations publish no 2xx response content.`,
  "The UI must not guess these shapes. Each is either a documented empty (204)",
  "operation or is implemented against the committed Rust response type and",
  "verified by disposable real-stack integration; see `contract-gaps.md`.",
  "",
  "| Operation | Method | Path | Documented success codes |",
  "|---|---|---|---|",
);
for (const operation of undocumented) {
  const codes = operations
    .get(operation.operationId)
    .responses.map((item) => item.code)
    .join(", ");
  lines.push(
    `| \`${operation.operationId}\` | ${operation.method} | \`${operation.path}\` | ${codes} |`,
  );
}
lines.push("");
await emit(
  "design/evidence/implementation/route-operation-capability.md",
  lines.join("\n"),
);
console.log(
  `contract-matrix: ${check ? "checked" : "OK"} (${screens.length} screens, ${referenced.size} operations, ` +
    `${undocumented.length} without documented success bodies)`,
);
