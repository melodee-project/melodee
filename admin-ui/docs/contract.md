# API contract pin and reconciliation

Authoritative source: `api/openapi/v1/openapi.json` in this consolidated
repository, `info.version = 1.4.0`, artifact SHA-256
`997bd040bfa898b800e831d3752886d1b1c24ced785ca4b5c8d1f508075bfded`, 701072 bytes,
215 paths, 266 operations, 308 schemas and 107 administrative operations.

`1.4.0` adds administrative Artist/Release/Track deletion, account profile and
avatar operations, and the `startedAtMillis` liveness field. The URL major
remains `/api/v1`; published operations are preserved. Development-era revisions
(`1.6.2`/`1.8.0`) remain internal history, never supported public versions.
Provenance is stored in `contracts/openapi/PROVENANCE.json` and the upstream
artifact's own provenance. The vendored copy is byte-identical to the
authoritative artifact.

## Vendored artifact and generation

```bash
cp ../melodee-api/openapi/v1/openapi.json contracts/openapi/v1/openapi.json
npm run contract:generate                         # src/api/schema.d.ts
node scripts/generate-response-validators.mjs     # src/api/validators.generated.ts
node scripts/generate-contract-matrix.mjs         # route/operation/capability evidence
npm run contract:check
```

`contract:check` fails on:

- artifact SHA/size/version mismatch;
- a changed path/operation/schema/administrative-operation count;
- any of the 130 operation ids referenced by the screen inventory disappearing;
- a stale generated type file;
- missing required schemas.

## Runtime validation

`src/api/validators.generated.ts` contains compact validators for documented 2xx
JSON responses plus supplemental schemas for five operations whose success body
is absent from the artifact. Validation rejects missing required properties and
wrong types; it tolerates additional properties so an additive server change does
not break the UI. A malformed payload becomes a contract error with a request id,
not a silently coerced value.

The five supplemental schemas derive from committed Rust types; each is listed in
`contracts/supplemental-responses.json` with the source path. Real-stack
integration must compare them with the served API.

## Served-contract comparison

System Status fetches `/api/v1/openapi.json`, hashes the bytes with Web Crypto and
compares the SHA-256 and `info.version` with the pinned constants injected at
build time. A mismatch is displayed as drift; it never auto-accepts the served
document.

## Route/operation/capability matrix

`design/evidence/implementation/route-operation-capability.md` and
`operation-contracts.json` map every inventory screen to its operations, method,
path, capability, automation-scope boundary and documentation status.
Capability values derive from the committed `melodee-api` routing prefixes and
`required_automation_scope`; they are not granted by the UI.

## Unresolved contract work

See
[`design/evidence/implementation/contract-gaps.md`](../design/evidence/implementation/contract-gaps.md).
The upstream corrections needed before enabling the gated actions are listed
there, including undocumented success bodies, the corrections dry-run query, the
bounded artwork-prune schemas, the quality reassessment scope, missing reads and
the `admin_providers` capability mismatch.
