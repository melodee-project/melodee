---
id: ADR-0078
title: "Junk source tracks are deleted during ingestion instead of opening reviews"
status: Accepted
record_kind: decision
scope: "component"
components:
  - "api"
categories:
  - "ingestion"
  - "media"
  - "review-queue"
summary: "Undecodable, unsupported and conversion-failed source files are deleted from the drop during ingestion, with an audit row, instead of opening review cases an operator cannot resolve."
date_recorded: "2026-12-13"
date_proposed: "2026-12-13"
date_accepted: "2026-12-13"
date_rejected: null
date_superseded: null
decision_authority: "Project owner"
decision_reference: "Owner instruction in the 2026-12-13 session: 'proceed to delete the audio_invalid, media.unsupported and media.tool_failed. I consider these \"junk\" tracks and should be deleted by the system when ingesting.'"
status_authority: "Project owner"
status_reference: "Owner instruction in the 2026-12-13 session: 'proceed to delete the audio_invalid, media.unsupported and media.tool_failed. I consider these \"junk\" tracks and should be deleted by the system when ingesting.'"
supersedes: []
superseded_by: []
amends: []
amended_by: []
refines:
  - ADR-0067
related_adrs:
  - ADR-0050
  - ADR-0052
  - ADR-0064
  - ADR-0076
legacy_ids: []
qualification: "Accepted by the project owner on 2026-12-13. Implemented and verified by unit tests, the 56-test disposable-database ingest suite and the media suite. Not yet released; the review cleanup was applied to the production installation on 2026-12-13 (733 rows removed after export)."
---

# ADR 0078 — Junk source tracks are deleted during ingestion instead of opening reviews

## 1. Context and problem statement

On 2026-12-13 the production installation carried **5,182 open review cases**. An
investigation of the queue and of the underlying files established that the media
subset of it was not actionable:

| Reason code | Rows | What it actually means |
|---|---|---|
| `audio_invalid` | 713 | the audio could not be decoded |
| `media.tool_failed` | 15 | the converter failed terminally |
| `media.unsupported` | 5 | the container/codec is outside the accepted source set |

Of the 730 unique files behind those 733 rows, **623 no longer existed** — their
drop directories had already been consumed — and of the 107 that remained, every
one failed the decode verification. Re-probing 107 of them with `ffmpeg`:

- 96 × `[mp3float] Header missing` — genuinely corrupt MP3 frames
- 1 × `[flac] invalid residual` — genuinely corrupt FLAC
- 10 × `[mjpeg] dqt: len 65013 is too large` — **audio perfectly decodable**; only
  the embedded cover art was damaged

So the queue contained three kinds of noise that no operator action could fix: a
record of bytes that no longer exist, bytes that cannot be decoded, and a decode
verification that was failing on a picture rather than on audio. Each row also
consumed the same triage attention as a real metadata decision.

## 2. Requirements and decision drivers

| Requirement or constraint | Source/reference | Impact on this decision |
|---|---|---|
| Review cases must be resolvable by a human decision | review queue product behavior | An unresolvable case is noise, not work |
| Automatic ingestion must not stall on unusable bytes | [ADR-0004](0004-automatic-ingest.md), [ADR-0055](0055-fair-bounded-auto-ingest-scans.md) | Junk must leave the drop so the release can complete |
| Mixed-folder cleanup of non-music files already exists | [ADR-0050](0050-inbound-video-handling.md) | Deleting non-music bytes inside a candidate is established behavior |
| Derived drop residue is reclaimed, not accumulated | [ADR-0064](0064-auto-ingest-cleans-up-ingested-release-directories.md), [ADR-0067](0067-drop-janitor-signature-bound-processing-receipts.md) | Deletion fits the existing lifecycle |
| An accepted source format may become supported later | [ADR-0068](0068-dsf-dsd-source-conversion.md), [ADR-0076](0076-wavpack-source-and-dsd-duration-tolerance.md), [ADR-0077](0077-extended-source-audio-formats.md) | `.wv` moved from unsupported to supported within one day — deletion of "unsupported" bytes is a real risk to state |
| Deletions must be attributable | [ADR-0006](0006-flat-adr-directory-governance.md) evidence principle | Every removal needs an audit row |

## 3. Alternatives considered

| Alternative | Advantages | Disadvantages and risks | Disposition |
|---|---|---|---|
| Keep opening review cases (current behavior) | Nothing is destroyed | 733 unresolvable rows; 96% of the whole queue points at deleted bytes | Rejected |
| Quarantine-move to `.quarantine-audio-invalid` (existing pattern for variant conflicts) | Recoverable; operator can inspect later | Still consumes disk, still needs a cleanup decision, and the owner's rule is deletion | Rejected by owner direction |
| Delete junk and log an audit row | Queue becomes actionable; drop drains; attributable | Irreversible; "unsupported" is a moving target | **Selected** |
| Delete only corrupt audio, keep unsupported reviews | Conservative | Leaves the queue with rows the owner considers junk | Rejected by owner direction |

## 4. Decision

1. **Junk is deleted at ingest time.** When a source track's disposition is
   `audio_invalid`, `media.unsupported` or `media.tool_failed`, the source file is
   removed from the drop instead of opening a review case. A zero-byte source file
   is junk for the same reason.
2. **Only those three outcomes delete.** Every other outcome — missing metadata,
   identity conflict/ambiguity, membership variant conflict, title rules, a source
   that changed underneath the reader, a missing path — is unchanged and still
   opens (or does not open) a review exactly as before.
3. **The decode check verifies audio.** Decode verification maps the audio stream
   only. A damaged embedded picture can no longer mark a decodable track as
   invalid, and therefore can no longer cause a deletion.
4. **Deletion is safe by construction.** Only a regular file is removed. A symlink
   is never followed and never removed, so a redirected path cannot cause
   unrelated bytes to be deleted as the service user, and a
   `/proc/<pid>/fd` handle is refused.
5. **Deletion is attributable.** Each removal writes one
   `operations_audit` row with action `ingest.junk_source_removed`, actor
   `system`, the reason code, the source path and whether the removal succeeded.
6. **The report distinguishes it.** The affected track is reported with
   `TrackAction::Rejected`, the same action already used for input that cannot be
   accepted, so callers and operators see "not usable" rather than "needs review".

Out of scope: deleting or closing review rows for other reasons, any change to
the review queue schema, and any reaping of already-open rows by the service.

## 5. Rationale

The queue's purpose is to collect decisions a person can make. A file that will
not decode, a container the product does not accept, and a converter that failed
terminally have no decision attached: re-reading the file yields the same result
forever, and if the bytes are already gone there is nothing to read. Keeping them
costs triage attention and hides the cases that do need judgement — 2,619 metadata
cases and 1,541 identity conflicts.

Deletion matches how the product already treats non-music bytes inside a
candidate folder (ADR-0050 deletes video by default), and it makes the drop drain
correctly: a release whose only unusable track is removed can complete and be
consumed instead of sitting in the drop with a permanent review.

The one real hazard is that "unsupported" is a property of the build, not of the
bytes: `.wv` was rejected before ADR-0076 and accepted the same day. The chosen
mitigation is not to keep the file but to make the *decision surface* honest: the
accepted-format list is documented, [ADR-0077](0077-extended-source-audio-formats.md)
widened it substantially, and each deletion is audited with its reason so a
misclassification is visible after the fact. The owner accepted this trade-off
explicitly; it is recorded here rather than silently implemented.

The decode-check correction is a prerequisite, not an optimization: without it the
new deletion rule would have destroyed 10 files whose audio is perfect.

## 6. Binding architectural constraints and invariants

| Constraint ID | Required or prohibited behavior | Verification reference |
|---|---|---|
| ADR-0078-C01 | `audio_invalid`, `media.unsupported` and `media.tool_failed` MUST delete the source file and MUST NOT create a review case. | V01 |
| ADR-0078-C02 | A zero-byte source MUST be treated as junk and removed. | V01 |
| ADR-0078-C03 | No other reason code may delete a source file. | V02 |
| ADR-0078-C04 | Decode verification MUST inspect the audio stream only, so an attached picture cannot fail a decodable track. | V03 |
| ADR-0078-C05 | Deletion MUST refuse symlinks, directories and non-existent paths, and MUST NOT use a `/proc/<pid>/fd` handle as the deletion target. | V04 |
| ADR-0078-C06 | Every removal MUST write exactly one `ingest.junk_source_removed` audit row carrying the reason and path. | V01 |
| ADR-0078-C07 | The affected track MUST be reported as `Rejected`, never `Published` or `Review`. | V01 |

## 7. Consequences and trade-offs

### Positive consequences

- Corrupt and unusable bytes stop accumulating in the drop and in the queue.
- A release containing a junk track can still complete and be consumed.
- The review queue becomes a list of decisions a person can actually make.
- 10 tracks with valid audio are now ingested instead of being rejected for bad
  cover art.

### Negative consequences and risks

- **Irreversible.** Deleted media is not recoverable from the product.
- **"Unsupported" is build-relative.** A format rejected today may be supported
  tomorrow; deleting it loses the chance to ingest it later.
- **Transient tool failures delete.** A timeout or resource failure that is
  reported as `media.tool_failed` removes the file rather than retrying it later.
- Mitigation: the audit row records why and when, the accepted-format list is
  documented, and ADR-0077 already widened that list. If this proves too
  aggressive, the narrowest reversal is to delete only `audio_invalid` and keep
  the other two as non-blocking observations.

### Compatibility and product behavior

No API, schema or client change. Operator-visible behavior changes: junk tracks
no longer appear as review cases, and the affected files disappear from the drop.

## 8. Security, privacy and data integrity

Deletion is confined to a regular file beneath the operator-owned inbound tree
and runs as the non-root service user. The symlink and `/proc` refusals
(ADR-0078-C05) are the load-bearing control: without them a crafted drop could
redirect a delete onto unrelated bytes. The audit row is the record of the
action, so an accidental or hostile deletion is attributable after the fact.

## 9. Performance, memory and operational implications

Removal is one `unlink` per junk track — negligible next to the decode that
already happened. It reduces work overall: a junk file previously produced a
review row, report entry and repeated scans, and its directory could never be
consumed.

## 10. Implementation, migration and recovery

- `api/src/media/mod.rs`: `verify_decode` maps `0:a:0`, so only audio is decoded.
- `api/src/ingest/pipeline.rs`: `JUNK_SOURCE_REASONS`, `is_junk_source_reason` and
  `discard_junk_source` (symlink-safe); the inspect-failure branch, the admission
  branch and the zero-byte readiness guard apply the policy and audit it.
- No migration and no schema change.
- Recovery: a deletion cannot be undone from the product. The audit row and the
  job report identify what was removed; restoring means re-obtaining the source.

## 11. Verification and architectural fitness

| Verification ID | Constraint(s) | Test/check or review method | Expected result | Evidence/status |
|---|---|---|---|---|
| V01 | C01, C02, C06, C07 | `api/tests/ingest.rs::corrupt_and_empty_sources_are_deleted_as_junk_without_partial_release` | corrupt and zero-byte sources removed; exactly 2 audit rows; zero junk reviews; no release/assets | Passed |
| V02 | C03 | `pipeline::quality_comparison_tests::junk_source_reasons_are_exactly_the_unusable_media_codes` | only the three codes are junk; metadata/identity/`job.source.missing`/`media.output_invalid` are not | Passed |
| V03 | C04 | `media` decode mapping `0:a:0`; manual reproduction: 10 files failing with `[mjpeg]` decode cleanly with audio-only mapping | a corrupt attachment no longer marks the track invalid | Passed (manual, 10/10) |
| V04 | C05 | `pipeline::quality_comparison_tests::discard_junk_source_removes_only_regular_files` | directory refused, symlink refused and target survives, absent path reports false | Passed |
| V05 | C01 | `make -C api test-ingest` (disposable PostgreSQL) and `cargo test --lib` | 56 ingest + 264 lib tests pass | Passed |

## 12. Related decisions and references

| Relationship | Reference | Explanation |
|---|---|---|
| Refines | [ADR-0067](0067-drop-janitor-signature-bound-processing-receipts.md) | Extends drop hygiene from receipts and residue to unusable source bytes |
| Related | [ADR-0050](0050-inbound-video-handling.md) | Precedent: non-music bytes inside a candidate are deleted by default |
| Related | [ADR-0052](0052-membership-variant-conflict-review.md) | Variant conflicts still open a review; they are a real decision |
| Related | [ADR-0064](0064-auto-ingest-cleans-up-ingested-release-directories.md) | Consumption now succeeds instead of being blocked by an unusable track |
| Requirement | [docs/operations.md](../../docs/operations.md) | Operator documentation states that junk tracks are removed |
| Evidence | `design/evidence/2026-12-13-junk-source-deletion.md` | Queue investigation, the 107-file re-probe and the applied cleanup |

## 13. Decision authority and lifecycle history

| Date | Event | Authority | Reference / explanation |
|---|---|---|---|
| 2026-12-13 | Proposed | Release session (agent-authored) | Drafted from the review-queue and file investigation |
| 2026-12-13 | Accepted | Project owner | Owner instruction: "proceed to delete the audio_invalid, media.unsupported and media.tool_failed. I consider these \"junk\" tracks and should be deleted by the system when ingesting." |

The owner selected the direction directly; the agent transcribed the instruction,
implemented it and recorded the accepted risk (section 7).

## 14. As-built reconstruction and outstanding decisions

Not an as-built reconstruction.

Outstanding follow-ups, explicitly not decided here:

1. **Reaping already-open rows.** 3,180 of 3,303 unique review paths no longer
   exist. The owner cleared the junk subset manually on 2026-12-13; whether the
   service should age out reviews whose source is gone is a separate decision.
2. **Quarantine as an alternative default.** If irreversibility proves costly, the
   existing `.quarantine-*` move can replace deletion without other changes.
3. **Distinguishing terminal from transient tool failure.** `media.tool_failed`
   currently deletes; retrying first (bounded) would be safer for resource
   exhaustion and is not implemented.
