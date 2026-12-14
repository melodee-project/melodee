# Release 1.11.0 — owner approval record

Per [ADR-0075](../../../ADR/0075-release-approval-evidence-and-complete-check-verification.md),
this record is the durable evidence that the project owner authorized release
1.11.0 before the merge, tag, GitHub release, image publication and production
update.

| Field | Value |
| --- | --- |
| Version | `1.11.0` (product SemVer; equals the API version per ADR-0045) |
| Increment rationale | MINOR over the published `1.10.0` baseline per ADR-0016: additive and backward-compatible. The reviewed 1.10.0 → 1.11.0 diff reports 6 added operations, 15 added schemas and 3 changed schemas, with nothing removed or redefined (`openapi-diff-1.10.0-to-1.11.0.json`). |
| Approving authority | Project owner |
| Approval date | 2026-12-14 |
| Authorized actions | Merge the prepared 1.11.0 release pull request to `main` with a merge commit, create and push the annotated tag `v1.11.0`, create the GitHub release, publish the 1.11.0 container images to GHCR, update the production installation to the published 1.11.0 images, and clean up the merged local branches/worktrees. |
| Withheld actions | Changing qualification status, marking independent-review defects fixed, changing GitHub settings, Pages, DNS or the custom domain, and any release of a different version. |
| Base commit | `51a1c0e` (main after PR #55) |

## Authorization reference (verbatim)

Owner instruction authorizing the release and deployment:
> proceed to merge PR and using release skill create a new release then update prod to latest release then update/cleanup local git repo

The release content was prepared and reviewed before this instruction on the
same branch (PR #56), including the contract evidence
`api/design/evidence/implementation/openapi-diff-1.10.0-to-1.11.0.json` and the
release changelogs.

## Transcription note

This record was transcribed by the release session's agent from the owner
instruction quoted above. It records an approval that already existed; the agent
did not originate it (ADR-0075-C03). Publishing the 1.11.0 component images to
GHCR is included because updating the production installation to the latest
release requires those published images; no other scope is claimed.
