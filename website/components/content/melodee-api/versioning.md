---
title: "Native API versioning and OpenAPI contract"
sidebar_label: "Versioning"
slug: "/melodee-api/versioning/"
custom_edit_url: null
---

<div class="component-provenance" data-component="melodee-api" data-source-path="api">
<strong>Imported component documentation.</strong> Source: <a href="https://github.com/melodee-project/melodee/tree/main/api">melodee-project/melodee</a> under <code>api/</code>. No source commit is pinned; the exact imported content is recorded by SHA-256 in the component manifest. Version <code>1.2.0</code>. License MIT. Status: implemented-and-automatically-verified candidate; not published, deployed or production-qualified. This is the component's documentation, not proof of a distribution release or production qualification.
</div>

The native API is versioned by URL major version (`/api/v1`) and by Semantic
Versioning for release and contract metadata. The first official release baseline
is **1.2.0** (the additive Dynamic Playlist feature candidate; 1.0.0/1.1.0/1.2.0 were never published); the ecosystem policy is recorded in
[ADR-0016](https://github.com/melodee-project/melodee/blob/main/design/ADR/0016-ecosystem-versioning.md).

## Current release baseline

The authoritative machine-readable contract is checked in at
[`openapi/v1/openapi.json`](/api-reference/) and is served at
`GET /api/v1/openapi.json` (no authentication) with:

- `X-Melodee-API-Version: 1.2.0`
- `ETag: "openapi-1.2.0"`
- `Content-Type: application/json`

| Item | Value |
|---|---|
| Contract version | `1.2.0` |
| URL major | `1` |
| SHA-256 | 3434f3fdb02aa86d1878a3cb55a7f59a6d7269bcba9238fb4e07156abfb4fec9 |
| Artifact bytes | 512,724 |
| Paths / operations | 176 / 201 |
| Administrative operations | 90 |
| Schemas | 247 |
| Source development revision | `f77dba9ea1b85bece26cb72b19088f3f41087371` |

1.0.0 is preserved unchanged as the prepared baseline. 1.2.0 is the additive
Dynamic Playlist feature candidate over the unpublished 1.1.0 correction; 1.1.0 remains the
independent-audit corrective candidate. It restores legacy request compatibility
(device approval without `clientId`/`scopes`, optional prune bodies, legacy Track
UUID cursors), documents search continuation and the session-list response, and
marks additive response fields optional. The `AutomationScope` enum retains the
12-value remediation vocabulary; exhaustive clients must treat unknown scope
values as unsupported. The URL major remains `/api/v1`; this MINOR bump records
additive surface and behavior, not a published release. Production qualification
remains separate.

Full provenance is recorded in
[`openapi/v1/PROVENANCE.json`](https://github.com/melodee-project/melodee/blob/main/api/openapi/v1/PROVENANCE.json). The runtime version
(`/healthz`, `/api/v1/capabilities`, `/api/v1/admin/metrics` and
`melodee-api --version`) is the same Cargo package version.

The release baseline is **not published and not production-qualified**. No
container image, package, GitHub release or API release tag has been created for
it. `openapi/v1/PROVENANCE.json` records that state explicitly.

## Versioning rules

`info.version` is `MAJOR.MINOR.PATCH` and equals the `melodee-api` release
version:

- **PATCH** — backward-compatible corrections.
- **MINOR** — backward-compatible additions such as new optional fields,
  optional parameters or operations.
- **MAJOR** — breaking API contract changes. A MAJOR change requires a new URL
  major (`/api/v2`); published operations are never removed or redefined in place
  under an existing URL major.

`x-melodee-api-major` is the URL major (`1`). The `/api/v1` namespace is preserved.

A release candidate may be built as an artifact version `1.0.0-rc.N` for
verification; the OpenAPI contract baseline remains `1.0.0`. An RC is not a
supported release and is not published as one.

## Development-era history

Before the first official release, the native contract was revised repeatedly
while the backend was implemented: `1.1.0`, `1.1.0`, `1.6.0`–`1.6.2`, `1.7.0` and
finally `1.8.0`. These were **internal pre-release engineering revisions**. They
were never published as supported public API versions, and no API release tag
exists for them. They remain preserved in Git history, the changelog,
`design/evidence/implementation/` and the comparison below.

The 1.8.0 development artifact (source revision
`99148fd3fb5b76ea63e3c65ad60fe618e7037148`, SHA-256
`95ef6337e5167d46989d2ada9ac82481e40fa85f7dfdd51914991e43d7ae05b0`) is not the
authoritative baseline. The reset changes only release metadata:

- [human-readable comparison](https://github.com/melodee-project/melodee/blob/main/api/design/evidence/implementation/openapi-diff-1.8.0-to-1.0.0.md)
- [machine-readable comparison](https://github.com/melodee-project/melodee/blob/main/api/design/evidence/implementation/openapi-diff-1.8.0-to-1.0.0.json)

The comparison proves that all 179 paths, 204 operations, 251 schemas, security,
pagination, error and streaming behavior are unchanged. Clients pinned to a
development-era revision must adopt the 1.0.0 artifact explicitly. A client must
not auto-select the numerically highest version, reject 1.0.0 because
`1.0.0 < 1.8.0`, or add a permanent arbitrary downgrade bypass.

## Compatibility and client negotiation

Clients should fetch `/api/v1/openapi.json` (or consume the pinned artifact) and
compare the URL major with `/api/v1/capabilities.apiVersion` before using an
operation. `capabilities.authentication` advertises both supported credential
presentations (`bearer` for native clients and `cookie` for same-origin browsers;
see [browser and native sessions](/components/melodee-api/browser-sessions/)). The public Auth UI
negotiates compatibility from the tiny public `/healthz` release version instead
of downloading the artifact, and keeps the OpenAPI document available for clients
that deliberately want it. They should pin the release baseline and its SHA-256, and declare the
supported API contract range and required capabilities independently of their own
(application) version.

Unknown response fields must be ignored; missing optional fields and `null` are
meaningful. Additive fields and new optional parameters may appear in a later
minor release without changing the URL major. Removed operations and incompatible
schema changes never appear under `/api/v1`.

Applications are versioned with Calendar Versioning; see
[release process](https://github.com/melodee-project/melodee/blob/main/api/docs/release-process.md) and
[downstream handoff](https://github.com/melodee-project/melodee/blob/main/api/docs/downstream-handoff.md).

## Validation and publication

`python3 scripts/do-prechecks.py` runs:

- the `openapi` check: OpenAPI 3.1, semantic contract version, major marker,
  bearer scheme, versioned path namespace, unique operationIds, responses and
  required native-client paths;
- the `version` check: `VERSION`, Cargo workspace/packages, `Cargo.lock`,
  OpenAPI `info.version`, `PROVENANCE.json` digest/counts, runtime derivation,
  container labels and primary documentation must agree;
- `tests/contract_api.rs`: the artifact served by the binary is byte-for-byte the
  checked-in artifact, the version header and ETag match, and every published
  operation is mounted and every mounted `/api/v1` route is published (both drift
  directions).

CI runs the same gate (`.github/workflows/api.yml`). A tag-triggered release
workflow validates the tag against `VERSION` and the artifact, but does not publish
from this repository state; see [release process](https://github.com/melodee-project/melodee/blob/main/api/docs/release-process.md).

The artifact is published with the API release; do not hand-edit it in a client
repository. A contract change requires review and a changelog entry under the
released contract version. Use `scripts/openapi-baseline.py` only for a deliberate
release-baseline metadata reset; it refuses to change the functional surface.

## Scoped test credential for initial CLI integration

The circular S1-06/S3-03 dependency is resolved for the initial C3 slice by an
explicit, test-only automation credential against a disposable API. See
[CLI bootstrap](https://github.com/melodee-project/melodee/blob/main/api/docs/cli-bootstrap.md). Full native CLI authentication remains S3-03/C4
and is not replaced by this test path.
