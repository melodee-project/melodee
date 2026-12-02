# Pinned native API OpenAPI contract

This directory vendors the authoritative upstream artifact **byte-for-byte**. Do
not hand-edit it in this client repository.

| Item | Value |
|---|---|
| Upstream repository | `melodee-project/melodee` |
| Contract status | remediation candidate; not published, not production-qualified |
| Upstream release tag | none yet for `1.0.1`; previous baseline `v1.0.0` (annotated tag `ab66dfc2…`) |
| Upstream commit | `0267c458207082337d9baf1130deeb65f43c9d4a` |
| Source development revision | `f77dba9ea1b85bece26cb72b19088f3f41087371` |
| Upstream path | `openapi/v1/openapi.json` |
| OpenAPI | 3.1.0 |
| Contract version | `1.0.1` |
| URL major | `1` (`x-melodee-api-major`) |
| SHA-256 | `9241a9ab0606c30518d4d904d4dae1d1ea968414daf2d313c9eb9aaedf8d5281` |
| Size | 440,301 bytes |
| Surface | 159 paths / 183 operations / 76 administrative operations / 214 schemas |

The `1.0.1` artifact is the independent-review remediation of the `1.0.0`
release baseline. Both are **unpublished** and **not production-qualified**:
`1.0.1` is committed at `0267c458…` but has no release tag yet, and `1.0.0` was
prepared but never published. The previous `1.0.0` pin remains historical
reference material: tag `v1.0.0` (`ab66dfc2…`) points at commit
`f77dba9ea1b85bece26cb72b19088f3f41087371` with artifact SHA-256
`98abbf13982c2ee9bcfccc3a0848b0002308467edefa169c4c79e952cf462f34`.

The artifact was acquired from the exact committed upstream revision, never from
a dirty working tree:

```bash
git -C ../melodee-api show 0267c458207082337d9baf1130deeb65f43c9d4a:openapi/v1/openapi.json \
  > contracts/openapi/v1/openapi.json
sha256sum contracts/openapi/v1/openapi.json
# 9241a9ab0606c30518d4d904d4dae1d1ea968414daf2d313c9eb9aaedf8d5281
```

The upstream contract is also served at `GET /api/v1/openapi.json` without
authentication. The live integration suite checks that the served bytes, the
`X-Melodee-API-Version: 1.0.1` header and the `"openapi-1.0.1"` ETag match this
artifact. That check is pending against the `1.0.1` candidate; the recorded
45/45 live run qualified the previous `1.0.0` baseline.

## Changes from the 1.0.0 baseline

- Public-share pagination now uses opaque composite **string** cursors
  (`(position, entry id)` for playlists and `(disc, position, membership id)` for
  Releases), stable across duplicate entries, multi-disc Releases and exact page
  boundaries. The CLI validates and forwards them verbatim.
- A public-share metadata open starts or renews a bounded playback-authorization
  window reported as `playbackExpiresAtMillis`; byte ranges inside the window do
  not consume metadata uses, and revocation or expiry ends authorization
  immediately.
- Playlist entries publish `discNumber`; response descriptions were corrected.
- Paths, operations, schemas, authentication, authorization and error shapes are
  otherwise unchanged (159/183/76/214).

## Transition from development-era pins

The previous pin was the internal development-era revision `1.6.2`
(`480eb9e0…`, sha `78db671e…`), followed by the never-published `1.0.0`
baseline. Those revisions were never supported public API versions. This client
adopts `1.0.1` explicitly by digest and version per
[upstream ADR 0010](https://github.com/melodee-project/melodee/blob/main/api/design/adr/0010-ecosystem-versioning.md);
the transition is a single reviewed re-pin, not an open-ended downgrade rule.
The client never auto-selects the numerically highest contract version.

## Drift policy

`scripts/check-openapi.py` (run by `python3 scripts/do-prechecks.py`) validates
the digest, OpenAPI version, contract version, URL-major marker, bearer scheme,
versioned path namespace, unique operation ids, responses, the published surface
counts and the automation-scope vocabulary. A refresh must:

1. vendor the new committed upstream artifact with
   `git show <commit>:openapi/v1/openapi.json`;
2. update `EXPECTED_SHA256`/version/counts in `scripts/check-openapi.py`,
   `src/contract.rs`, the generator policy and `release/metadata.json`;
3. regenerate the operation catalog with
   `python3 scripts/generate-openapi-client.py`;
4. update `contracts/api-v1.observed.md` and the live-harness pin with the new
   commit and artifact digest;
5. review additive/removal changes and rerun unit, contract and live tests.

Additive response fields are ignored by the client as required by
[upstream versioning](https://github.com/melodee-project/melodee/blob/main/api/docs/api-versioning.md).
A breaking change requires a new URL major and is rejected by the client until it
implements that major.
