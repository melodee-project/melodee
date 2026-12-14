---
title: "Native API versioning and OpenAPI contract"
sidebar_label: "Versioning"
slug: "/melodee-api/versioning/"
custom_edit_url: null
---

<div class="component-provenance" data-component="melodee-api" data-source-path="api">
<strong>Imported component documentation.</strong> Source: <a href="https://github.com/melodee-project/melodee/tree/main/api">melodee-project/melodee</a> under <code>api/</code>. No source commit is pinned; the exact imported content is recorded by SHA-256 in the component manifest. Version <code>1.10.0</code>. License MIT. Status: distribution 1.10.0 candidate; container image published to GHCR with a registry-confirmed pinned digest; not independently production-qualified or security-reviewed. This is the component's documentation, not proof of a distribution release or production qualification.
</div>

The native API is versioned by URL major version (`/api/v1`) and by Semantic
Versioning for release and contract metadata. The current contract is **`1.10.0`**,
a MINOR additive release over the published 1.7.0 contract (ADR-0016). The 1.10.0
release increment carries the additive administrative surface through
ADR-0069–ADR-0074 and migrations 0100–0104:

| 1.10.0 addition | ADR | Migration | Status |
|---|---|---|---|
| Track metadata editor and media tag write-back | ADR-0069 | 0100 | Accepted |
| Existing-account invitation re-issue | ADR-0070 | — | Accepted |
| Native playback presence and unknown-duration grace | ADR-0071 | 0091 | Accepted |
| Review-queue bulk deletion with linked Track evidence | ADR-0072 | 0103 | Accepted |
| Read-only configuration, System Doctor and default administrator inbox | ADR-0073 | 0102 | Accepted |
| Administrative Artist merge with explicit Release mapping | ADR-0074 | 0104 | Accepted |

Migration 0101 adds the open-review-queue indexes used by the review list and
bulk-delete surfaces. All of these are additive under `/api/v1`. The earlier
`1.0.0`–`1.3.0` revisions were internal development artifacts; `1.7.0` was
published as tag `v1.7.0` and is a supported public API version. The ecosystem
policy is recorded in [ADR-0016](https://github.com/melodee-project/melodee/blob/main/design/ADR/0016-ecosystem-versioning.md).

## Current contract

The authoritative machine-readable contract is checked in at
[`openapi/v1/openapi.json`](/api-reference/) and is served at
`GET /api/v1/openapi.json` (no authentication) with:

- `X-Melodee-API-Version: 1.10.0`
- `ETag: "openapi-1.10.0"`
- `Content-Type: application/json`

| Item | Value |
|---|---|
| Contract version | `1.10.0` |
| URL major | `1` |
| SHA-256 | ca705e1af918d2ac043e58443881469fce0233322c38fb42e70a0f69b973868e |
| Artifact bytes | 799,075 |
| Paths / operations | 234 / 287 |
| Administrative operations | 126 |
| Schemas | 363 |
| Source development revision | `62108aa` (the revision embedded in the artifact; the release-baseline commit is created later by the repository server) |

The 1.10.0 baseline is a MINOR release over the published 1.8.0 contract. The
contract itself is functionally identical to 1.8.0 — the 1.8.0 → 1.10.0 comparison
reports zero functional changes — because this release's work is internal to
ingestion plus a new CLI admin subcommand. The 1.8.0 release carried:
twelve new administrative operations (Track metadata editor and verified tag
write-back, one-way Artist merge, review-queue bulk deletion, missing-artwork
reports, System Doctor and redacted configuration projection, enrollment
invitation re-issue), additive response fields, the Jellyfin compatibility
additions, default administrator notifications, the report-only drop janitor with
processing receipts (ADR-0067), DSF source ingest (ADR-0068) and embedded-tag year
recognition. No operation was removed or redefined; the `resolve` operation's
documented success status is corrected from 200 to 204 to match the wire behavior
its handler has emitted since introduction. The machine-readable comparison
against 1.8.0 is
[openapi-diff-1.9.0-to-1.10.0.json](https://github.com/melodee-project/melodee/blob/main/api/design/evidence/implementation/openapi-diff-1.9.0-to-1.10.0.json),
and the required-response-field additions are recorded in the owner decision in
[design/evidence](https://github.com/melodee-project/melodee/blob/main/design/evidence/2026-12-13-contract-1.8.0-required-response-fields.md).
Production qualification remains a separate gate.

Full provenance is recorded in
[`openapi/v1/PROVENANCE.json`](https://github.com/melodee-project/melodee/blob/main/api/openapi/v1/PROVENANCE.json). The runtime version
(`/healthz`, `/api/v1/capabilities`, `/api/v1/admin/metrics` and
`melodee-api --version`) is the same Cargo package version.

The release baseline is published with the 1.10.0 release: the API release tag
`v1.10.0`, the container image on GHCR and the GitHub release are created from the
release tag (see [release process](https://github.com/melodee-project/melodee/blob/main/api/docs/release-process.md)). Production qualification
remains a separate gate. `openapi/v1/PROVENANCE.json` records the baseline
provenance and the previous published 1.7.0 contract.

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

A release candidate may be built as an artifact version `<version>-rc.N` for
verification; the OpenAPI contract baseline remains the released baseline version.
An RC is not a supported release and is not published as one.

## Development-era history

Before the published 1.7.0 baseline, the native contract was revised repeatedly
while the backend was implemented (`1.0.1` through `1.6.2`). Those were internal
pre-release engineering revisions, never published as supported public API
versions; they remain preserved in Git history, the changelog and
`design/evidence/implementation/`. The published `1.7.0` baseline (tag `v1.7.0`,
SHA-256 `2bc46056b785dcd8d1a5656ce49aae52fe4d991deb065c5ea2a759a2235c635c`) is the
previous supported public API version, and `1.10.0` is the current MINOR release
over it. An earlier internal `1.10.0` development artifact (source revision
`99148fd`, SHA-256 `95ef6337…`) was a metadata-only pre-release revision and is
not the authoritative baseline; the authoritative 1.10.0 baseline is the artifact
described above. Clients pinned to a development-era revision must adopt the
current artifact explicitly and must not auto-select the numerically highest
version or add a permanent arbitrary downgrade bypass.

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

The compatibility decision table, required evidence and the owner-decision cases
for additive-but-breaking changes are in
[contract compatibility](/components/melodee-api/contract-compatibility/).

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
