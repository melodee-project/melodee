# Pinned native API OpenAPI contract

This directory vendors the authoritative artifact from
`api/openapi/v1/openapi.json` in this consolidated repository **byte-for-byte**.
Do not hand-edit the copy in this client.

| Item | Value |
|---|---|
| Source repository | `melodee-project/melodee` |
| Contract status | feature candidate; not published, not production-qualified |
| Release tag | none for the current candidate; consolidated baseline tag `v1.0.0` |
| Source path | `api/openapi/v1/openapi.json` |
| OpenAPI | 3.1.0 |
| Contract version | `1.7.0` |
| URL major | `1` (`x-melodee-api-major`) |
| SHA-256 | `f7e61d55f9c4efb021c4e68dbed8ccf15d0de97b321698b8505b635c589156e8` |
| Size | 799,548 bytes |
| Surface | 234 paths / 287 operations / 126 administrative operations / 363 schemas |

The `1.7.0` artifact supersedes the unpublished `1.6.x` and `1.4.x` candidates and
the `v1.0.0` remediation baseline. `PROVENANCE.json` in this directory is the
generated, authoritative record of the vendored bytes and surface counts; the
prose here is a summary. The working-tree candidate also carries additive
operations queued for the next MINOR release, including Artist merge
preview/apply and its journal (ADR-0074), read-only configuration and Doctor
(ADR-0073), review-queue counts and bulk deletion (ADR-0072), the Track metadata
editor and tag write-back (ADR-0069), account invitation re-issue (ADR-0070),
`randomTracks` and the missing-artwork reports (ADR-0054, ADR-0066).

The vendored bytes and the generated pins are produced by the root regeneration
entry point, never by hand:

```bash
make contracts-generate          # validate, re-vendor, regenerate every consumer
make contracts-check             # fail on any stale vendored or generated artifact
sha256sum contracts/openapi/v1/openapi.json
# f7e61d55f9c4efb021c4e68dbed8ccf15d0de97b321698b8505b635c589156e8
```

The contract is served at `GET /api/v1/openapi.json` without authentication. The
served document reports `X-Melodee-API-Version: 1.7.0` and
`ETag: "openapi-1.7.0"`; the live harness verifies that the served bytes, header
and ETag agree with this artifact. Recorded live qualification used the `v1.0.0`
baseline, and re-qualification against this pin is pending.

## Changes through the 1.7.0 candidate

- Administrative Artist merge: a read-only preview, a one-way audited merge that
  takes one explicit mapping per live source Release, and an Artist merge journal
  (ADR-0074). The operation is not reversible; only the journal and report remain.
- Read-only effective configuration and bounded System Doctor checks (ADR-0073).
- Review-queue `reasonCounts`/`openTotal` and interactive-only bulk deletion of
  selected open cases with linked-Track cascade (ADR-0072).
- Track metadata editing (sort title, comment, BPM, membership placement,
  Release context) and Track tag read/write-back (ADR-0069).
- Missing-release-artwork and missing-artist-artwork reports (ADR-0054, ADR-0066),
  `tracksWithoutPreferredAsset` in the catalog report, and a read-only Jellyfin
  `/Users/Public` and `/System/Info` compatibility surface (ADR-0071).
- Account invitation re-issue for provisioned but never-enrolled accounts
  (ADR-0070); authentication events publish sanitized notifications.
- `randomTracks` (`GET /api/v1/tracks/random`) authorized like autoplay.
- Public-share pagination keeps opaque composite **string** cursors
  (`(position, entry id)` for playlists, `(disc, position, membership id)` for
  Releases). A public-share metadata open starts or renews a bounded
  playback-authorization window reported as `playbackExpiresAtMillis`.
- The automation-scope vocabulary remains the same 12 values; account, storage,
  report-snapshot creation, review bulk-delete and authentication-mail routes stay
  interactive-only.

## Drift policy

`cli/scripts/check-openapi.py` (run by `python3 scripts/do-prechecks.py`) validates
the digest and surface against `contracts/openapi/PROVENANCE.json`, the OpenAPI
version, contract version, URL-major marker, bearer scheme, versioned path
namespace, unique operation ids, responses, published surface counts and the
automation-scope vocabulary. `scripts/generate-openapi-client.py --check` proves
the generated operation catalog is current. A refresh must run
`make contracts-generate` from the repository root; the generator updates the
operation catalog and the provenance pin together. Review additive/removal changes
against the client surface and rerun unit, contract and live tests.

Additive response fields are ignored by the client as required by
[upstream versioning](https://github.com/melodee-project/melodee/blob/main/api/docs/api-versioning.md).
A breaking change requires a new URL major and is rejected by the client until it
implements that major.
