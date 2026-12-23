# Release 1.18.0 — owner approval record

Per [ADR-0075](../../../ADR/0075-release-approval-evidence-and-complete-check-verification.md),
this record is the durable evidence that the project owner authorized the
`1.18.0` product release before the release pull request, merge, tag, and
GitHub release.

| Field | Value |
| --- | --- |
| Version | `1.18.0` (product SemVer; equals the API version per ADR-0045) |
| Increment rationale | MINOR over the published `1.17.0` baseline per ADR-0016: backward-compatible additive contract change. The release adds the optional local MusicBrainz PostgreSQL mirror and Release/Artist lookup endpoints (ADR-0104), explicit native playback presence, seeded random Track pagination and opt-in playlist list dynamic counts (ADR-0105), unified in-memory server log viewer (`GET /api/v1/admin/logs`), configurable server pagination defaults (`MELODEE_DEFAULT_PAGE_SIZE`, `MELODEE_MAX_PAGE_SIZE`), additive provider identifier fields on Artist/Release edit surfaces, redirected manual artwork URL fetching (ADR-0103), and streamlined catalog curation authorization (ADR-0102). No `/api/v1` operation or field is removed or redefined. The `1.17.0` → `1.18.0` functional comparison records the additive delta. |
| Approving authority | Project owner |
| Approval date | 2026-12-22 |
| Authorized actions | Prepare and open the `1.18.0` release pull request, merge it to `main` with a merge commit, create and push the annotated tag `v1.18.0`, create the GitHub release `v1.18.0`, verify all workflow runs for the release commit and tag, and clean up the merged release branch. |
| Withheld actions | Publishing GHCR container images (`publish-images.yml`), updating `versions.lock.json` image digests, deploying to production, changing qualification status, marking independent-review defects fixed, changing GitHub settings, Pages, DNS or the custom domain, and any release of a different version. |
| Base commit | `7fc44af` (latest `main`, merge of PR #102: `fix(admin-ui): eliminate dynamic method call in mock-api sort helper`) |
| Included feature commit | `49f3b15` on `main` (PR #98: local MusicBrainz mirror, artwork/curation improvements, View Logs, configurable pagination, native playback presence, seeded random paging, playlist dynamic counts; ADR-0102, ADR-0103, ADR-0104, ADR-0105), plus dependency updates (PRs #60–#72, #90–#95, #100) and Code Scanning remediation (PRs #99, #101, #102) |

## Authorization reference (verbatim)

In response to the numbered options presented by the agent — where option 1 was
clearing the final 2 Code Scanning alerts in `admin-ui/tests/fixtures/mock-api.mjs`
and option 2 was cutting the next Melodee product release (`1.18.0`) end-to-end
via the `melodee-release` workflow (excluding GHCR image publication and
production deployment unless requested) — the project owner replied:

> do 1 and then procee with 2

## Transcription note

This record was transcribed by the release session's agent from the owner
instruction quoted above. It records an approval that already existed; the agent
did not originate it (ADR-0075-C03). `1.18.0` is a MINOR increment over the
published `1.17.0` contract under ADR-0016 because the release is additive and
removes or redefines no `/api/v1` operation (see the contract comparison
evidence). Changed components in this release are the API (`1.17.0` → `1.18.0`),
Admin UI (`2026.12.11` → `2026.12.12`), Auth UI (`2026.12.2` → `2026.12.3`),
and CLI (`2026.12.11` → `2026.12.12`). Image publication and production
deployment were not requested and remain explicitly withheld.
