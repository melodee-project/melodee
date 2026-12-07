# Pinned native API OpenAPI contract

This directory vendors the authoritative artifact from
`api/openapi/v1/openapi.json` in this consolidated repository **byte-for-byte**.
Do not hand-edit the copy in this client.

| Item | Value |
|---|---|
| Source repository | `melodee-project/melodee` |
| Contract status | additive candidate; not published, not production-qualified |
| Release tag | none for the current candidate; consolidated baseline tag `v1.0.0` |
| Source path | `api/openapi/v1/openapi.json` |
| OpenAPI | 3.1.0 |
| Contract version | `1.4.0` |
| URL major | `1` (`x-melodee-api-major`) |
| SHA-256 | `997bd040bfa898b800e831d3752886d1b1c24ced785ca4b5c8d1f508075bfded` |
| Size | 701,072 bytes |
| Surface | 215 paths / 266 operations / 107 administrative operations / 308 schemas |

The `1.4.0` artifact adds administrative catalog deletion, account
profile/avatar operations and the liveness `startedAtMillis` field over the
unpublished `1.3.x` candidates. None of these versions is published or
production-qualified. The previous candidates and the `1.0.0` baseline remain
historical reference material.

The vendored bytes and the generated provenance pin are produced by the root
regeneration entry point, never by hand:

```bash
make contracts-generate          # validate, re-vendor, regenerate every consumer
make contracts-check             # fail on any stale vendored or generated artifact
sha256sum contracts/openapi/v1/openapi.json
# 997bd040bfa898b800e831d3752886d1b1c24ced785ca4b5c8d1f508075bfded
```

The contract is served at `GET /api/v1/openapi.json` without authentication. The
live real-stack suite checks that the served bytes, the
`X-Melodee-API-Version: 1.4.0` header and the `"openapi-1.4.0"` ETag agree with
this artifact.

## Changes through the 1.1.0 candidate

- Public-share pagination uses opaque composite **string** cursors
  (`(position, entry id)` for playlists and `(disc, position, membership id)` for
  Releases), stable across duplicate entries, multi-disc Releases and exact page
  boundaries. The CLI validates and forwards them verbatim.
- A public-share metadata open starts or renews a bounded playback-authorization
  window reported as `playbackExpiresAtMillis`; byte ranges inside the window do
  not consume metadata uses, and revocation or expiry ends authorization
  immediately.
- Playlist entries publish `discNumber`; response descriptions were corrected.
- `Search.nextCursors` remains a required, always-serialized continuation
  structure and `TrackDetail` requires its credits, memberships, membership
  total, truncation state and revision. `SessionDto` documents the session list.
- Paths, operations and authentication are otherwise unchanged from the
  remediation baseline; the automation-scope vocabulary remains the same 12
  values.

## Drift policy

`cli/scripts/check-openapi.py` (run by `python3 scripts/do-prechecks.py`) validates
the digest and surface against `contracts/openapi/PROVENANCE.json`, the OpenAPI
version, contract version, URL-major marker, bearer scheme, versioned path
namespace, unique operation ids, responses, published surface counts and the
automation-scope vocabulary. A refresh must run `make contracts-generate` from
the repository root; the generator updates the operation catalog and the
provenance pin together. Review additive/removal changes and rerun unit, contract
and live tests.

Additive response fields are ignored by the client as required by
[upstream versioning](https://github.com/melodee-project/melodee/blob/main/api/docs/api-versioning.md).
A breaking change requires a new URL major and is rejected by the client until it
implements that major.
