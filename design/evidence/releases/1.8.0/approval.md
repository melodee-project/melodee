# Release 1.8.0 — owner approval record

Per [ADR-0075](../../../ADR/0075-release-approval-evidence-and-complete-check-verification.md),
this record is the durable evidence that the project owner authorized release
1.8.0 before any release mutation.

| Field | Value |
| --- | --- |
| Version | `1.8.0` (product SemVer; equals the API version per ADR-0045) |
| Increment rationale | MINOR over the published `1.7.0` baseline per ADR-0016: the `/api/v1` contract adds operations and fields without removing or redefining any published operation (53 functional contract changes, 4 metadata changes; see `design/evidence/implementation/openapi-diff-1.7.0-to-1.8.0.md`). |
| Approving authority | Project owner |
| Approval date | 2026-12-13 |
| Authorized actions | Prepare the release, open the release pull request, merge it to `main` with a merge commit, create and push the annotated tag `v1.8.0`, create the GitHub release, and publish the 1.8.0 container images to GHCR. |
| Withheld actions | Changing qualification status, marking independent-review defects fixed, changing GitHub settings, Pages, DNS or the custom domain, and any release of a different version. |
| Release commit | `693b151` (release preparation) plus the subsequent release-close-out commit on the release branch |

## Authorization reference (verbatim)

Owner instruction opening the release session — the goal statement for this work:

> Publish release **1.8.0** (MINOR over published 1.7.0) from branch
> `sph.2026-12-11.01` … version bumps → contract baseline → CHANGELOGs →
> documentation accuracy → quality gates green → PR → merge to main → tag
> `v1.8.0` → GitHub release → GHCR image publish. Then update prod.

Owner instruction authorizing the ADR reconciliation required to clear the
historical-integrity gate:

> approved. We also need to adjust the ADR that when a human is using the make
> release skill that provided evidence of the approval

Owner instruction hardening release verification:

> ensure that the release skill includes validating that all related actions
> complete without error; there are several failing
> https://github.com/melodee-project/melodee/actions

Owner instruction to proceed with the complete remediation plan:

> proceed with all

## Transcription note

This record was transcribed by the release session's agent from the owner
instructions quoted above. It records an approval that already existed; the agent
did not originate it (ADR-0075-C03).
