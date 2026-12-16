# Release 1.12.0 — owner approval record

Per [ADR-0075](../../../ADR/0075-release-approval-evidence-and-complete-check-verification.md),
this record is the durable evidence that the project owner authorized release
1.12.0 before any release mutation.

| Field | Value |
| --- | --- |
| Version | `1.12.0` (product SemVer; equals the API version per ADR-0045) |
| Increment rationale | MINOR over the published `1.11.1` baseline per ADR-0016: backward-compatible additions. The release adds automatic single-file CUE + lossless image splitting with sidecar metadata completion (ADR-0090), bounded open-review reconciliation with close-on-success (ADR-0089, migration `0106`), and automatic empty inbound-directory cleanup during ingestion scans (ADR-0091), plus the already-merged post-1.11.1 release-check gate change and digest pin. The `/api/v1` functional surface is unchanged; the contract change is release metadata only. |
| Approving authority | Project owner |
| Approval date | 2026-12-16 |
| Authorized actions | Prepare and open the 1.12.0 release pull request, merge it to `main` with a merge commit, create and push the annotated tag `v1.12.0`, create the GitHub release, publish the release component images to GHCR, update the distribution lock with the registry-confirmed digests, update the production installation to the published 1.12.0 images (including the operational backup and schema migration steps required by the upgrade runbook), and clean up the merged work branch. |
| Withheld actions | Changing qualification status, marking independent-review defects fixed, changing GitHub settings, Pages, DNS or the custom domain, and any release of a different version. |
| Base commit | `c436d54` (latest `main`, merge of PR #77: `release-check` CI-only surface validation) |

## Authorization reference (verbatim)

Owner instruction authorizing the release, image publication and production update:
> use the melodee release skill and deploye a new release. Once the release images are ready proceed to update production.

No target version was named; the increment is derived from the actual change
set under ADR-0016. The branch `feat/review-reconciliation` carries the changes
for this release (`bb0255b`, `80c7e7c`, `1a4e144`), based on `main` at
`c436d54`.

## Transcription note

This record was transcribed by the release session's agent from the owner
instruction quoted above. It records an approval that already existed; the
agent did not originate it (ADR-0075-C03). Publishing the release component
images to GHCR, the lock digest update and the production update are included
because the owner explicitly directed that the release images be used to update
production; no other scope is claimed.
