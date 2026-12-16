# Release 1.13.0 — owner approval record

Per [ADR-0075](../../../ADR/0075-release-approval-evidence-and-complete-check-verification.md),
this record is the durable evidence that the project owner authorized release
1.13.0 before the release pull request, merge, tag, GitHub release, image
publication and production update.

| Field | Value |
| --- | --- |
| Version | `1.13.0` (product SemVer; equals the API version per ADR-0045) |
| Increment rationale | MINOR over the published `1.12.0` baseline per ADR-0016: backward-compatible additive contract change. The release adds the read-only `GET /api/v1/admin/storage/inbound/reviews` operation and six schemas for contextual inbound review/ingest diagnostics (ADR-0093), the Admin UI inbound badges/diagnostics dialog, and the CLI `admin storage inbound-reviews` command; it also carries ADR-0092 verified-tree release verification and the automatic-ingest drop-root/review-reconciliation fixes. Existing `/api/v1` operations and fields are unchanged; the 1.12.0 → 1.13.0 comparison is additive. |
| Approving authority | Project owner |
| Approval date | 2026-12-16 |
| Authorized actions | Prepare and open the 1.13.0 release pull request, merge it to `main` with a merge commit, create and push the annotated tag `v1.13.0`, create the GitHub release, publish the release component images to GHCR, update the distribution lock with the registry-confirmed digests, update the production installation to the published 1.13.0 release images (including the required operational database backup and schema migration steps), and clean up the merged work branch. |
| Withheld actions | Changing qualification status, marking independent-review defects fixed, changing GitHub settings, Pages, DNS or the custom domain, and any release of a different version. |
| Base commit | `aa9971f` (latest `main`, merge of PR #81: `fix/auto-ingest-root-and-reconcile-starvation`) |

## Authorization reference (verbatim)

Owner instruction authorizing release 1.13.0, image publication and production update:
> use the melodee release skill and proceed to create release 1.13.0, once the image has been published proceed to update production

The target version `1.13.0` is named explicitly. Under ADR-0016 it is a MINOR
increment over the published `1.12.0` contract. Changed components in this
release are the API (`1.12.0` → `1.13.0`), Admin UI (`2026.12.6` → `2026.12.7`),
and CLI (`2026.12.6` → `2026.12.7`); Auth UI source is unchanged and remains
`2026.12.1` (its vendored API artifact and generated bindings are refreshed
mechanically for the new contract, as in prior releases). The release branch is
`feat/inbound-review-diagnostics`, based on `main` at `aa9971f`; the prepared
release work is commit `34529ff`.

## Transcription note

This record was transcribed by the release session's agent from the owner
instruction quoted above. It records an approval that already existed; the
agent did not originate it (ADR-0075-C03). Image publication to GHCR, the lock
digest update and the production update are included because the owner
explicitly directed that the published image be used to update production; no
other scope is claimed. The prepared feature/release commit `34529ff` was
already on the review branch when this record was captured; it had not been
opened as a release PR, merged, tagged, published or deployed. This record is
committed before those release actions, following ADR-0075's recovery guidance
for an in-flight release with missing approval evidence.
