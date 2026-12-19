# Release 1.16.0 — owner approval record

Per [ADR-0075](../../../ADR/0075-release-approval-evidence-and-complete-check-verification.md),
this record is the durable evidence that the project owner authorized the next
product release, image publication and production update before the release pull
request, merge, tag, GitHub release, image publication and production update.

| Field | Value |
| --- | --- |
| Version | `1.16.0` (product SemVer; equals the API version per ADR-0045) |
| Increment rationale | MINOR over the published `1.15.0` baseline per ADR-0016: backward-compatible additive contract change. The release adds the shared bounded sidecar metadata engine and offline diagnostics (ADR-0097), administrable Release aliases and complete native-search counts (ADR-0098, ADR-0016, ADR-0063), and the read-only administrative sidecar File Inspector (ADR-0099). Native search adds the required `counts` object and Release detail exposes a bounded alias collection; no `/api/v1` operation or field is removed or redefined. The `1.15.0` → `1.16.0` functional comparison records the additive delta. |
| Approving authority | Project owner |
| Approval date | 2026-12-19 |
| Authorized actions | Prepare and open the 1.16.0 release pull request, merge it to `main` with a merge commit, create and push the annotated tag `v1.16.0`, create the GitHub release, publish the release component images to GHCR, update the distribution lock with the registry-confirmed digests, update the production installation to the published 1.16.0 release images (including the required operational database backup and schema migration steps), and clean up the merged work branch. |
| Withheld actions | Changing qualification status, marking independent-review defects fixed, changing GitHub settings, Pages, DNS or the custom domain, and any release of a different version. |
| Base commit | `213ead3` (latest `main`, merge of PR #87: `chore/release-1.15.0-lock-digests`) |
| Prepared feature commit | `6c541af` on `sph.2026-12-19.01` (shared sidecar engine, parsers and offline diagnostics; Release aliases and search counts; read-only Admin UI File Inspector; sidecar test fixtures; ADR-0097, ADR-0098, ADR-0099; contract re-vendor and changelogs) |

## Authorization reference (verbatim)

Owner instruction authorizing the new release, release image artifacts and production update:

> use the melodee release skill and publish a new release, when the release images are fully updated proceed to update prod (ssh melodee).

## Transcription note

This record was transcribed by the release session's agent from the owner
instruction quoted above. It records an approval that already existed; the agent
did not originate it (ADR-0075-C03). The owner did not name a version; the next
policy-legal version is `1.16.0`, a MINOR increment over the published `1.15.0`
contract under ADR-0016 because the release is additive and removes or redefines
no `/api/v1` operation (see the contract comparison evidence). Changed
components in this release are the API (`1.15.0` → `1.16.0`), Admin UI
(`2026.12.9` → `2026.12.10`) and CLI (`2026.12.9` → `2026.12.10`); Auth UI
source is unchanged and remains `2026.12.2` (its vendored API artifact, generated
bindings and release pin are refreshed mechanically for the new contract, as in
prior releases). Image publication and the production update are included because
the owner explicitly requires the release images to be fully updated and directs
updating production via `ssh melodee`; no other scope is claimed.
