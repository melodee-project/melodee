---
title: "Native API versioning and OpenAPI contract"
sidebar_label: "Versioning"
slug: "/melodee-api/versioning/"
custom_edit_url: null
---

<div class="component-provenance" data-component="melodee-api" data-source-path="api">
<strong>Imported component documentation.</strong> Source: <a href="https://github.com/melodee-project/melodee/tree/main/api">melodee-project/melodee</a> under <code>api/</code>. No source commit is pinned; the exact imported content is recorded by SHA-256 in the component manifest. Version <code>1.8.0</code>. License MIT. Status: distribution 1.8.0 candidate; container image published to GHCR with a registry-confirmed pinned digest; not independently production-qualified or security-reviewed. This is the component's documentation, not proof of a distribution release or production qualification.
</div>

The native API is versioned by URL major version (`/api/v1`) and by Semantic
Versioning for release and contract metadata. The current contract is **`1.7.0`**,
a feature candidate. The 1.7.0 release increment captures legacy drop artwork
during automatic ingestion, cleans up fully ingested release directories and runs
fair bounded auto-ingest scans. The same unpublished candidate carries the
additive administrative surface through ADR-0069–ADR-0074 and migrations
0100–0104:

| Candidate addition | ADR | Migration | Status |
|---|---|---|---|
| Track metadata editor and media tag write-back | ADR-0069 | 0100 | Accepted |
| Existing-account invitation re-issue | ADR-0070 | — | Accepted |
| Native playback presence and unknown-duration grace | ADR-0071 | 0091 | Accepted |
| Review-queue bulk deletion with linked Track evidence | ADR-0072 | 0103 | Accepted |
| Read-only configuration, System Doctor and default administrator inbox | ADR-0073 | 0102 | Accepted |
| Administrative Artist merge with explicit Release mapping | ADR-0074 | 0104 | Accepted |

Migration 0101 adds the open-review-queue indexes used by the review list and
bulk-delete surfaces. All of these are additive under `/api/v1`. `1.0.0`,
`1.1.0`, `1.2.0` and `1.3.0` were never published, and no candidate through
`1.7.0` is published or production-qualified. The ecosystem policy is recorded in
[ADR-0016](https://github.com/melodee-project/melodee/blob/main/design/ADR/0016-ecosystem-versioning.md).

## Current contract

The authoritative machine-readable contract is checked in at
[`openapi/v1/openapi.json`](/api-reference/) and is served at
`GET /api/v1/openapi.json` (no authentication) with:

- `X-Melodee-API-Version: 1.7.0`
- `ETag: "openapi-1.7.0"`
- `Content-Type: application/json`

| Item | Value |
|---|---|
| Contract version | `1.7.0` |
| URL major | `1` |
| SHA-256 | f7e61d55f9c4efb021c4e68dbed8ccf15d0de97b321698b8505b635c589156e8 |
| Artifact bytes | 799,548 |
| Paths / operations | 234 / 287 |
| Administrative operations | 126 |
| Schemas | 363 |
| Source development revision | `498505d` (the revision embedded in the artifact; the release-baseline commit is created later by the repository server) |

1.0.0 is preserved as the first prepared release baseline and was never
published. 1.3.0 is the additive catalog-detail listener-state feature candidate
over the unpublished 1.2.0 Dynamic Playlist candidate and 1.1.0 corrective
candidate. It adds one `listenerState` object (`favorite`, `rating` 1–5 or
`null`, `disliked`, `pinned`) to the Artist, Release and Track detail responses.
All three detail routes remain authenticated: anonymous requests receive the
existing `401 unauthenticated` envelope, and the account is taken only from the
bearer token or session cookie. The `listenerState` property is additive and
optional in the schema for strict-consumer compatibility; the current server
always emits it on an authenticated detail response. The URL major remains
`/api/v1`; this MINOR bump records additive surface and behavior, not a published
release. The same unpublished candidate also adds the explicit
`GET /api/v1/tracks/random` operation, a bounded uniformly random selection over
the automatic-playback eligibility set (playable preferred asset, no caller
excluded genre, caller dislike policy, canonical genre and Release original-year
filters). It reuses the existing listener authorization and the persisted genre
exclusions. Production qualification remains separate.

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
while the backend was implemented: `1.0.1`, `1.1.0`, `1.2.0`, `1.3.0`–`1.3.3`,
`1.4.0`–`1.4.9`, `1.5.0`–`1.5.2`, `1.6.0`–`1.6.2`, `1.7.0` and finally `1.8.0`.
These were **internal pre-release engineering revisions**. They
were never published as supported public API versions, and no API release tag
exists for them. They remain preserved in Git history, the changelog,
`design/evidence/implementation/` and the comparison below.

The 1.8.0 development artifact (source revision
`99148fd3fb5b76ea63e3c65ad60fe618e7037148`, SHA-256
`95ef6337e5167d46989d2ada9ac82481e40fa85f7dfdd51914991e43d7ae05b0`) is not the
authoritative baseline. The reset changes only release metadata:

- [human-readable comparison](https://github.com/melodee-project/melodee/blob/main/api/design/evidence/implementation/openapi-diff-1.8.0-to-1.0.0.md)
- [machine-readable comparison](https://github.com/melodee-project/melodee/blob/main/api/design/evidence/implementation/openapi-diff-1.8.0-to-1.0.0.json)

The historical 1.8.0-to-1.0.0 comparison records that the metadata-only reset
left all 159 paths, 183 operations, 76 administrative operations, 214 schemas,
security, pagination, error and streaming behavior unchanged. Clients pinned to a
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
