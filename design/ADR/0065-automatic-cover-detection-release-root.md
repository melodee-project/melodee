---
id: ADR-0065
title: "Automatic cover detection searches the release root of nested watcher candidates"
status: Accepted
record_kind: decision
scope: component
components:
  - api
categories:
  - ingestion
  - artwork
summary: "Watcher-created ingest jobs carry the candidate's ancestor directories within the drop, and cover detection looks for a conventional cover file among their direct children when the candidate's own tree has none, so multi-disc releases pick up the artwork at their release root."
date_recorded: "2026-12-11"
date_proposed: "2026-12-11"
date_accepted: "2026-12-11"
date_rejected: null
date_superseded: null
decision_authority: "Project owner"
decision_reference: "Owner instruction in the 2026-12-11 session: a release ingested from a drop directory such as `…/Post Malone - Stoney (10 Year Anniversary) (2026)` must pick up the `cover.jpg` beside its disc directories during ingestion instead of showing a not-found placeholder."
status_authority: "Project owner"
status_reference: "Owner instruction in the 2026-12-11 session selecting this direction."
supersedes: []
superseded_by: []
amends: []
amended_by:
  - ADR-0066
refines: []
related_adrs:
  - ADR-0004
  - ADR-0018
  - ADR-0054
  - ADR-0064
legacy_ids: []
qualification: "Accepted on owner direction the same day it was recorded. Implemented with unit and disposable-DB coverage; real-corpus cover qualification remains separate."
---

# ADR 0065 — Automatic cover detection searches the release root of nested watcher candidates

## 1. Context and problem statement

The watcher ([ADR-0004](0004-automatic-ingest.md)) emits one ingest candidate
per directory that holds direct audio, so a release laid out as
`<release>/Disc 01/`, `<release>/Disc 02/` with `cover.jpg` at the release
root produces one ingest job per disc directory, each with its own source
root. Automatic cover detection
(`api/src/ingest/cover.rs`) scans only within the ingest source root: the
conventional cover-file lane walks the candidate's own tree, and the embedded
lane probes that tree's audio files. The release root is never in any candidate
source tree, so the artwork beside the disc directories is invisible to
ingestion.

The 2026-12-11 production observation confirmed this: the flat releases in the
same drop ingested with `ingest.cover … attached … origin=file:cover.jpg`,
while every `Disc 01`/`Disc 02` job of the multi-disc releases audited `no
verified cover found` and their Releases carry no artwork; the Admin UI shows
the not-found placeholder. The owner expects the cover beside the discs to be
picked up during ingestion.

[ADR-0064](0064-auto-ingest-cleans-up-ingested-release-directories.md) makes
this time-critical: once the disc directories are consumed, the media-free
release root — artwork included — is consumed with them, so a cover not
detected during ingestion is lost from the drop and can only be re-supplied by
hand. Detection never mutates the source tree and never overwrites owner-set
artwork, so widening its search is the only safe place to fix this.

## 2. Requirements and decision drivers

| Requirement or constraint | Source/reference | Impact on this decision |
|---|---|---|
| The cover beside the disc directories is ingested | Owner instruction 2026-12-11 | Cover detection must see the release root of nested candidates |
| Cover detection stays inside verified, bounded, symlink-safe code | [ADR-0009](0009-storage-and-ingestion.md) source custody; existing cover module contract | Reuse the existing verification floor and attachment rules |
| Only automatic ingestion of watcher candidates changes | [ADR-0004](0004-automatic-ingest.md) | Manual ingestion and flat candidates keep today's behaviour |
| Owner-set artwork is never replaced; attachment is best-effort | Existing cover module contract | Unchanged attachment rules |
| A release must not pick up a sibling release's artwork | Drop tree shared with other inbound utilities and nested collections | Search only direct children of ancestor directories |
| The release root may be consumed after ingestion | [ADR-0064](0064-auto-ingest-cleans-up-ingested-release-directories.md) | Detection must happen during ingestion, not afterwards |

## 3. Alternatives considered

| Alternative | Advantages | Disadvantages and risks | Disposition |
|---|---|---|---|
| Keep the current behaviour; operators upload covers by hand | No change | Does not satisfy the owner's expectation; [ADR-0064](0064-auto-ingest-cleans-up-ingested-release-directories.md) deletes the residue cover before anyone can use it | Rejected |
| Scan the full subtree of every ancestor directory | Finds covers at any ancestor depth | A release would pick up a sibling release's conventional cover file under a shared parent (e.g. `2024/SingleA/cover.jpg` leaking into `SingleB`); unbounded false positives in a shared drop | Rejected |
| Watcher-level release grouping: ingest the release root as one candidate | One job, one source tree, cover found naturally | Changes ingest granularity and release semantics established by [ADR-0004](0004-automatic-ingest.md)/[ADR-0018](0018-ingestion-pipeline-as-built.md); breaks nested single layouts (`Various/2024/Single`) | Rejected |
| Cover module walks up the filesystem from the source root | No payload change | The cover module does not know the inbound boundary; walking parents by path is unsafe for manual sources and outside the drop contract | Rejected |
| Watcher passes the candidate's ancestor chain within the drop as cover-search roots; detection scans their direct children | Bounded, inbound-fenced, sibling-safe; scoped to watcher-created jobs; reuses all existing verification | Covers deeper than the release root's direct children are still missed (operator path remains) | Selected |

## 4. Decision

A watcher-created ingest job carries, in its payload, the inbound-relative
ancestor directories of its candidate within the drop directory, nearest
first and excluding the drop root itself (`coverRoots`; empty for a candidate
directly under the drop root). The ingest handler resolves each root inside the
inbound tree with the existing symlink-refusing resolution; a root that cannot
be resolved is skipped, never fatal to audio ingestion.

After the candidate's own tree, automatic cover detection considers each cover
root in order and, within a root, the conventional cover names in the existing
name-preference order. Only **direct children** of a cover root qualify: a
cover file deeper inside an ancestor directory belongs to a nested collection
or a sibling release and is never considered. Every candidate passes the same
verification as today — re-opened without following symlinks, hard byte bound,
`ffprobe` decode, minimum resolution — and the embedded-picture lane runs
unchanged after the file lanes.

Everything else is unchanged: attachment happens only when the resolved
Release has no current artwork, owner-set artwork is never replaced, the step
remains best-effort and audited (`ingest.cover`), manual ingestion receives no
cover roots, and flat candidates behave exactly as before. The artist-artwork
and legacy-gallery attachments keep their existing source-root scope.

## 5. Rationale

The release-root convention places the artwork beside the disc directories, so
a direct-children search of the candidate's ancestors finds it while remaining
structurally unable to reach a sibling release's cover — the decisive
difference from a full-subtree scan. Passing the roots through the job payload
keeps the decision in the watcher, which alone knows the drop layout, and
leaves the cover module's contract intact for every other caller. Reusing the
existing verification floor, attachment rule and audit path means the fix
adds no new trust boundary: an invalid, tiny or symlinked file at a cover root
is rejected exactly as inside the source tree.

## 6. Binding architectural constraints and invariants

| Constraint ID | Required or prohibited behavior | Verification reference |
|---|---|---|
| ADR-0065-C01 | Cover detection MUST consider a cover root's conventional cover file only among that root's direct children; files deeper inside a cover root MUST NOT be selected through a cover root. | V01 |
| ADR-0065-C02 | Cover roots MUST be resolved inside the inbound root with symlink refusal; an unresolvable root MUST be skipped without failing the ingest job. | V02 |
| ADR-0065-C03 | A cover found through a cover root MUST pass the same verification (no symlinks followed, byte bound, decode, resolution floor) and the same attachment rules (only when the Release has no current artwork; best-effort; audited) as a source-tree cover. | V03 |
| ADR-0065-C04 | Manual ingestion and candidates directly under the drop root MUST behave exactly as before this decision. | V04 |
| ADR-0065-C05 | Only watcher-created ingest jobs MAY carry cover roots; the artist-artwork and legacy-gallery attachments MUST keep their existing source-root scope. | V04 |

## 7. Consequences and trade-offs

### Positive consequences

- Multi-disc releases dropped into the inbound tree receive their release-root
  cover during ingestion; the Admin UI shows real artwork instead of the
  not-found placeholder.
- The fix composes with [ADR-0064](0064-auto-ingest-cleans-up-ingested-release-directories.md):
  artwork is published to storage before the release root is consumed, so the
  cleanup can no longer destroy the only copy of an ingested release's cover.

### Negative consequences and risks

- A conventional cover deeper than a cover root's direct children (for example
  `<release>/Booklet/cover.jpg` with no cover at the release root) is still
  not detected automatically; the operator upload path remains. Consciously
  accepted to keep sibling-release artwork unreachable.
- Two disc jobs of one release share the same cover roots; the first attaches
  and the second observes the existing artwork. The order is nondeterministic
  but the outcome is identical because attachment is identity-based.

### Compatibility and product behavior

- No API contract change (job payloads are internal), no schema change, no UI
  change. Unattended behaviour extends: nested watcher candidates now pick up
  release-root artwork. Releases ingested before this change keep their state;
  their covers can be re-supplied by owner upload or by re-ingesting the
  release.

## 8. Security, privacy and data integrity

Cover roots never leave the inbound root: they are inbound-relative, resolved
with the same symlink-refusing resolver as every other watcher path, and the
drop root is excluded. Direct-children-only selection bounds the search to the
candidate's own release lineage. Candidates keep the cover module's full
verification (O_NOFOLLOW re-open, byte bound, decode, resolution floor), so a
hostile or corrupt image at a cover root cannot become artwork. Owner-set
artwork remains untouchable by automatic paths.

## 9. Performance, memory and operational implications

The added work per nested ingest job is one bounded directory listing per
cover root (at most the scan depth limit) plus the verifications that already
run for source-tree candidates — negligible against discovery and publication.
Observability is unchanged in shape: the `ingest.cover` audit entry and the
`CoverOutcome` already report attachment, absence and failure reasons.

## 10. Implementation, migration and recovery

Implementation lives in the API watcher and ingest path
(`api/src/job_handlers.rs`, `api/src/ingest/pipeline.rs`,
`api/src/ingest/cover.rs`). There is no migration and no configuration; a
pre-change job payload simply carries no `coverRoots` and behaves as before.
Rollback is a revert; no stored state depends on the new field. Recovery for
releases ingested before the change remains the owner artwork upload path.

## 11. Verification and architectural fitness

| Verification ID | Constraint(s) | Test/check or review method | Expected result | Evidence/status |
|---|---|---|---|---|
| V01 | ADR-0065-C01 | Unit test: a cover under a cover root's subdirectory is not selected; a direct-child cover is | Only the direct child is detected | `cover` unit tests |
| V02 | ADR-0065-C02 | Unit test: unresolvable and symlinked cover roots are skipped/refused without failing | Ingest proceeds; root ignored | handler unit tests |
| V03 | ADR-0065-C03 | Disposable-DB watcher scenario: multi-disc drop with a real cover image at the release root | Artwork attached with `origin=file:cover.jpg`; second disc job reports the existing artwork | `tests/ingest.rs` |
| V04 | ADR-0065-C04, C05 | Existing flat-candidate watcher tests unchanged; manual ingest path review | No behaviour change | existing suites |

## 12. Related decisions and references

| Relationship | Reference | Explanation |
|---|---|---|
| Related | [ADR-0004](0004-automatic-ingest.md) | Watcher discovery and candidate granularity that produce nested candidates |
| Related | [ADR-0018](0018-ingestion-pipeline-as-built.md) | As-built pipeline record; cover attachment stays a best-effort post-commit step |
| Related | [ADR-0054](0054-legacy-multi-image-artwork-ingestion.md) | multi-image artwork record (Accepted 2026-12-12); its gallery scope is deliberately not widened here |
| Related | [ADR-0064](0064-auto-ingest-cleans-up-ingested-release-directories.md) | Ancestor cleanup removes the release root after consumption, making ingestion-time cover pickup necessary |
| Related | [ADR-0009](0009-storage-and-ingestion.md) | Source custody and bounded, recoverable filesystem work |

## 13. Decision authority and lifecycle history

| Date | Event | Authority | Reference / explanation |
|---|---|---|---|
| 2026-12-11 | Proposed and Accepted | Project owner | Owner instruction in the 2026-12-11 session: the `cover.jpg` beside a release's disc directories must be picked up during ingestion; the Admin UI showed a not-found placeholder instead. |
| 2026-12-11 | Amended by ADR-0066 | Project owner | Owner instruction in the 2026-12-11 session: numbered band photographs (`Band 01.jpg`) must be picked up as artist images during automatic ingestion. ADR-0065-C05's clause keeping the artist-artwork and legacy-gallery attachments at source-root scope, and the matching sentence of section 4, are replaced by ADR-0066. All other provisions of this record are unaffected and remain in force. |

## 14. As-built reconstruction and outstanding decisions

This is not an as-built reconstruction; it is an ordinary accepted decision
record. One follow-up remains outside this record: Releases already ingested
without artwork (the 2026-12-11 production multi-disc releases) need a
one-time owner artwork upload or re-ingest; the new code does not retrofit
them. No other unresolved decisions.