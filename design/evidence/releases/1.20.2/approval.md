# Release 1.20.2 — owner approval record

Per [ADR-0075](../../../ADR/0075-release-approval-evidence-and-complete-check-verification.md),
this record is the durable evidence that the project owner authorized the
`1.20.2` product release before the release pull request, merge, tag, and
GitHub release.

| Field | Value |
| --- | --- |
| Version | `1.20.2` (product SemVer; equals the API version per ADR-0045) |
| Increment rationale | PATCH over the published `1.20.1` baseline per ADR-0016: backward-compatible Admin UI and CLI additions and fixes with zero removed or redefined `/api/v1` operations or schemas and no database schema migrations. Changes include the Admin UI Artist detail **Delete Selected** bulk Release deletion workflow (`ADR-0048`), sortable Curations index table columns and Curation report Progress tables with KPI overview icons (`ADR-0109`), and agent-ergonomic catalog/Curation workflows in the CLI (`melodee admin catalog artist inspect`, `--if-missing` alias creation, batch `alias-apply`, and `admin curation confirm-candidate`/`reject-candidate`, `ADR-0024`, `ADR-0098`, `ADR-0106`). |
| Approving authority | Project owner |
| Approval date | 2026-12-26 |
| Authorized actions | Prepare and open the `1.20.2` release pull request, merge it to `main` with a merge commit, create and push the annotated tag `v1.20.2`, create the GitHub release `v1.20.2`, dispatch and verify `publish-images.yml` for GHCR container images, pin the registry-confirmed multi-arch digests in `versions.lock.json` via pull request and merge, verify all workflow runs for the release commit and tag, clean up merged branches, and proceed with updating the production server (`ssh melodee`) after a verified database backup. |
| Withheld actions | Changing qualification status (remains `candidate`), marking independent-review defects fixed, changing GitHub settings, Pages, DNS or the custom domain, and any release of a different version. |
| Base commit | `920a4b6` (latest `origin/main`) |
| Included feature commits | `b720c9a` (`cli`: agent-ergonomic catalog workflows), `f867b8e` (`admin-ui`: bulk release deletion on Artist detail and sortable Curations table), `f5b8655` (`admin-ui`: Curation overview icons and sortable Progress tables) |

## Authorization reference (verbatim)

On 2026-12-26, the project owner instructed:

> use the melodee release skill and publish a new release. Once the releases images are fully published and avaiable then proceed to update prod (ssh melodee).

## Transcription note

This record was transcribed by the release session's agent from the owner
instruction quoted above. It records an approval that already existed; the agent
did not originate it (ADR-0075-C03). `1.20.2` is a PATCH increment over the
published `1.20.1` contract under ADR-0016 because the release is backward-compatible
and adds, removes, or redefines no `/api/v1` operations or schemas. Changed
components in this release are the API (`1.20.1` → `1.20.2`, product-aligned per
ADR-0045), Admin UI (`2026.12.15` → `2026.12.16`), and CLI (`2026.12.14` →
`2026.12.15`); Auth UI (`2026.12.5`) is unchanged and keeps its source version
untouched.
