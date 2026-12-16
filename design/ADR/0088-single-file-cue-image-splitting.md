---
id: ADR-0088
title: "Single-file CUE + image splitting as an operator pre-processing tool"
status: Superseded
record_kind: decision
scope: "component"
components:
  - "distribution"
categories:
  - "operations"
  - "ingestion"
  - "tooling"
summary: "A dry-run-first operator tool splits one CUE sheet over one lossless image into verified 320 kbps/48 kHz MP3 tracks, then unlinks the CUE, CUE rip logs and source image while retaining artwork and NFO sidecars."
date_recorded: "2026-12-14"
date_proposed: "2026-12-14"
date_accepted: "2026-12-14"
date_rejected: null
date_superseded: "2026-12-16"
decision_authority: "Project owner"
decision_reference: "Owner task instruction for a CUE + single-image FLAC splitter that produces ingestible MP3 albums, and approval of its implementation plan in the 2026-12-14 session."
status_authority: "Project owner"
status_reference: "Owner task instruction for a CUE + single-image FLAC splitter that produces ingestible MP3 albums, and approval of its implementation plan in the 2026-12-14 session."
supersedes: []
superseded_by:
  - ADR-0090
amends: []
amended_by: []
refines: []
related_adrs:
  - ADR-0004
  - ADR-0064
  - ADR-0084
  - ADR-0085
legacy_ids: []
qualification: "Accepted by the project owner on 2026-12-14. Implemented as scripts/ops/split-cue-albums.py with tests in tests/test_split_cue_albums.py and a disposable-pipeline admission proof; not released and not merged."
---

# ADR 0088 — Single-file CUE + image splitting as an operator pre-processing tool

## 1. Context and problem statement

Melodee ingests a multi-file CUE sheet correctly, one `FILE` per track. A
single-file sheet — one CUE sheet, one lossless audio image, several `TRACK`
entries — is deliberately not split by `api/src/ingest/source.rs`: `parse_cue`
marks it `single_file` and `cue_applicable` filters it out. The directory then
becomes one album-long Track or opens a `source.incomplete` review because album
or track fields are missing.

The owner accepts this product boundary and cleans such releases before bringing
them into Melodee. Doing that by hand usually means extracting segments with an
external tag editor, then remembering to remove the image and CUE rip residue.
The task is to make that pre-processing repeatable and safe without turning it
into ingestion behavior.

## 2. Requirements and decision drivers

| Requirement or constraint | Source/reference | Impact on this decision |
|---|---|---|
| Single-file CUE input remains outside the API's split support | `api/src/ingest/source.rs`; [ADR-0004](0004-automatic-ingest.md) | The tool is a separate operator action, not a new ingest path |
| The result must be admitted without a `source.incomplete` review | ingest admission fields in `api/src/ingest/` | Every output must carry title, artist, album, track number and year, including both year tags Melodee reads |
| Never invent a release year | [ADR-0085](0085-robust-release-year-discovery.md) | Only CUE, NFO, directory and ancestor evidence may supply the year; absence is a failed directory |
| Destructive cleanup needs evidence and a bounded path | [ADR-0084](0084-inbound-drop-resolution-outcomes.md), [ADR-0064](0064-auto-ingest-cleans-up-ingested-release-directories.md) | Outputs are verified before named source files are unlinked; directories and unrelated files are not removed |
| Operator runs this before a release reaches Melodee | established drop model | Dry-run is the default and the tool never runs from ingestion |
| The splitter must not damage multi-file releases or unrelated audio | existing accepted CUE handling | A multi-FILE sheet, multiple CUE sheets, extra audio, symlinks and out-of-root targets are left untouched |

## 3. Alternatives considered

| Alternative | Advantages | Disadvantages and risks | Disposition |
|---|---|---|---|
| Teach ingestion to split single-file CUE images | One workflow for operators | Changes the deliberately limited ingest boundary, mixes splitting with admission, and makes source deletion an automatic product action | Rejected; the owner selected an out-of-band tool |
| Use an existing desktop splitter or a script built on a tagging library | Less code | New dependency, often trash-based deletion, hard to audit verification and safe symlink handling in this repository | Rejected |
| Add a tested standard-library operator script around `ffmpeg`/`ffprobe` | Uses the existing media tools, keeps the product boundary, verifies before deletion, is testable on synthetic albums | Operators must invoke it explicitly; full-length albums cost a decode/encode pass and temporary disk space | **Selected** |

## 4. Decision

1. **Operator-only pre-processing.** `scripts/ops/split-cue-albums.py` is the
   supported tool. It is not called by an ingest job, watcher, scheduled task or
   API endpoint. Melodee's CUE parsing and admission behavior are unchanged.
2. **Target shape is narrow.** A release directory must have exactly one CUE
   sheet whose `FILE` references one lossless image in that directory, no other
   audio, and no nested audio or CUE sheet. Multi-file sheets, multiple sheets and
   unsupported layouts are skipped. The tool refuses symlinks, path traversal and
   targets outside an optional `--root`.
3. **Plan, then verify, then delete.** Dry-run is the default. With `--apply`,
   every track is encoded from the image, tagged as ID3v2.4 and verified for MP3
   profile, required tags, APIC and the duration guard before any source file is
   unlinked. The required tags include both `TYER` and `TDRC`; the year comes from
   CUE `REM DATE`, NFO, the directory or an ancestor, never from an external
   lookup. A contradiction between surviving NFO metadata and the values about to
   be written fails the directory rather than creating a new review.
4. **Audio and names follow the admission target.** Segments start at `INDEX 01`
   and end at the next `INDEX 01` (or image end); `INDEX 00` is validated but is
   not a cut point. Output is 320 kbps CBR, 48 kHz stereo MP3 named
   `NN - <safe title>.mp3`, with disc-local `TRCK` and `TPOS` when a disc is known.
5. **Deletion is exact.** After every MP3 is verified, the tool unlinks the CUE
   sheet, sibling `*.log`, `*.accurip` and `*.cue.log` files, and the referenced
   source image. Artwork, `.nfo` files and unrelated leftovers remain. It uses
   `os.remove`/named unlinks, never a trash service, directory deletion or
   recursive removal.
6. **No guessed year or split point.** Missing/ambiguous evidence, malformed
   sheets, missing images, unavailable tags and failed duration checks fail
   without deleting anything. CUE sheets over 1,000 tracks and oversized or
   unreadable sidecars are refused.
7. **Idempotence.** If all expected outputs already exist beside a retained CUE,
   the directory is skipped as already split. A successful split removes the CUE,
   so a later run has no candidate and is a no-op.

## 5. Rationale

This cleanly separates two jobs with different trust models. Ingestion admits
music and must never guess an audio boundary or delete an owner's source image
before producing something. The operator tool can re-encode the image, inspect
the actual outputs, and then remove the pre-processing inputs. It uses media
tools already required for the catalog and keeps the tag writer in the standard
library so both year frames can be verified byte-for-byte.

The narrow target is intentional: a directory that already works through normal
ingestion must not be rewritten by a helper. The dry-run plan lets an operator
see exact track durations and deletion names before running the only destructive
mode.

## 6. Binding architectural constraints and invariants

| Constraint ID | Required or prohibited behavior | Verification reference |
|---|---|---|
| ADR-0088-C01 | The splitter MUST remain an explicitly invoked operator tool and MUST NOT change API ingestion, contracts or automatic watcher behavior. | V05 |
| ADR-0088-C02 | Dry-run MUST make no writes or deletions. Only `--apply` may write, and it MUST refuse symlinks, path traversal and targets outside `--root`; no network or writes outside the target directory are permitted. | V01, V04 |
| ADR-0088-C03 | Each output MUST be a decodable 320 kbps CBR, 48 kHz stereo MP3 with ID3v2.4 `TIT2`, `TPE1`, `TPE2`, `TALB`, `TRCK`, both `TYER` and `TDRC`, and optional disc, genre and front-cover `APIC`; a year MUST come only from the stated local evidence and MUST NOT be invented. | V02 |
| ADR-0088-C04 | Segment cuts MUST start at `INDEX 01` and end at the next `INDEX 01` or image end; every segment duration MUST be within one second of that range. | V02 |
| ADR-0088-C05 | Before the first unlink, every MP3 MUST be written and verified, the duration guard MUST pass, and no expected output name may already exist. A parse, encode, probe, tag or duration failure MUST leave every original file in place. | V01, V02 |
| ADR-0088-C06 | Deletion MUST be limited to the CUE, `*.log`, `*.accurip`, `*.cue.log` and the referenced source image, by named unlink only; `.nfo`, artwork and unrelated files MUST remain. Directories MUST NOT be removed as part of the cleanup. | V03 |
| ADR-0088-C07 | A directory with a retained CUE and all expected outputs MUST be skipped as already split; a successful split re-run MUST be a no-op. Existing outputs MUST NOT be overwritten. | V03 |
| ADR-0088-C08 | Sheets over 1,000 tracks or with unsupported/malformed structure MUST be refused without guessing a split point. | V01 |

## 7. Consequences and trade-offs

### Positive consequences

- Single-file CUE albums can become ordinary per-track albums before ingestion
  and reach the catalog with the required metadata.
- The operator sees the exact plan and deletion set before applying it.
- Verification gates every destructive action, and the tool does not create a new
  ingest behavior or contract.

### Negative consequences and risks

- Full Album encode/decode is required and temporary staging needs roughly the
  size of the MP3 output.
- The source image and CUE rip logs are deliberately gone after success; there is
  no recovery through the tool.
- A failure while unlinking after verification cannot restore files already
  removed without a trash mechanism, which this decision forbids. The tool
  preflights targets and reports exactly what was removed.
- The tool does not lock against a concurrently running watcher. Operators must
  run it before exposing the directory to automatic ingestion.

### Compatibility and product behavior

No API, schema, OpenAPI, CLI, storage or ingestion behavior changes. Operators
gain an explicit pre-processing command; directories that do not match the
single-file shape are never modified.

## 8. Security, privacy and data integrity

The tool reads only the target tree and its ancestor names, rejects path
traversal and symlinks, and writes only a hidden staging directory and final
outputs inside the target. It uses no network, credentials or external services.
Input text is bounded (256 KiB sidecars, 4,096-character lines, 1,000 tracks) and
ID3/image sizes are bounded. Source image deletion requires successful decode,
tag and duration checks. The tool does not remove directories, follows no
symlinks while recursing and refuses to overwrite existing output names.

## 9. Performance, memory and operational implications

Cost is dominated by decoding the lossless image and encoding its segments with
`ffmpeg`; all segments are processed once. Staging holds tagless audio and tagged
intermediates until verification, so free space on the target volume must cover
the output size. Tag verification reads only the ID3v2 header and frames.
Operators should run on a directory before it is visible to auto-ingest and use
the default dry-run to inspect large one-file albums.

## 10. Implementation, migration and recovery

- `scripts/ops/split-cue-albums.py` implements discovery, the bounded CUE parser,
  year evidence, `ffprobe` checks, the standard-library ID3v2.4 writer/reader,
  `ffmpeg` segment encoding, verification, staging, publication and named unlink.
- `tests/test_split_cue_albums.py` covers dry-run, media/tag output, deletion and
  retained sidecars, failure invariance, idempotence, recursion and symlink/root
  refusal.
- `docs/operations.md` documents the command and exact cleanup rules.
- No migration and no schema change. Recovery before deletion is the staging
  rollback. Recovery after deletion is an operator backup; the tool never uses
  trash and never removes a directory.

## 11. Verification and architectural fitness

| Verification ID | Constraint(s) | Test/check or review method | Expected result | Evidence/status |
|---|---|---|---|---|
| V01 | C02, C05, C08 | `python3 -m pytest tests/test_split_cue_albums.py -q` dry-run and failure cases | No writes for dry-run; malformed CUE, missing image and absent year leave byte-identical trees and exit non-zero | Passed |
| V02 | C03, C04 | The same suite's apply test probes three MP3s and inspects ID3v2.4 frames | MP3, 320 kbps, 48 kHz, stereo; required text/year/APIC frames present; durations within one second | Passed |
| V03 | C06, C07 | The same suite checks deleted/retained files and reruns | CUE, rip logs and image gone; artwork/NFO remain; rerun and all-existing-output cases are no-ops | Passed |
| V04 | C02 | The same suite runs a recursive root with a linked album outside it and tests root refusal | Nested albums split; outside symlink target unchanged; outside-root paths refused | Passed |
| V05 | C01 | Disposable API/database pipeline run over a split synthetic album, using the real `source::describe` and `pipeline::ingest_release` | Release admitted with three Published tracks, positions 1–3, year 2004 and zero open reviews | Passed — disposable run on 2026-12-14: 3 tracks, 1 Release created, 0 reviews |

## 12. Related decisions and references

| Relationship | Reference | Explanation |
|---|---|---|
| Related | [ADR-0004](0004-automatic-ingest.md) | Automatic ingestion remains the owner of admission; this tool does not add an ingest path |
| Related | [ADR-0064](0064-auto-ingest-cleans-up-ingested-release-directories.md) | Established consume/cleanup after ingestion; the splitter is before ingestion |
| Related | [ADR-0084](0084-inbound-drop-resolution-outcomes.md) | Verified, bounded deletion model this tool follows without changing drop policies |
| Related | [ADR-0085](0085-robust-release-year-discovery.md) | Year evidence shapes and no-invention rule reused for tags |
| Evidence | [scripts/ops/split-cue-albums.py](../../scripts/ops/split-cue-albums.py), [tests/test_split_cue_albums.py](../../tests/test_split_cue_albums.py) | Implementation and executable verification |

## 13. Decision authority and lifecycle history

| Date | Event | Authority | Reference / explanation |
|---|---|---|---|
| 2026-12-14 | Proposed | Session (agent-authored) | Written from the owner's task instruction for the splitter |
| 2026-12-14 | Accepted | Project owner | Owner task instruction and approval of the implementation plan in the 2026-12-14 session |

## 14. As-built reconstruction and outstanding decisions

Not an as-built reconstruction. The implementation follows the accepted task
instruction. The disposable admission proof (V05) passed and no unresolved
qualification remains; release and merge are deliberately outside this change.
