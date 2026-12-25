# Release 1.20.0 — owner approval record

Per [ADR-0075](../../../ADR/0075-release-approval-evidence-and-complete-check-verification.md),
this record is the durable evidence that the project owner authorized the
`1.20.0` product release before the release pull request, merge, tag, and
GitHub release.

| Field | Value |
| --- | --- |
| Version | `1.20.0` (product SemVer; equals the API version per ADR-0045) |
| Increment rationale | MINOR over the published `1.19.0` baseline per ADR-0016: backward-compatible additive contract and feature release. The release adds Curations, Acclaim scoring, reference matching, and consolidated missing-Release reports (`ADR-0106`–`ADR-0109`), custom Curation cover artwork (`ADR-0100`, `ADR-0106`, `ADR-0109`), WebP (`image/webp`) upload/fetch support (`ADR-0049`, `ADR-0096`, `ADR-0100`), CLI Personal Access Token (PAT) ergonomics and `/api/v1` endpoint parity (`ADR-0024`, `ADR-0030`, `ADR-0031`), removal of the five-minute recent-authentication step-up gate across API routes (`ADR-0110`, superseding `ADR-0102`), and indexed `media_asset` digest lookups via migration `0127` (`ADR-0057`). No `/api/v1` operation or field is removed or redefined. |
| Approving authority | Project owner |
| Approval date | 2026-12-25 |
| Authorized actions | Prepare and open the `1.20.0` release pull request, merge it to `main` with a merge commit, create and push the annotated tag `v1.20.0`, create the GitHub release `v1.20.0`, dispatch and verify `publish-images.yml` for GHCR container images, pin the registry-confirmed multi-arch digests in `versions.lock.json` via pull request and merge, verify all workflow runs for the release commit and tag, clean up merged branches, and proceed with updating the production server (`ssh melodee`) with mandatory verified database backup. |
| Withheld actions | Changing qualification status (remains `candidate`), marking independent-review defects fixed, changing GitHub settings, Pages, DNS or the custom domain, and any release of a different version. |
| Base commit | `ab832af` (latest `origin/main`) |
| Included feature commit | `5e2528b` (tip of `feat/curations-acclaim-accolades`: `1.19.0` → `1.20.0` release work across `api`, `admin-ui`, `auth-ui`, `cli`) |

## Authorization reference (verbatim)

On 2026-12-25, the project owner instructed:

> use the melodee release skill and publish a new release. Once the releases images are fully published and avaiable then proceed to update prod (ssh melodee).

## Transcription note

This record was transcribed by the release session's agent from the owner
instruction quoted above. It records an approval that already existed; the agent
did not originate it (ADR-0075-C03). `1.20.0` is a MINOR increment over the
published `1.19.0` contract under ADR-0016 because the release is additive and
removes or redefines no `/api/v1` operation. Changed components in this release
are the API (`1.19.0` → `1.20.0`), Admin UI (`2026.12.13` → `2026.12.14`),
Auth UI (`2026.12.4` → `2026.12.5`), and CLI (`2026.12.13` → `2026.12.14`).
