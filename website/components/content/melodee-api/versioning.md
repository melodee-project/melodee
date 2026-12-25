---
title: "Native API versioning and OpenAPI contract"
sidebar_label: "Versioning"
slug: "/melodee-api/versioning/"
custom_edit_url: null
---

<div class="component-provenance" data-component="melodee-api" data-source-path="api">
<strong>Imported component documentation.</strong> Source: <a href="https://github.com/melodee-project/melodee/tree/main/api">melodee-project/melodee</a> under <code>api/</code>. No source commit is pinned; the exact imported content is recorded by SHA-256 in the component manifest. Version <code>1.20.0</code>. License MIT. Status: distribution 1.20.0 candidate; container image published to GHCR with a registry-confirmed pinned digest; not independently production-qualified or security-reviewed. This is the component's documentation, not proof of a distribution release or production qualification.
</div>

The native API is versioned by URL major version (`/api/v1`) and by Semantic
Versioning for release and contract metadata. The current contract is **`1.18.0`**,
a MINOR additive release over the published 1.17.0 contract (ADR-0016):
optional local MusicBrainz PostgreSQL mirror and Release/Artist lookup
operations (ADR-0104), explicit native playback presence, seeded random Track
pagination and opt-in playlist list dynamic counts (ADR-0105), unified server
log viewer (`GET /api/v1/admin/logs`), configurable server pagination defaults,
redirected manual artwork URL fetching (ADR-0103), and streamlined catalog
curation authorization (ADR-0102). The preceding 1.17.0 release added
purpose-aware artwork discovery and replacement with durable searches, provider
adapters, conditional publication, review-only alternatives and local ART-09
recovery (ADR-0100), plus a configurable per-server maximum artwork source-image
size (ADR-0101). The preceding 1.16.0 release added a shared bounded sidecar
metadata engine and offline diagnostics (ADR-0097), administrable Release aliases
and complete native-search counts (ADR-0098), and the read-only administrative
sidecar File Inspector (ADR-0099). The preceding
1.15.0 release added opt-in public listener profiles and self-service profile
settings/avatar controls (ADR-0095), public HTTPS artwork URL fetching
(ADR-0096), WebP catalog artwork uploads (ADR-0049-C04), and server-sorted
Release/Artist views with the additive `hasPrimaryArtwork` field (ADR-0054);
1.14.0 added the inbound operator action and metadata override surface
(ADR-0094); 1.13.0 added read-only inbound review/ingest diagnostics
(ADR-0093); 1.12.0 carried native
CUE/metadata ingestion, review reconciliation and empty-directory cleanup
(ADR-0089, ADR-0090, ADR-0091); the 1.11.0 MINOR release carried the
additive administrative surface for Release merge, featured-artist repair and
storage volume detail:

| 1.11.0 addition | ADR | Migration | Status |
|---|---|---|---|
| Standalone administrative Release merge (preview, merge, history) | ADR-0086 | 0105 | Accepted |
| Featured-artist extraction from Track titles and Release title repair | ADR-0087 | — | Accepted |
| Storage volume detail with authoritative location and byte inventory | — | — | Accepted |

`POST /api/v1/admin/releases/{release_id}/merge/preview`,
`POST /api/v1/admin/releases/{release_id}/merge`,
`POST /api/v1/admin/releases/{release_id}/feature-repair`,
`GET /api/v1/admin/release-merges` and
`GET /api/v1/admin/release-merges/{merge_id}` are the new operations;
`GET /api/v1/admin/storage/volumes/{volume_id}` is the storage detail.
`ArtistMergeRequest.reason` is now optional, `ReleaseEditRequest.kind` is an
optional field, and nothing was removed or redefined. All of these are additive
under `/api/v1`. The earlier `1.0.0`–`1.6.2` revisions were internal development
artifacts; `1.7.0` (tag `v1.7.0`), `1.8.0` (tag `v1.8.0`), `1.9.0` (tag `v1.9.0`),
`1.10.0` (tag `v1.10.0`), `1.11.0` (tag `v1.11.0`), `1.11.1` (tag `v1.11.1`),
`1.12.0` (tag `v1.12.0`), `1.13.0` (tag `v1.13.0`), `1.14.0` (tag `v1.14.0`),
`1.15.0` (tag `v1.15.0`), `1.16.0` (tag `v1.16.0`) and `1.17.0` (tag `v1.17.0`) are published API versions.
The ecosystem policy is recorded in [ADR-0016](https://github.com/melodee-project/melodee/blob/main/design/ADR/0016-ecosystem-versioning.md).

## Current contract

The authoritative machine-readable contract is checked in at
[`openapi/v1/openapi.json`](/api-reference/) and is served at
`GET /api/v1/openapi.json` (no authentication) with:

- `X-Melodee-API-Version: 1.18.0`
- `ETag: "openapi-1.18.0"`
- `Content-Type: application/json`

| Item | Value |
|---|---|
| Contract version | `1.18.0` |
| URL major | `1` |
| SHA-256 | 46cd07dcd63431fba34b412c2fdc867dfb03f42d928f3538e9607839cb936fe3 |
| Artifact bytes | 1,032,807 |
| Paths / operations | 274 / 336 |
| Administrative operations | 165 |
| Schemas | 458 |
| Source development revision | `3456267` (the revision embedded in the artifact; the release commit is created later by the repository server) |

The 1.18.0 release adds a MINOR additive contract over the published 1.17.0
contract: eight added operations (six administrative operations for the local
MusicBrainz mirror and unified server log viewer plus `PUT`/`DELETE
/api/v1/playback/presence`), fourteen added schemas, and additive capability
and detail fields; nothing removed or redefined. The machine-readable
comparison against 1.17.0 is
[openapi-diff-1.17.0-to-1.18.0.json](https://github.com/melodee-project/melodee/blob/main/api/design/evidence/implementation/openapi-diff-1.17.0-to-1.18.0.json).
Production qualification remains a separate gate.

Full provenance is recorded in
[`openapi/v1/PROVENANCE.json`](https://github.com/melodee-project/melodee/blob/main/api/openapi/v1/PROVENANCE.json). The runtime version
(`/healthz`, `/api/v1/capabilities`, `/api/v1/admin/metrics` and
`melodee-api --version`) is the same Cargo package version.

The release is published from the release tag `v1.18.0` (see
[release process](https://github.com/melodee-project/melodee/blob/main/api/docs/release-process.md)). Production qualification remains a
separate gate. `openapi/v1/PROVENANCE.json` records the release provenance and the
previous published 1.17.0 contract.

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
SHA-256 `2bc46056b785dcd8d1a5656ce49aae52fe4d991deb065c5ea2a759a2235c635c`) was the
first supported public API version; `1.8.0` through `1.11.0` are the published
additive releases over it, `1.11.1` is the published PATCH release over 1.11.0,
`1.13.0` is the published MINOR release over 1.12.0, `1.14.0` is the published
MINOR release over 1.13.0, `1.15.0` is the published MINOR release over 1.14.0,
`1.16.0` is the published MINOR release over 1.15.0, `1.17.0` is the published
MINOR release over 1.16.0, and `1.18.0` is the current release over 1.17.0.
Clients pinned to a development-era revision must adopt the current artifact
explicitly and must
not auto-select the numerically highest version or add a permanent arbitrary
downgrade bypass.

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
released contract version. Release metadata is regenerated with
`scripts/openapi-baseline.py --release-kind increment --version <version> --adr <ADR-NNNN>`
for every ordinary MINOR or PATCH release: the tool records a release over the
previous **published** contract and refuses to describe a published contract as
never published. `--release-kind baseline` is reserved for a deliberate
first-official-baseline reset from a development-era artifact. The tool never
changes the functional surface.

> **Correction (2026-12-14).** The published 1.10.0 and 1.11.0 artifacts carry an
> `info.description` and `PROVENANCE.json` note produced by this tool's former
> always-baseline wording: each calls itself "the first official … release
> baseline" and describes the contract before it (1.9.0, then 1.10.0) as an
> internal development-era revision that was "never published as a supported
> public API version", with `supportedPublicVersions: []`. That is false for the
> artifacts those notes describe: `v1.9.0` and `v1.10.0` are tagged, pinned
> releases whose production deployment the owner authorized, and `STATUS.md`
> records each of 1.9.0, 1.10.0 and 1.11.0 as a MINOR additive release over the
> published baseline before it (ADR-0016). The published records are preserved
> as released; from the next release the tool records the true relationship and
> the gate's `release-metadata` check keeps it that way.

## Scoped test credential for initial CLI integration

The circular S1-06/S3-03 dependency is resolved for the initial C3 slice by an
explicit, test-only automation credential against a disposable API. See
[CLI bootstrap](https://github.com/melodee-project/melodee/blob/main/api/docs/cli-bootstrap.md). Full native CLI authentication remains S3-03/C4
and is not replaced by this test path.
