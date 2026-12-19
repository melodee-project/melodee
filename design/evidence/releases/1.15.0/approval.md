# Release 1.15.0 — owner approval record

Per [ADR-0075](../../../ADR/0075-release-approval-evidence-and-complete-check-verification.md),
this record is the durable evidence that the project owner authorized the next
product release, image publication and production update before the release pull
request, merge, tag, GitHub release, image publication and production update.

| Field | Value |
| --- | --- |
| Version | `1.15.0` (product SemVer; equals the API version per ADR-0045) |
| Increment rationale | MINOR over the published `1.14.0` baseline per ADR-0016: backward-compatible additive contract change. The release adds opt-in public listener profiles and self-service profile/avatar operations (ADR-0095), optional catalog `sort`/`direction` parameters and cursor/timestamp fields, and the additive `hasPrimaryArtwork` Release field; catalog artwork upload accepts `image/webp` (ADR-0049-C04) and artwork URL fetch accepts public HTTPS image URLs by default (ADR-0096). No `/api/v1` operation or field is removed or redefined; the `1.14.0` → `1.15.0` functional comparison records the additive delta. |
| Approving authority | Project owner |
| Approval date | 2026-12-18 |
| Authorized actions | Prepare and open the 1.15.0 release pull request, merge it to `main` with a merge commit, create and push the annotated tag `v1.15.0`, create the GitHub release, publish the release component images to GHCR, update the distribution lock with the registry-confirmed digests, update the production installation to the published 1.15.0 release images (including the required operational database backup and schema migration steps), and clean up the merged work branch. |
| Withheld actions | Changing qualification status, marking independent-review defects fixed, changing GitHub settings, Pages, DNS or the custom domain, and any release of a different version. |
| Base commit | `0ca668c` (latest `main`, merge of PR #85: `chore/release-1.14.0-lock-digests`) |
| Prepared feature commit | `12857fe` on `design/public-profile-mockup` (public listener profiles, WebP artwork, public HTTPS artwork fetch and sorted Release/Artist views; ADR-0095, ADR-0096, contract re-vendor and changelogs) |

## Authorization reference (verbatim)

Owner instruction authorizing the new release, release image artifacts and production update:

> use the melodee release skill and publish a new release, when the new release has been fully published and the release image artifacts are ready proceed to update production (ssh melodee).

## Transcription note

This record was transcribed by the release session's agent from the owner
instruction quoted above. It records an approval that already existed; the agent
did not originate it (ADR-0075-C03). The owner did not name a version; the next
policy-legal version is `1.15.0`, a MINOR increment over the published `1.14.0`
contract under ADR-0016 because the release is additive and removes or redefines
no `/api/v1` operation (see the contract comparison evidence). Changed
components in this release are the API (`1.14.0` → `1.15.0`), Admin UI
(`2026.12.8` → `2026.12.9`), Auth UI (`2026.12.1` → `2026.12.2`) and CLI
(`2026.12.8` → `2026.12.9`). Image publication and the production update are
included because the owner explicitly requires the release image artifacts and
directs updating production to this release; no other scope is claimed.
