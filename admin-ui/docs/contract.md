# API contract pin and reconciliation

Authoritative source: `api/openapi/v1/openapi.json` in this consolidated
repository, `info.version = 1.7.0`, artifact SHA-256
`f7e61d55f9c4efb021c4e68dbed8ccf15d0de97b321698b8505b635c589156e8`, 799,548 bytes,
234 paths, 287 operations, 363 schemas and 126 administrative operations.

`1.7.0` adds the audited one-way Artist merge (preview, merge and saved mapping
report), review bulk deletion, the completeness and two missing-artwork reports,
read-only Configuration and Doctor diagnostics, Jellyfin `/Users/Public` (empty
by design) and authenticated `/System/Info`, profile and avatar operations, invitation
re-issue, Track metadata/tag write-back, and the catalog report's
`tracksWithoutPreferredAsset` field. The URL major remains `/api/v1`; published
operations are preserved and no operation was removed or redefined. Development-era
revisions (`1.6.2`/`1.8.0`) remain internal history, never supported public
versions. Provenance is stored in `contracts/openapi/PROVENANCE.json`. The
vendored copy is byte-identical to the authoritative artifact.

## Vendored artifact and generation

The vendored artifact is byte-identical to the authoritative artifact. Re-vendor
and regenerate from the Admin UI directory:

```bash
cp ../api/openapi/v1/openapi.json contracts/openapi/v1/openapi.json
npm run contract:generate                         # src/api/schema.d.ts
node scripts/generate-response-validators.mjs     # src/api/validators.generated.ts
node scripts/generate-contract-matrix.mjs         # route/operation/capability evidence
npm run contract:check
```

`contract:check` fails on:

- artifact SHA/size/version mismatch;
- a changed path/operation/schema/administrative-operation count;
- any operation id referenced by the screen inventory disappearing, or a changed
  referenced-operation total;
- a stale generated type file;
- missing required schemas.

The current gate reports 287 operations, 166 referenced inventory operations and
363 schemas. The inventory's `166` is the computed total over 76 entries; update
the expected constant in `scripts/check-contract.mjs` only when the inventory
intentionally changes.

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

The authority decision for the caller's effective capabilities is the single
authenticated `GET /api/v1/auth/principal` read. Its `capabilities` array is
mapped in memory; unknown capability names are ignored, and no `403`-based
probes are made.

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
`required_automation_scope`; they are not granted by the UI. Provider circuit
operations map to `admin_providers`; Configuration and Doctor map to `admin_jobs`
(read-only, `operations.read` for automation tokens); Now Playing maps to
`admin_reports`. Review bulk deletion is interactive-only and has no automation
scope.

## Unresolved contract work

See
[`design/evidence/implementation/contract-gaps.md`](../design/evidence/implementation/contract-gaps.md).
Remaining upstream corrections are limited to the older response-code drift
(documented `200`, observed `204`), any referenced operation that still publishes
no success body, and the recorded Auth UI continuation boundary. The corrections
dry-run query, bounded artwork-prune schemas, quality-reassessment scope, the
`admin_providers` capability mismatch and the previously missing Artist, asset,
merge-journal, owner-artwork and invitation reads are resolved in 1.7.0.
