# Release 1.17.0 — owner approval record

Per [ADR-0075](../../../ADR/0075-release-approval-evidence-and-complete-check-verification.md),
this record is the durable evidence that the project owner authorized the next
product release, image publication and production update before the release pull
request, merge, tag, GitHub release, image publication and production update.

| Field | Value |
| --- | --- |
| Version | `1.17.0` (product SemVer; equals the API version per ADR-0045) |
| Increment rationale | MINOR over the published `1.16.0` baseline per ADR-0016: backward-compatible additive contract change. The release adds purpose-aware artwork discovery, durable searches and conditional publication (ADR-0100), and a configurable per-server maximum artwork source-image size (ADR-0101, amending ADR-0049 and ADR-0096). The owned artwork surfaces gain additive fields and operations; no `/api/v1` operation or field is removed or redefined. The `1.16.0` → `1.17.0` functional comparison records the additive delta. |
| Approving authority | Project owner |
| Approval date | 2026-12-22 |
| Authorized actions | Prepare and open the 1.17.0 release pull request, merge it to `main` with a merge commit, create and push the annotated tag `v1.17.0`, create the GitHub release, publish the release component images to GHCR, update the distribution lock with the registry-confirmed digests, update the production installation to the published 1.17.0 release images (including the required operational database backup and schema migration steps), and clean up the merged work branch. |
| Withheld actions | Changing qualification status, marking independent-review defects fixed, changing GitHub settings, Pages, DNS or the custom domain, and any release of a different version. |
| Base commit | `6c06739` (latest `main`, merge of PR #89: `chore/release-1.16.0-lock-digests`) |
| Prepared feature commit | `dcc5df2` on `sph.2026-12-19.02` (artwork manager, provider discovery and identity resolution; artwork cache and legacy-sidecar corrections; Admin UI artwork search progress and batch health; configurable maximum artwork image size; ADR-0100, ADR-0101; contract re-vendor and changelogs) |

## Authorization reference (verbatim)

Owner instruction authorizing the new release, release image artifacts and production update:

> use the melodee release skill and publish a new release. After new images have been published proceed to update prod (ssh melodee) with latest version.

The owner confirmed the target version before any release mutation in the same
session by selecting the release option labelled `Release 1.17.0 (Recommended)`
with the description "MINOR release over 1.16.0 with the proposed component
bumps; includes image publication and production update."

## Transcription note

This record was transcribed by the release session's agent from the owner
instruction quoted above. It records an approval that already existed; the agent
did not originate it (ADR-0075-C03). The owner did not initially name a version;
before any release mutation the owner confirmed `1.17.0`, a MINOR increment over
the published `1.16.0` contract under ADR-0016 because the release is additive
and removes or redefines no `/api/v1` operation (see the contract comparison
evidence). Changed components in this release are the API (`1.16.0` → `1.17.0`),
Admin UI (`2026.12.10` → `2026.12.11`) and CLI (`2026.12.10` → `2026.12.11`);
Auth UI source is unchanged and remains `2026.12.2` (its vendored API artifact,
generated bindings and release pin are refreshed mechanically for the new
contract, as in prior releases). Image publication and the production update are
included because the owner explicitly requires the release images to be fully
updated and directs updating production via `ssh melodee`; no other scope is
claimed.
