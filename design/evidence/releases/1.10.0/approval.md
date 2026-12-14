# Release 1.10.0 — owner approval record

Per [ADR-0075](../../../ADR/0075-release-approval-evidence-and-complete-check-verification.md),
this record is the durable evidence that the project owner authorized release
1.10.0 before any release mutation.

| Field | Value |
| --- | --- |
| Version | `1.10.0` (product SemVer; equals the API version per ADR-0045) |
| Increment rationale | MINOR over the published `1.9.0` baseline per ADR-0016: additive and backward-compatible. The reviewed 1.9.0 → 1.10.0 diff reports 2 added operations and 5 changed schemas, with nothing removed or redefined (`openapi-diff-1.9.0-to-1.10.0.json`). |
| Approving authority | Project owner |
| Approval date | 2026-12-14 |
| Authorized actions | Prepare the release, open the release pull request, merge it to `main` with a merge commit, create and push the annotated tag `v1.10.0`, create the GitHub release, publish the 1.10.0 container images to GHCR, and update the production installation to the published 1.10.0 images. |
| Withheld actions | Changing qualification status, marking independent-review defects fixed, changing GitHub settings, Pages, DNS or the custom domain, and any release of a different version. |
| Base commit | `ce7b672` (main after PR #48) |

## Authorization reference (verbatim)

Owner instruction opening the release:
> proceed to cut tag and publish 1.10.0 then update prod

The content of this release was authorized earlier in the same session by:
> yes do that … lets merge it get it working and then see what else we can add to 1.10.0 before we release it

and
> do all but 5 as 5 is good for 1.10.0

Those instructions are recorded as provenance in ADR-0082 (additive client context,
mix filters and self-service avatar) and ADR-0083 (stale-review reaping).

## Transcription note

This record was transcribed by the release session's agent from the owner
instructions quoted above. It records an approval that already existed; the agent
did not originate it (ADR-0075-C03).
