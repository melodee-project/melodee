# Release 1.11.1 — owner approval record

Per [ADR-0075](../../../ADR/0075-release-approval-evidence-and-complete-check-verification.md),
this record is the durable evidence that the project owner authorized release
1.11.1 before the merge, tag, GitHub release, image publication and production
update.

| Field | Value |
| --- | --- |
| Version | `1.11.1` (product SemVer; equals the API version per ADR-0045) |
| Increment rationale | PATCH over the published `1.11.0` baseline per ADR-0016: backward-compatible corrections only. The shipped API changes are ingest review-recording, stale-review-reaping and terminal-failure retry fixes that restore behavior the governing ADRs (ADR-0051, ADR-0055, ADR-0083) already required, plus CI/security tooling. The functional contract surface is unchanged; the contract diff against `v1.11.0` is metadata-only (`openapi-diff-1.11.0-to-1.11.1`, `functionalIdentical: true`). |
| Approving authority | Project owner |
| Approval date | 2026-12-14 |
| Authorized actions | Prepare and open the 1.11.1 release pull request, merge it to `main` with a merge commit, create and push the annotated tag `v1.11.1`, create the GitHub release, publish the release component images to GHCR (required because updating production to the latest published version means the published release images), update the distribution lock with the registry-confirmed digests, update the production installation to the published images, and clean up the merged local branches. |
| Withheld actions | Changing qualification status, marking independent-review defects fixed, changing GitHub settings, Pages, DNS or the custom domain, and any release of a different version. |
| Base commit | `4cb6ea5` (main after PR #58, the 1.11.0 digest pin) |

## Authorization reference (verbatim)

Owner instruction authorizing the release and the production update:
> use the release skill and publish a new release, then proceed to update prod to latest published version

No target version was named; the increment is derived from the actual change
set under ADR-0016 (corrections over the published 1.11.0 contract ⇒ PATCH
1.11.1). The change set was the unmerged commits on branch
`work/sph-2026-12-14-01` (ingest review-queue defect fixes and CI/security
hardening) reviewed in this session before the instruction was executed.

## Transcription note

This record was transcribed by the release session's agent from the owner
instruction quoted above. It records an approval that already existed; the
agent did not originate it (ADR-0075-C03). Publishing the release component
images to GHCR and the lock digest update are included because updating the
production installation to the latest published release requires those
published images and their pinned digests; no other scope is claimed.