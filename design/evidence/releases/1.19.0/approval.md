# Release 1.19.0 — owner approval record

Per [ADR-0075](../../../ADR/0075-release-approval-evidence-and-complete-check-verification.md),
this record is the durable evidence that the project owner authorized the
`1.19.0` product release before the release pull request, merge, tag, and
GitHub release.

| Field | Value |
| --- | --- |
| Version | `1.19.0` (product SemVer; equals the API version per ADR-0045) |
| Increment rationale | MINOR over the published `1.18.0` baseline per ADR-0016: backward-compatible additive contract change. The release adds `GET /api/v1/admin/reports/highlights` (`adminReportHighlights`, ADR-0014) and `PUT /api/v1/admin/configuration/purge-extensions` (`adminUpdatePurgeExtensions`), alongside `ep`/`single`/`remix` Release classifications, deduplicated random track selection, inbound sidecar/CUE/M3U/scan-depth hardening (`ADR-0090`, `ADR-0094`, `ADR-0097`), Admin UI Statistics Highlights, drag-and-drop Release merging, sortable Artist Releases, live purge-extension settings, and refreshed consumer bindings. No `/api/v1` operation or field is removed or redefined. |
| Approving authority | Project owner |
| Approval date | 2026-12-23 |
| Authorized actions | Prepare and open the `1.19.0` release pull request, merge it to `main` with a merge commit, create and push the annotated tag `v1.19.0`, create the GitHub release `v1.19.0`, publish GHCR container images (`publish-images.yml`), pin the published multi-arch digests in `versions.lock.json`, verify all workflow runs for the release commit and tag, clean up the merged release branch, and proceed with updating the production server once the new release image is published. |
| Withheld actions | Changing qualification status (remains `candidate`), marking independent-review defects fixed, changing GitHub settings, Pages, DNS or the custom domain, and any release of a different version. |
| Base commit | `f2dc2a4` (latest `origin/main`) |
| Included feature commit | `2079750` (tip of `fix/2026-12-23-fixes`: `1.18.0` → `1.19.0` release work across `api`, `admin-ui`, `auth-ui`, `cli`) |

## Authorization reference (verbatim)

On 2026-12-23, the project owner instructed:

> now use the melodee release skill and proceed to bump version, update changelog and make a new release. Once this new release image is fully published proceed to update prod server.

## Transcription note

This record was transcribed by the release session's agent from the owner
instruction quoted above. It records an approval that already existed; the agent
did not originate it (ADR-0075-C03). `1.19.0` is a MINOR increment over the
published `1.18.0` contract under ADR-0016 because the release is additive and
removes or redefines no `/api/v1` operation. Changed components in this release
are the API (`1.18.0` → `1.19.0`), Admin UI (`2026.12.12` → `2026.12.13`),
Auth UI (`2026.12.3` → `2026.12.4`), and CLI (`2026.12.12` → `2026.12.13`).
