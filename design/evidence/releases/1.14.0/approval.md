# Release 1.14.0 — owner approval record

Per [ADR-0075](../../../ADR/0075-release-approval-evidence-and-complete-check-verification.md),
this record is the durable evidence that the project owner authorized the next
product release, image publication and production update before the release pull
request, merge, tag, GitHub release, image publication and production update.

| Field | Value |
| --- | --- |
| Version | `1.14.0` (product SemVer; equals the API version per ADR-0045) |
| Increment rationale | MINOR over the published `1.13.0` baseline per ADR-0016: backward-compatible additive contract change. The release adds `POST /api/v1/admin/storage/inbound/actions`, optional inbound diagnostic fields and operator metadata override support (ADR-0094), with no removed or redefined `/api/v1` operation or field. The `1.13.0` → `1.14.0` functional comparison records the additive delta. |
| Approving authority | Project owner |
| Approval date | 2026-12-18 |
| Authorized actions | Prepare and open the 1.14.0 release pull request, merge it to `main` with a merge commit, create and push the annotated tag `v1.14.0`, create the GitHub release, publish the release component images to GHCR, update the distribution lock with the registry-confirmed digests, update the production installation to the published 1.14.0 release images (including the required operational database backup and schema migration steps), and clean up the merged work branch. |
| Withheld actions | Changing qualification status, marking independent-review defects fixed, changing GitHub settings, Pages, DNS or the custom domain, and any release of a different version. |
| Base commit | `f4c2b61` (latest `main`, merge of PR #83: `chore/release-1.13.0-lock-digests`) |
| Prepared feature commit | `a71809d` on `feat/robust-inbound-ingestion` (ADR-0094 implementation, contract re-vendor and changelogs) |

## Authorization reference (verbatim)

Owner instruction authorizing the new release, image publication and production update:

> use the melodee release skill and proceed to publish a new release and when completed update prod to this latest release image

## Transcription note

This record was transcribed by the release session's agent from the owner
instruction quoted above. It records an approval that already exists; the agent
did not originate it (ADR-0075-C03). The owner did not name a version; the next
policy-legal version is `1.14.0`, a MINOR increment over the published `1.13.0`
contract under ADR-0016 because the release adds one backward-compatible
administrative operation and additive response fields (ADR-0094). Changed
components in this release are the API (`1.13.0` → `1.14.0`), Admin UI
(`2026.12.7` → `2026.12.8`) and CLI (`2026.12.7` → `2026.12.8`); Auth UI source
is unchanged and remains `2026.12.1` (its vendored API artifact, generated
bindings and release pin are refreshed mechanically for the new contract, as in
prior releases). Image publication and the production update are included
because the owner explicitly directed updating production to the published
release image; no other scope is claimed.
