# Release 1.20.1 — owner approval record

Per [ADR-0075](../../../ADR/0075-release-approval-evidence-and-complete-check-verification.md),
this record is the durable evidence that the project owner authorized the
`1.20.1` product release before the release pull request, merge, tag, and
GitHub release.

| Field | Value |
| --- | --- |
| Version | `1.20.1` (product SemVer; equals the API version per ADR-0045) |
| Increment rationale | PATCH over the published `1.20.0` baseline per ADR-0016: backward-compatible bug fixes and Curation workflow refinements with no removed or redefined `/api/v1` operations or fields and no schema migrations. Changes include the Admin UI manual **Link to catalog Release** picker dialog with automatic `curation`-scoped Artist and Release alias creation, alias (`artist_alias` / `release_alias`) and unambiguous year-less (`original_year IS NULL`) matching in `auto_match_references_in_tx`, Admin UI **Recheck missing** actions on the Curations index and Curation detail pages, `CurationMembershipPanel` Curation cover display and redundant-badge removal, `Linked` / `Not linked` Match column labels, direct catalog Release links with `Mark wanted` action naming, `inLibrary` tab filter alignment, empty `weight` tolerance on `PATCH /api/v1/admin/curations/{id}`, and explicit JSON import `title` preservation (`ADR-0098`, `ADR-0106`, `ADR-0107`, `ADR-0109`). |
| Approving authority | Project owner |
| Approval date | 2026-12-25 |
| Authorized actions | Prepare and open the `1.20.1` release pull request, merge it to `main` with a merge commit, create and push the annotated tag `v1.20.1`, create the GitHub release `v1.20.1`, dispatch and verify `publish-images.yml` for GHCR container images, pin the registry-confirmed multi-arch digests in `versions.lock.json` via pull request and merge, verify all workflow runs for the release commit and tag, clean up merged branches, and proceed with updating the production server (`ssh melodee`) after a verified database backup. |
| Withheld actions | Changing qualification status (remains `candidate`), marking independent-review defects fixed, changing GitHub settings, Pages, DNS or the custom domain, and any release of a different version. |
| Base commit | `56b6132` (latest `origin/main`) |
| Included feature commit | `057ed1f` (tip of `feat/curation-manual-release-link`: `1.20.0` → `1.20.1` release work across `api` and `admin-ui`) |

## Authorization reference (verbatim)

On 2026-12-25, the project owner instructed:

> use the melodee release skill and publish a new release. Once the releases images are fully published and avaiable then proceed to update prod (ssh melodee).

## Transcription note

This record was transcribed by the release session's agent from the owner
instruction quoted above. It records an approval that already existed; the agent
did not originate it (ADR-0075-C03). `1.20.1` is a PATCH increment over the
published `1.20.0` contract under ADR-0016 because the release is backward-compatible
and adds, removes, or redefines no `/api/v1` operations. Changed components in
this release are the API (`1.20.0` → `1.20.1`) and Admin UI (`2026.12.14` →
`2026.12.15`); Auth UI (`2026.12.5`) and CLI (`2026.12.14`) are unchanged and
keep their source versions untouched.
