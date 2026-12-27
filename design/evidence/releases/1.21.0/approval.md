# Release 1.21.0 — owner approval record

Per [ADR-0075](../../../ADR/0075-release-approval-evidence-and-complete-check-verification.md),
this record is the durable evidence that the project owner authorized the
`1.21.0` product release before the release pull request, merge, tag, and
GitHub release.

| Field | Value |
| --- | --- |
| Version | `1.21.0` (product SemVer; equals the API version per ADR-0045) |
| Increment rationale | MINOR over the published `1.20.2` baseline per ADR-0016: backward-compatible additive API endpoints and schemas (`GET /api/v1/admin/artists/{artist_id}/aliases`, `PATCH/DELETE /api/v1/admin/artists/{artist_id}/aliases/{alias_id}`, `AdminArtistAlias`, `AdminArtistAliasPage`) backed by forward-only migration `0128_artist_alias_public_id.sql` (`ADR-0098`), alongside ingestion robustness fixes (`Various Artists` retention, CUE `FILE` stem matching, unescaped inner CUE quotes, Latin-1/CP1252 legacy decoding, vinyl `A1`–`L99` numbering, and multi-image CUE splitting; `ADR-0090`, `ADR-0094`, `ADR-0097`), Curation alias/MBID-absent/year-agnostic matching (`ADR-0058`, `ADR-0062`, `ADR-0098`, `ADR-0106`), Admin UI navigation ordering, Planner CSV export, Artist/Release alias editing, missing release placeholder artwork, no-flash revalidation, Overview failed-job alerts, and streamlined System Status (`ADR-0032`, `ADR-0033`, `ADR-0109`), and matching CLI artist alias subcommands and `melodee metadata inspect` alignment (`ADR-0024`). Zero `/api/v1` operations or schemas are removed or redefined. |
| Approving authority | Project owner |
| Approval date | 2026-12-27 |
| Authorized actions | Bump version for `1.21.0`, prepare and open the release pull request, merge it to `main` with a merge commit, create and push the annotated tag `v1.21.0`, create the GitHub release `v1.21.0`, dispatch and verify `publish-images.yml` for GHCR container images, pin the registry-confirmed multi-arch digests in `versions.lock.json` via pull request and merge, verify all workflow runs for the release commit and tag, clean up merged branches, and proceed with updating the production server (`ssh melodee`) after a mandatory verified database backup. |
| Withheld actions | Changing qualification status (remains `candidate`), marking independent-review defects fixed, changing GitHub settings, Pages, DNS or the custom domain, and any release of a different version. |
| Base commit | `3267d30` (`origin/main`) |
| Included feature commits | `9ae3bd4` (`ingest`), `adf888d` (`curations`), `6ea6205` (`admin-ui`), `bce1905` (`admin-ui`, `api`, `cli`), `d361cb5` (`admin-ui`), `7f5b38d` (`admin-ui`) |

## Authorization reference (verbatim)

On 2026-12-27, the project owner instructed:

> now bump version and proceed to use the melodee release skill and create a new release. When the release images are fully published proceed to update prod to latest version (prod can be found at "ssh melodee").

## Transcription note

This record was transcribed by the release session's agent from the owner
instruction quoted above. It records an approval that already existed; the agent
did not originate it (ADR-0075-C03). `1.21.0` is a MINOR increment over the
published `1.20.2` contract under ADR-0016 because it adds additive endpoints,
schemas, and features while removing or redefining no `/api/v1` operation.
Changed components in this release are the API (`1.20.2` → `1.21.0`),
Admin UI (`2026.12.16` → `2026.12.17`), Auth UI (`2026.12.5` → `2026.12.6`,
re-vendored OpenAPI contract and generated types), and CLI (`2026.12.15` →
`2026.12.16`).
