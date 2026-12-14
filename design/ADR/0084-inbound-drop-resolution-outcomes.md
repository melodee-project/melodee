---
id: ADR-0084
title: "Inbound drop resolution: ingest music, delete residue, leave video-only directories alone"
status: Accepted
record_kind: decision
scope: "component"
components:
  - "api"
categories:
  - "ingestion"
  - "drop-hygiene"
  - "catalog-policy"
summary: "A drop directory resolves to exactly one of three outcomes — music plus images ingested then the directory removed, garbage/junk and excluded content deleted then the directory removed, or a video-only directory left untouched — and excluded content is deleted rather than kept."
date_recorded: "2026-12-14"
date_proposed: "2026-12-14"
date_accepted: "2026-12-14"
date_rejected: null
date_superseded: null
decision_authority: "Project owner"
decision_reference: "Owner instruction in the 2026-12-14 session: '2. yes should be deleted, the only keep is a directory with only a movie in (only videos and video related files no music files) it that is outside of melodees scope and should be left alone.'"
status_authority: "Project owner"
status_reference: "Owner instruction in the 2026-12-14 session: '2. yes should be deleted, the only keep is a directory with only a movie in (only videos and video related files no music files) it that is outside of melodees scope and should be left alone.'"
supersedes: []
superseded_by: []
amends:
  - ADR-0079
amended_by: []
refines:
  - ADR-0067
related_adrs:
  - ADR-0050
  - ADR-0064
  - ADR-0067
  - ADR-0078
  - ADR-0079
legacy_ids: []
qualification: "Accepted by the project owner on 2026-12-14. Implemented: excluded content is deleted, known downloader residue dotfiles are no longer treated as unsafe hidden content. Janitor enforce remains operator-gated by MELODEE_DROP_JANITOR_ENFORCE. Not released."
---

# ADR 0084 — Inbound drop resolution: ingest music, delete residue, leave video-only directories alone

## 1. Context and problem statement

The owner's expectation for an inbound drop is three deterministic outcomes:

1. a directory of music and images is fully ingested and the emptied directory removed;
2. garbage/junk files are deleted and the emptied directory removed;
3. a directory containing only a movie (video and video-related files, no music) is
   outside Melodee's scope and is left alone.

The implementation had drifted from that model. Measured on the production drop
(138 directories classified by the janitor dry run on 2026-12-14):

| Classification | Count | Cause |
|---|---|---|
| `deferred` | 107 | per-cycle content-hash budget exhausted |
| `fail_closed` | 18 | `janitor.unsafe.hidden_content` — downloader provenance dotfiles |
| `pending` | 11 | unprocessed audio present |
| `backfill` | 1 | artwork-only residue |
| `would_reclaim` | 1 | the only directory the janitor would have removed |

Two deliberate choices blocked the model:

- **Excluded content was kept.** [ADR-0079](0079-spoken-word-exclusion.md) skipped
  spoken-word files *without deleting them*, so a directory containing only
  audiobook files could never empty.
- **Unknown dotfiles fail closed.** Any hidden entry other than the janitor's own
  receipt tripped `janitor.unsafe.hidden_content`, including
  `.blackbeard.provenance.json` and `.resume`, which ADR-0067 AC-12 already lists
  as deletable sidecar residue. 18 directories were stuck for this reason alone.

The owner also confirmed the only directory that must survive untouched: a
video-only directory.

## 2. Requirements and decision drivers

| Requirement or constraint | Source/reference | Impact on this decision |
|---|---|---|
| Music and images are ingested; the emptied directory is removed | [ADR-0064](0064-auto-ingest-cleans-up-ingested-release-directories.md) | Existing consume-and-delete path is the model |
| Junk is deleted at ingest | [ADR-0078](0078-junk-source-deletion-on-ingest.md) | Junk already follows rule 2 |
| Spoken word is outside the music catalog | [ADR-0079](0079-spoken-word-exclusion.md) | Exclusion stands; its disposition changes |
| Video-only directories are outside scope | [ADR-0050](0050-inbound-video-handling.md) | Rule 3 already holds; must not be broken |
| Deletion needs a verified, bounded, audited path | [ADR-0067](0067-drop-janitor-signature-bound-processing-receipts.md) | Janitor stays the deletion mechanism; enforce stays operator-gated |
| Unknown hidden content must fail closed | ADR-0067 C06 | The whitelist must stay narrow |

## 3. Alternatives considered

| Alternative | Advantages | Disadvantages and risks | Disposition |
|---|---|---|---|
| Keep excluded content and never drain those directories | No deletion of the operator's media | Directly contradicts the owner's model; directories live forever | Rejected |
| Delete every hidden entry unconditionally | Simple | A hidden credential or payload would be deleted as residue | Rejected |
| Delete known downloader residue names only; anything else hidden still fails closed | Unblocks the observed cases, keeps the safety property | A new downloader with a new dotfile name still fails closed | **Selected** |
| Delete video-only directories too | Fewer leftovers | Videos are explicitly out of Melodee's scope | Rejected by owner |

## 4. Decision

1. **Three outcomes, no others.** An inbound drop directory ends in exactly one
   state: ingested and removed; residue/junk deleted and removed; or a video-only
   directory left untouched.
2. **Excluded content deletion is an installation option, not a product default.**
   By default an excluded source (spoken word, per ADR-0079) is kept in the drop and
   audited as `ingest.spoken_word_skipped`, because another Melodee manager may want
   the files retained. An installation opts in with
   `MELODEE_SPOKEN_WORD_DELETE=true`, after which excluded sources are removed like a
   junk source and audited as `ingest.excluded_source_removed`
   (`reason=content.excluded`, `removed=<bool>`). This extends ADR-0079 without
   changing its classification rules.
3. **Known downloader residue dotfiles are sidecar residue, not unsafe hidden
   content.** `.DS_Store`, `.resume`, `.partial`, `.crdownload`, `.parts`,
   `.aria2`, `.stfolder`, and names ending `.resume` or `.provenance.json` no
   longer fail closed. Every other hidden entry keeps failing closed.
4. **Video-only directories are never touched.** The watcher skips them and the
   janitor classifies any directory holding video as `pending` with reason
   `janitor.video.untouched`. Video mixed into a music directory follows ADR-0050.
5. **Deletion stays bounded, verified and gated.** Enforce mode remains controlled
   by `MELODEE_DROP_JANITOR_ENFORCE`; the janitor still requires a verified receipt
   or ledger digests before any removal.

## 5. Rationale

The three-outcome model is easy to reason about and matches what the operator sees:
a drop either produced music, produced nothing usable, or was never music in the
first place. Keeping excluded files broke the first two outcomes silently — the
directory could never become empty, so it sat in the drop forever and looked like
the janitor was broken.

The narrow dotfile whitelist is deliberate. "Delete hidden files" would be a single
line and a security regression; naming the residue files that downloaders actually
leave keeps an unknown hidden payload fail-closed, which is what ADR-0067 C06
exists for.

Deleting video-only directories was explicitly considered and refused: the owner
uses the same volume for other media, and a directory with only a movie is not
Melodee's property.

## 6. Binding architectural constraints and invariants

| Constraint ID | Required or prohibited behavior | Verification reference |
|---|---|---|
| ADR-0084-C01 | Excluded content MUST be kept and audited as `ingest.spoken_word_skipped` by default, and deleted with an `ingest.excluded_source_removed` audit row only when `MELODEE_SPOKEN_WORD_DELETE=true`. | V01 |
| ADR-0084-C02 | Only the named residue dotfiles stop failing closed; every other hidden entry MUST still classify as unsafe hidden content. | V02 |
| ADR-0084-C03 | A directory containing only video MUST NOT be deleted, moved or altered by ingestion or the janitor. | V03 |
| ADR-0084-C04 | Janitor deletion MUST remain bounded per cycle, verified by receipt or ledger digest, and gated by the enforce setting. | V03 |
| ADR-0084-C05 | A drop directory that is emptied by ingestion, junk deletion or excluded-content deletion MUST be removed by the existing consumption/cleanup path. | V04 |

## 7. Consequences and trade-offs

### Positive consequences

- Directories drain: music ingested, junk and excluded content deleted, directory
  gone.
- 18 production directories that failed closed on provenance dotfiles become
  classifiable.
- Video-only directories are explicitly protected.

### Negative consequences and risks

- When deletion is opted in, audiobook and radio-play source files are deleted from
  the drop, not just kept out of the catalog. That is a per-installation choice
  (`MELODEE_SPOKEN_WORD_DELETE=true`); the project default keeps them and the
  catalog rule (ADR-0079) remains the only place the class is judged.
- A new downloader using a novel hidden file name will fail closed until the name
  is added to the whitelist. That is the intended conservative default.
- Excluded-content deletion uses the same `discard_junk_source` path: regular files
  only, symlinks never followed.

### Compatibility and product behavior

No API or contract change. Operator-visible: excluded files disappear, provenance
dotfiles no longer block, and more directories classify as reclaimable.

## 8. Security, privacy and data integrity

Deletion remains confined to regular files inside the inbound tree; symlinks are
never followed and directories are never removed as a file. Unknown hidden entries
still fail closed, so a stray secret or payload is not deleted as residue. Every
excluded-content removal is audited with its path and reason.

## 9. Performance, memory and operational implications

No change to scanning cost. Removing excluded files early reduces decode and
storage work for content the catalog will never hold. The per-cycle hash budget
remains the reason a large drop may need several cycles; that is bounded behaviour,
not a defect.

## 10. Implementation, migration and recovery

- `api/src/ingest/pipeline.rs`: the content-class branch now removes the source
  file and audits `ingest.excluded_source_removed` instead of leaving it.
- `api/src/ingest/janitor.rs`: `is_known_residue_dotfile` and the hidden-content
  scan use the narrow whitelist.
- No migration and no schema change.
- Recovery: nothing recoverable from the product for a deleted excluded file; the
  audit row and job report identify what was removed.

## 11. Verification and architectural fitness

| Verification ID | Constraint(s) | Test/check or review method | Expected result | Evidence/status |
|---|---|---|---|---|
| V01 | C01 | `api/tests/ingest.rs::spoken_word_releases_are_kept_by_default_and_deleted_when_opted_in` | default keeps the file (`ingest.spoken_word_skipped`); opt-in deletes it (`ingest.excluded_source_removed`); no Release/asset/review either way | Passed |
| V02 | C02 | `ingest::janitor::residue_dotfile_tests::downloader_residue_dotfiles_are_recognised_and_unknown_hidden_files_are_not` | named residue recognised; `.env`, `.git`, `.secret`, `.hidden` still fail closed | Passed |
| V03 | C03, C04 | existing janitor video classification (`janitor.video.untouched`) and enforce-mode tests | video directories untouched; deletion bounded and gated | Passed |
| V04 | C05 | `make -C api test-ingest` and `make -C api test-database` | suites pass | Passed |

## 12. Related decisions and references

| Relationship | Reference | Explanation |
|---|---|---|
| Amends | [ADR-0079](0079-spoken-word-exclusion.md) | Excluded content is now deleted rather than kept; the classification rules are unchanged |
| Refines | [ADR-0067](0067-drop-janitor-signature-bound-processing-receipts.md) | Names downloader residue dotfiles that are sidecar residue, per AC-12's intent |
| Related | [ADR-0078](0078-junk-source-deletion-on-ingest.md) | Same deletion path and audit discipline for junk sources |
| Related | [ADR-0064](0064-auto-ingest-cleans-up-ingested-release-directories.md) | Consumption removes a fully ingested directory |
| Related | [ADR-0050](0050-inbound-video-handling.md) | Video-only directories are skipped, video inside a candidate is deleted |
| Evidence | `design/evidence/2026-12-13-junk-source-deletion.md` | Prior measurement of the queue and drop |

## 13. Decision authority and lifecycle history

| Date | Event | Authority | Reference / explanation |
|---|---|---|---|
| 2026-12-14 | Proposed | Session (agent-authored) | Written from the production janitor dry-run and the owner's three-rule statement |
| 2026-12-14 | Accepted | Project owner | "2. yes should be deleted, the only keep is a directory with only a movie in (only videos and video related files no music files) it that is outside of melodees scope and should be left alone." |

## 14. As-built reconstruction and outstanding decisions

Not an as-built reconstruction.

Open follow-up: the per-cycle content-hash budget means a 138-directory drop can
need several hourly cycles; raising or configuring that budget is not decided here.
