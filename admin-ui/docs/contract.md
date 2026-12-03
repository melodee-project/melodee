# API contract pin and reconciliation

Authoritative source: `melodee-api` commit
`0267c458207082337d9baf1130deeb65f43c9d4a`, `openapi/v1/openapi.json`,
`info.version = 1.1.0`, artifact SHA-256
`f31cca80be3f71950c34aebee84e56a4e1c41da9fdbc6e78b87e300af58ba28d`, 512724 bytes,
176 paths, 201 operations, 247 schemas and 76 administrative operations.

The design kit recorded the 1.0.0 artifact blob
(`83f7ea2bbf113a10ab1d6c9bba334416aaed7017`). The 1.1.0 artifact is the
independent-review remediation candidate for that never-published 1.0.0 baseline:
public-share pagination uses opaque composite string cursors, a metadata open
starts a bounded playback-authorization window reported as
`playbackExpiresAtMillis`, and `ShareRecipientItem` reports the optional
`discNumber`. No path, operation or schema count changed. The earlier
`1.6.2`/`1.8.0` versions were internal development-era revisions, never supported
public versions. Provenance is stored in `contracts/openapi/PROVENANCE.json` and
the upstream artifact's own provenance. The sibling API worktree had uncommitted
owner changes to Rust sources; they were not modified or consumed, and the
vendored artifact's blob (`f43ae7e1f7f70e394ac4c048d02384aa39ca89a6`) matches
committed `0267c458` and the inspected working-tree file.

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
- any of the 102 operation ids referenced by the screen inventory disappearing;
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
