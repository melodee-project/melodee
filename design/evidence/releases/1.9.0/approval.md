# Release 1.9.0 — owner approval record

Per [ADR-0075](../../../ADR/0075-release-approval-evidence-and-complete-check-verification.md),
this record is the durable evidence that the project owner authorized release
1.9.0 before any release mutation.

| Field | Value |
| --- | --- |
| Version | `1.9.0` (product SemVer; equals the API version per ADR-0045) |
| Increment rationale | MINOR over the published `1.8.0` baseline per ADR-0016: additive, backward-compatible capability only. The `/api/v1` contract is functionally identical (`openapi-diff-1.8.0-to-1.9.0.json`: `functionalIdentical: true`, 0 functional changes, 3 metadata changes — the version string and provenance only). New behaviour is internal to ingestion plus a new CLI admin subcommand. |
| Approving authority | Project owner |
| Approval date | 2026-12-13 |
| Authorized actions | Prepare the release, open the release pull request, merge it to `main` with a merge commit, create and push the annotated tag `v1.9.0`, create the GitHub release, publish the 1.9.0 container images to GHCR, and update the production installation to the published 1.9.0 images. |
| Withheld actions | Changing qualification status, marking independent-review defects fixed, changing GitHub settings, Pages, DNS or the custom domain, and any release of a different version. |
| Base commit | `1e4c4b9` (merge of PR #44: source formats, catalog hygiene, drop janitor, ingestion fixes) |

## Authorization reference (verbatim)

Owner instruction opening the release:
> merge and proceed to update prod to v1.9.0 proper from GHCR containers when ready

Earlier owner instructions authorizing the content of this release are recorded in
their ADRs: ADR-0076, ADR-0077, ADR-0078, ADR-0079 (amends 0077), ADR-0080,
ADR-0081.

## Transcription note

This record was transcribed by the release session's agent from the owner
instruction quoted above. It records an approval that already existed; the agent
did not originate it (ADR-0075-C03).
