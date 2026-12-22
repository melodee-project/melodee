---
id: ADR-0101
title: "Configurable maximum artwork image size"
status: Accepted
record_kind: decision
scope: cross-component
components:
  - api
  - admin-ui
  - cli
  - distribution
categories:
  - artwork
  - configuration
  - api-contract
  - security
  - operations
summary: "The maximum source image size for artwork uploads, account avatars and fetched artwork is a validated process setting (default 50 MiB), enforced by the API and mirrored to the bundled edge, with clients reading the effective value from capabilities."
date_recorded: "2026-12-22"
date_proposed: "2026-12-22"
date_accepted: "2026-12-22"
date_rejected: null
date_superseded: null
decision_authority: "Project owner"
decision_reference: "Owner instruction in the 2026-12-22 session: \"Add a configuration to be able to configure the maximum artwork size. This value is currently hard coded to 10MB in several places and we want to be able to configure this per Melodee server. Default this value to 50MB.\""
status_authority: "Project owner"
status_reference: "The same direct owner instruction in the 2026-12-22 session selects the configurable server maximum with a 50 MiB default."
supersedes: []
superseded_by: []
amends:
  - ADR-0049
  - ADR-0096
amended_by: []
refines: []
related_adrs:
  - ADR-0008
  - ADR-0016
  - ADR-0049
  - ADR-0096
  - ADR-0100
legacy_ids: []
qualification: "Accepted 2026-12-22 by direct owner instruction. Implementation and verification are recorded by the accompanying change; production qualification is not claimed."
---

# ADR 0101 — Configurable maximum artwork image size

## 1. Context and problem statement

The maximum accepted source size for an artwork image was a fixed 10 MiB
constant duplicated across the API, the Admin UI, the CLI and the artwork-fetch
path. An operator who needed larger source images for a particular server had no
supported configuration, and the same threshold was stated separately in the
published contract and operator documentation.

The limit is a resource and abuse boundary, not a fixed product invariant. A
server may host high-resolution or archival artwork that needs a larger
accepted source while another server deliberately keeps a small bound. The
server owner needs one per-server setting, and clients need to discover the
effective value instead of enforcing a stale local constant.

## 2. Requirements and decision drivers

| Requirement or constraint | Source/reference | Impact on this decision |
|---|---|---|
| The maximum artwork image size is configurable per Melodee server | Owner instruction 2026-12-22 | One validated process setting controls all artwork image acquisition paths |
| The default is 50 MiB | Owner instruction 2026-12-22 | Default is `50 * 1024 * 1024` bytes, not a fixed 10 MiB |
| Existing bounds and validation remain | [ADR-0049](0049-account-profile-and-avatar.md), [ADR-0096](0096-public-https-artwork-image-fetch.md) | Decoded dimension, pixel, content-type and storage-pipeline rules are unchanged |
| No binary objects in the database | [ADR-0008](0008-headless-services-and-storage-boundary.md) | The setting changes admission size only; bytes remain on Storage Volumes |
| Existing upload and URL-fetch behavior stays compatible | [ADR-0016](0016-ecosystem-versioning.md) | Only additive capability metadata and relaxed limits; no operation or required field is removed |
| Edge and API must agree | Distribution templates and deployment documentation | The bundled proxy receives the same configured byte bound; external proxies must match it |
| The API remains authoritative | Existing security and authorization boundary | A smaller client or proxy bound cannot authorize an upload; the API rejects anything above its configured value |

## 3. Alternatives considered

| Alternative | Advantages | Disadvantages and risks | Disposition |
|---|---|---|---|
| Keep one hard-coded 10 MiB constant | Simplest implementation | Cannot meet the owner's per-server requirement; every client duplicates the value | Rejected by owner instruction |
| Hard-code a 50 MiB constant everywhere | Raises the ceiling with no schema or configuration work | Still not configurable; clients drift when a server changes the value | Rejected |
| Make the limit a database-backed runtime setting | Could change without restart | Introduces mutable process configuration and a second source of truth not present in the current configuration model; needs schema and admin mutation work | Rejected for this change |
| Add a validated process environment setting, expose it through capabilities, and mirror it to the bundled edge | One source of truth per process; clients use the server-reported value; restart semantics match other settings | Requires coordinated API, client, contract and deployment updates | Selected |

## 4. Decision

- `MELODEE_ARTWORK_MAX_BYTES` is the single per-server source-image size limit,
  expressed as an integer number of bytes. Its default is `52,428,800` bytes
  (50 MiB). The accepted range is `1` through `536,870,912` bytes (512 MiB);
  an empty, malformed, zero or out-of-range value fails startup.
- The configured value applies to catalog artwork uploads, self-service and
  administrative account-avatar uploads, manual artwork URL fetching and
  provider candidate image downloads. It does not change metadata JSON fetch
  limits, local inbound artwork discovery, embedded-artwork extraction, user
  state imports or sidecar inspection.
- Upload handlers enforce the value through their route body limit and still
  run the existing content-type, decode, dimension and pixel validation. The
  decoded-image limits of 12,000 pixels per axis and 80,000,000 pixels remain
  unchanged. An over-limit upload is rejected with `413`; an over-limit fetched
  image remains an explicit provider/artwork error.
- The authenticated server capabilities response includes the effective value as
  `maxArtworkBytes`. The property is optional in the published schema so a new
  client can talk to an older server without that field; the server always
  emits it. Admin UI and CLI validate against the reported value when present
  and otherwise defer to the server instead of retaining a fixed 10 MiB client
  limit.
- The bundled edge sets `client_max_body_size` from the same environment value.
  An operator-supplied proxy must be configured consistently; the API remains
  the final authority even if an external proxy is lower or higher.
- This record amends the fixed 10 MiB numeric bound in section 4 of
  [ADR-0049](0049-account-profile-and-avatar.md) and in sections 4.5, C04, 8 and
  9 of [ADR-0096](0096-public-https-artwork-image-fetch.md). It does not replace
  the authorization, storage, SSRF, redirect, content-type or decoded-image
  provisions of those records.

## 5. Rationale

A process setting is the smallest mechanism consistent with the repository's
existing environment-only configuration model. One parser and one runtime value
serve the API handlers, worker provider fetches and the capabilities response,
so clients no longer maintain an independent 10 MiB constant. Exposing the
effective value adds no privilege: it describes an already observable input
bound and lets a browser avoid reading a file the server would reject.

The 50 MiB default and 512 MiB ceiling retain a bounded memory path while giving
operators room for larger source images. The API's body limit, not the edge
alone, stays authoritative, so a reverse-proxy misconfiguration cannot widen
admission beyond the configured bound.

## 6. Binding architectural constraints and invariants

| Constraint ID | Required or prohibited behavior | Verification reference |
|---|---|---|
| ADR-0101-C01 | The server MUST parse `MELODEE_ARTWORK_MAX_BYTES` once at startup, accept only integers from 1 through 536,870,912 bytes, default to 52,428,800 bytes, and fail startup for an invalid value. | V01 |
| ADR-0101-C02 | Catalog artwork upload, self and administrative avatar upload, manual artwork fetch and provider candidate download MUST use the configured maximum; decoded-image and content-type limits MUST remain unchanged. | V02 |
| ADR-0101-C03 | The capabilities response MUST expose the effective value as optional `maxArtworkBytes`; existing `/api/v1` operations and required response fields MUST remain unchanged. | V03 |
| ADR-0101-C04 | Admin UI and CLI MUST use the server-reported value when present and MUST NOT retain an independent fixed 10 MiB upload rejection; absent-field behavior MUST defer the upper bound to the API. | V04 |
| ADR-0101-C05 | The bundled edge MUST pass the same configured value to nginx, and deployment documentation MUST require an external proxy to match it; the API MUST retain the authoritative limit. | V05 |
| ADR-0101-C06 | Artwork and avatar bytes MUST remain on Storage Volumes; this decision MUST NOT add a schema migration or database binary storage. | V06 |

## 7. Consequences and trade-offs

### Positive consequences

- Operators can choose a server-appropriate source-image bound without rebuilding
  the API, Admin UI or CLI.
- Clients present and enforce the actual server limit rather than a stale
  constant.
- The default 50 MiB bound accommodates larger source images while remaining
  bounded.

### Negative consequences and risks

- The setting is fixed for the process lifetime; a change requires an API and
  edge restart.
- An older client that still contains the 10 MiB check can continue to reject
  uploads between 10 and 50 MiB until it is updated, even though the API accepts
  them.
- Raising the limit increases the maximum memory one concurrent request can
  buffer; the 512 MiB ceiling and the API's route body limit bound that risk.
- An external reverse proxy whose body limit is smaller than the configured
  value will reject an upload before the API sees it. This is an operator
  configuration obligation documented by the deployment guide.

### Compatibility and product behavior

The API remains on `/api/v1`. The new capability property is optional and
additive, and the upload operations retain their status codes and validation
rules. Existing installations without the variable receive the new 50 MiB
default; the old 10 MiB limit is no longer the product default. The bundled
Compose file forwards the same value to the API and edge. Clients must be
updated to consume the capability field to benefit from server-specific values.

## 8. Security, privacy and data integrity

The setting affects only admission size; authentication, capability checks,
recent-auth requirements, same-origin and CSRF rules, SSRF destination checks,
redirect refusal, URL credential rejection, content-type validation and storage
path containment remain in force. The API route body limit prevents an
over-limit upload from being buffered beyond the configured maximum, and the
decoded dimension and pixel limits continue to reject decompression bombs even
when the compressed size is within the bound. No binary bytes enter PostgreSQL;
no schema or data migration is introduced.

## 9. Performance, memory and operational implications

Request memory for one upload is bounded by the configured maximum. The default
rises from 10 MiB to 50 MiB, so an operator should size API container memory for
concurrent uploads accordingly. The 512 MiB ceiling prevents unbounded
configuration. The setting is validated at startup, reported by the read-only
configuration surface, and requires a restart to change. Raising the limit may
also increase provider-fetch memory and derivative-generation time; the existing
request timeouts and worker bounds continue to apply. No new background job or
queue is added.

## 10. Implementation, migration and recovery

The API owns the parser, default, validation, route limits and capabilities
field. The Admin UI reads the session capabilities response; the CLI reads the
capabilities endpoint. The bundled Compose definition passes the variable to
the API and the proxy, and nginx templates substitute it into
`client_max_body_size`. Operator documentation records the variable, range,
default and external-proxy requirement. No database migration or data recovery
step exists. Rollback is a restart with the previous environment value and
client/proxy versions; already-stored artwork within the prior acceptance is
unaffected.

## 11. Verification and architectural fitness

| Verification ID | Constraint(s) | Test/check or review method | Expected result | Evidence/status |
|---|---|---|---|---|
| V01 | ADR-0101-C01 | Configuration unit tests for default, boundary, malformed, zero and over-ceiling values | Default is 52,428,800; 1 and 536,870,912 accepted; invalid values fail | Passed in `api/src/config.rs` and `api/src/artwork_providers.rs` unit tests |
| V02 | ADR-0101-C02 | API upload, avatar and provider-fetch tests with a reduced configured limit and decoded-bound regressions | Over-limit input is rejected; under-limit valid images proceed; existing decoded bounds still reject | Passed in `api/tests/api_v1.rs` configured-limit tests; existing decoded-bound tests passed |
| V03 | ADR-0101-C03 | Capabilities response and OpenAPI contract validation | `maxArtworkBytes` is present and numerical; `/api/v1` operations and required fields are unchanged | Passed: API capability assertion, `contracts.py check` and contract consumer generation |
| V04 | ADR-0101-C04 | Admin UI and CLI mock tests for advertised, missing and boundary values | Clients enforce the advertised value and defer when it is absent | Passed in `admin-ui` ArtworkPage tests and `cli/tests/c6_mock.rs` capability-limit tests |
| V05 | ADR-0101-C05 | nginx template rendering, Compose interpolation and deployment documentation review | Bundled templates render the configured value; external-proxy requirement is documented | Passed in route/static tests and nginx syntax checks; Compose interpolation covered by the repository gate |
| V06 | ADR-0101-C06 | Migration review and storage-boundary tests | No migration added; bytes remain on Storage Volumes | Passed by diff review and API library storage tests; no migration added |

## 12. Related decisions and references

| Relationship | Reference | Explanation |
|---|---|---|
| Amends | [ADR-0049](0049-account-profile-and-avatar.md) | Replaces the fixed 10 MiB avatar size statements with the configurable maximum and 50 MiB default; all other avatar provisions remain |
| Amends | [ADR-0096](0096-public-https-artwork-image-fetch.md) | Replaces the fixed 10 MiB response bound with the configurable maximum and 50 MiB default; all other fetch security and content provisions remain |
| Related | [ADR-0008](0008-headless-services-and-storage-boundary.md) | Artwork bytes stay on Storage Volumes; no database migration |
| Related | [ADR-0016](0016-ecosystem-versioning.md) | Additive optional capability metadata under `/api/v1` |
| Related | [ADR-0100](0100-artwork-discovery-and-replacement.md) | Provider candidate downloads share the configured image bound |
| Evidence | `api/tests`, `admin-ui/src`, `cli/tests`, `tests/test_system.py` | Engineering verification added with this change |

## 13. Decision authority and lifecycle history

| Date | Event | Authority | Reference / explanation |
|---|---|---|---|
| 2026-12-22 | Proposed | Project owner instruction | Owner requested a per-server maximum artwork size setting with a 50 MB default |
| 2026-12-22 | Accepted | Project owner | The same direct owner instruction selected the configurable server maximum and default |

## 14. As-built reconstruction and outstanding decisions

This is not an as-built reconstruction. Outstanding items are implementation and
test evidence, plus the owner-authorized historical-integrity entries required
for the reciprocal amendment links in ADR-0049 and ADR-0096.
