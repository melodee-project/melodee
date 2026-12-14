---
id: ADR-0079
title: "Spoken-word content (audiobooks and radio plays) is excluded from the music catalog"
status: Accepted
record_kind: decision
scope: "component"
components:
  - "api"
categories:
  - "ingestion"
  - "media"
  - "catalog-policy"
summary: "Audiobook and radio-play content never enters the music catalog: the M4B container is no longer accepted, and releases whose titles or genre tags identify spoken word are skipped without a review, leaving the operator's files in place."
date_recorded: "2026-12-13"
date_proposed: "2026-12-13"
date_accepted: "2026-12-13"
date_rejected: null
date_superseded: null
decision_authority: "Project owner"
decision_reference: "Owner instruction in the 2026-12-13 session: 'I dont want audiobook and radio-play in my catalog. I am not sure how to prevent this point forward but I never want audiobook and radio-play type media in my catalog.'"
status_authority: "Project owner"
status_reference: "Owner instruction in the 2026-12-13 session: 'I dont want audiobook and radio-play in my catalog. I am not sure how to prevent this point forward but I never want audiobook and radio-play type media in my catalog.'"
supersedes: []
superseded_by: []
amends:
  - ADR-0077
amended_by:
  - ADR-0084
refines: []
related_adrs:
  - ADR-0007
  - ADR-0076
  - ADR-0077
  - ADR-0078
legacy_ids: []
qualification: "Accepted by the project owner on 2026-12-13. Implemented and verified by unit tests and the 57-test disposable-database ingest suite. Not yet released or deployed. Existing catalog content is not modified by this record."
---

# ADR 0079 — Spoken-word content (audiobooks and radio plays) is excluded from the music catalog

## 1. Context and problem statement

The catalog accumulated audiobook and radio-play material that the owner does not
want in a music library, and the problem was invisible until the duplicate
investigation on 2026-12-13 exposed it:

- 43 releases showed a single canonical Track occupying ten or more positions —
  the signature of serialized spoken content whose chapter files all carry the
  same title. The worst cases: **The Iliad** (327 placements of one Track),
  **The Odyssey** (155), **Band 4 – Der Ruf der Trommel** (94, a German radio
  play), **Wo kein Zeuge ist** (86).
- Six releases carried an explicit `Speech` genre, and a further set of titles
  named the content class directly: `Atomic Habits (Unabridged)`,
  `Fry's English Delight (Abook)`, `A Street Cat Named Bob (Unabridged)`,
  `Paula geht zur Schule`, `Poemas De Amor`.
- [ADR-0077](0077-extended-source-audio-formats.md) had just added `m4b` — the
  audiobook container — to the accepted source set, which made the problem
  actively worse: a `.m4b` drop is material of exactly this class.

The pipeline had no notion of content class. Anything decodable and
metadata-complete became a Track, so a single audiobook could enter the catalog
as one Track repeated hundreds of times.

## 2. Requirements and decision drivers

| Requirement or constraint | Source/reference | Impact on this decision |
|---|---|---|
| The catalog is a music catalog | [ADR-0007](0007-canonical-catalog.md) | Content class is a legitimate admission criterion |
| The owner never wants this class | Owner instruction 2026-12-13 | Exclusion is a permanent policy, not a preference |
| Accepted source formats are a product decision | [ADR-0068](0068-dsf-dsd-source-conversion.md), [ADR-0076](0076-wavpack-source-and-dsd-duration-tolerance.md), [ADR-0077](0077-extended-source-audio-formats.md) | `m4b` must be removed from that set |
| Junk deletion already exists | [ADR-0078](0078-junk-source-deletion-on-ingest.md) | Exclusion must be deliberately *different* from junk: the bytes are valid |
| The operator owns the media files | [ADR-0003](0003-single-repository-consolidation.md) boundaries, storage ownership | Exclusion must not delete files |
| Reviews are for decisions a person can make | ADR-0078 rationale | Exclusion is deterministic; it must not create review noise |

## 3. Alternatives considered

| Alternative | Advantages | Disadvantages and risks | Disposition |
|---|---|---|---|
| Keep accepting and let the owner delete by hand | No code | Keeps happening; a 300-chapter book becomes one Track × 327 | Rejected |
| Duration heuristic (reject tracks longer than N minutes) | Catches single-file books | Destroys legitimate long-form music: `Long Ambients Two` (36 min tracks), `Technobase.Fm Vol. 25`, DJ mixes | Rejected — false positives are unacceptable |
| Delete spoken-word sources like junk | Keeps the drop clean | The owner may want the audiobooks elsewhere; ADR-0078 is about *unusable* bytes | Rejected |
| Exclude by container + explicit markers, skip without review, keep the files | High precision, reversible, no data loss | Misses untagged/spoken content with no marker | **Selected** |
| Same, plus an external metadata lookup to classify | Higher recall | External dependency, privacy, rate limits, silent misclassification | Rejected (see section 14) |

## 4. Decision

1. **The M4B container is not accepted source audio.** `m4b` is removed from the
   shared accepted-extension list. This amends
   [ADR-0077](0077-extended-source-audio-formats.md) provision 1; every other
   extension that record added is unchanged.
2. **Spoken word is excluded by explicit evidence.** A release is excluded when
   any of these is true:
   - the release title or the track title contains a spoken-word marker
     (`unabridged`, `abridged`, `audiobook`, `audio book`, `(abook)`, `hörspiel`,
     `hoerspiel`, `horspiel`, `hörbuch`, `horbuch`, `radio play`, `radio drama`,
     `radio theatre`, `spoken word`, `dramatization`, `dramatisation`), matched
     case-insensitively; or
   - the observed genre tag is a spoken-word genre (`Speech`, `Audiobook`,
     `Audio Book`, `Spoken Word`, `Radio Drama`, `Radio Play`, `Hörspiel`,
     `Hörbuch`, `Hoerspiel`, `Podcast`); or
   - the title uses serialized chapter naming — an optional `CD<n>`/`disc <n>`
     prefix followed by `Kapitel`/`Chapter` and a number (`CD1 - Kapitel 12`,
     `Chapter 4 - The Long Night`). This is anchored deliberately: a bare
     substring match on "chapter" would also swallow music titles that use the
     word, which is why `The Chapter House` stays ingestible.
3. **Excluded content is kept by default; deletion is an installation option.**
   *(Extended by [ADR-0084](0084-inbound-drop-resolution-outcomes.md).)* By default
   an excluded source stays in the drop: no Track, no `media_asset`, no review, and
   an `ingest.spoken_word_skipped` audit row — another Melodee manager may want the
   files retained. An installation that opts in with
   `MELODEE_SPOKEN_WORD_DELETE=true` has the file removed with an
   `ingest.excluded_source_removed` audit row so the directory can drain. Either
   way the track is reported as `Rejected` with `ReasonCode::ContentExcluded`.
4. **Duration is never a signal.** Long-form music is not excluded.
5. **No catalog mutation.** This record changes ingestion behaviour only; it does
   not delete or alter existing catalog rows or existing drop directories.

Out of scope: removing content already ingested, classifying untagged spoken
audio (section 14), and any UI enforcement beyond the existing catalog.

## 5. Rationale

The reliable signals are the ones a publisher or ripper writes down: the audiobook
container and explicit spoken-word words or genres. They are cheap, local,
deterministic, offline and explainable, and the production data shows they are
high precision — `Atomic Habits (Unabridged)` and `Fry's English Delight (Abook)`
are unambiguous, while no music title in the library carries these markers.

Duration looks attractive and is a trap. The releases whose tracks exceed twenty
minutes include genuine music: `Long Ambients Two` (36 tracks averaging 36 minutes)
and `Technobase.Fm Vol. 25` (three 80-minute mixes). A duration rule would reject
music the owner wants, which is a worse failure than admitting an untagged book.

Leaving the files in place separates two questions the earlier junk decision
conflated: *is this usable?* (no — ADR-0078 deletes) versus *does this belong in a
music catalog?* (no — this record skips). The owner still has the audiobook, just
not in Solarium's catalog.

The accepted limitation is recall: a spoken-word release with no marker, no genre
tag and no `.m4b` container (for example an MP3 radio drama named only by series
episode) is still ingested. Improving that requires evidence the pipeline does not
have locally, which is a separate decision.

## 6. Binding architectural constraints and invariants

| Constraint ID | Required or prohibited behavior | Verification reference |
|---|---|---|
| ADR-0079-C01 | `m4b` MUST NOT be an accepted source extension for discovery, the watcher or the janitor. | V01 |
| ADR-0079-C02 | A release with a spoken-word marker in the release title, track title or genre tag MUST NOT create a Track, asset or review. | V02 |
| ADR-0079-C03 | An excluded source MUST NOT be deleted; exclusion is a catalog policy, not a junk judgement. | V02 |
| ADR-0079-C04 | Duration MUST NOT be used to classify content class. | V03 |
| ADR-0079-C05 | Every skip MUST write one `ingest.spoken_word_skipped` audit row and report `content_excluded`. | V02 |
| ADR-0079-C06 | Music titles MUST NOT match the markers, and chapter detection MUST require numbered chapter naming (`Chapter` and `The Chapter House` are titles, not chapters). | V03 |

## 7. Consequences and trade-offs

### Positive consequences

- Audiobooks and radio plays stop entering the catalog.
- A 300-chapter audiobook no longer becomes one Track repeated hundreds of times.
- Long-form music (ambient, DJ mixes) remains ingestible.
- The owner keeps the files for other applications.

### Negative consequences and risks

- **Untagged spoken content is still admitted** if it carries no marker, no genre
  tag and no `.m4b` container. The production example is a radio drama named only
  by series episode (`08 - See des Grauens`).
- Removing `m4b` narrows source coverage; an `.m4b` music release (unusual: M4B is
  an audiobook profile) would no longer be ingestible.
- A music release with an odd title containing a marker word would be skipped; the
  audit row makes the misclassification visible and reversible by renaming.

### Compatibility and product behavior

No API contract, schema or client change. Operator-visible behavior: `.m4b` drops
are ignored as non-candidates, and marked spoken-word releases are skipped with an
audit row instead of being catalogued.

## 8. Security, privacy and data integrity

No trust-boundary change and nothing is deleted, so this record reduces risk
relative to ADR-0078. Marker matching runs on already-bounded tag text and titles
(200-character genre bound, validated display text), so it adds no new input
surface. Nothing is sent anywhere: classification is entirely local.

## 9. Performance, memory and operational implications

One case-insensitive substring scan over a handful of strings per track — below
measurement noise. Excluding content early avoids the most expensive work of all:
decoding and re-encoding hundreds of chapters per audiobook.

## 10. Implementation, migration and recovery

- `api/src/ingest/source.rs`: `m4b` removed from `AUDIO_EXTENSIONS`, which the
  watcher, discovery and janitor share.
- `api/src/ingest/pipeline.rs`: `SPOKEN_WORD_MARKERS`, `SPOKEN_WORD_GENRES`,
  `text_is_spoken_word`, `genre_is_spoken_word`, `text_is_chapter_naming`,
  `is_spoken_word_media`; the check runs immediately after verified facts are
  known and before admission.
- `melodee-domain` `ReasonCode::ContentExcluded` (`content_excluded`) for reports.
- No migration. Existing rows are untouched; recovery for a false positive is
  renaming the source (or removing the marker), not editing the database.

## 11. Verification and architectural fitness

| Verification ID | Constraint(s) | Test/check or review method | Expected result | Evidence/status |
|---|---|---|---|---|
| V01 | C01 | `ingest::janitor::tests::new_source_extensions_are_classified_as_release_audio_and_vob_is_video` | `.m4b` classifies as `Unknown`; every other ADR-0077 extension stays audio | Passed |
| V02 | C02, C03, C05 | `api/tests/ingest.rs::spoken_word_releases_are_skipped_without_catalog_rows_or_reviews` | no Release, no asset, no review, exactly one audit row, source file still present | Passed |
| V03 | C04, C06 | `pipeline::quality_comparison_tests::spoken_word_content_is_excluded_but_music_is_not` | markers match audiobook/radio-play titles incl. German forms; numbered chapter naming matches; bare `Chapter`/`The Chapter House` do not; no music title matches; genres classified correctly | Passed |
| V04 | C01 | `job_handlers::tests::audio_count_mirrors_pipeline_discovery_rules` | `.m4b` is not counted as release audio | Passed |
| V05 | all | `make -C api test-ingest` (57 tests) and `cargo test --lib` (265 tests) | suites pass | Passed |

## 12. Related decisions and references

| Relationship | Reference | Explanation |
|---|---|---|
| Amends | [ADR-0077](0077-extended-source-audio-formats.md) | Removes `m4b` from the accepted source set; all other extensions and rules unchanged |
| Related | [ADR-0078](0078-junk-source-deletion-on-ingest.md) | Junk is deleted; excluded content is skipped and kept — deliberately different outcomes |
| Related | [ADR-0076](0076-wavpack-source-and-dsd-duration-tolerance.md) | Source-format acceptance family this record amends |
| Related | [ADR-0007](0007-canonical-catalog.md) | The catalog is the music catalog this policy protects |
| Requirement | [docs/operations.md](../../docs/operations.md) | Operator documentation names the exclusion |
| Evidence | `design/evidence/2026-12-13-junk-source-deletion.md` | The duplicate/spoken-word investigation behind this decision |

## 13. Decision authority and lifecycle history

| Date | Event | Authority | Reference / explanation |
|---|---|---|---|
| 2026-12-13 | Proposed | Release session (agent-authored) | Drafted from the duplicate-placement investigation |
| 2026-12-13 | Accepted | Project owner | "I dont want audiobook and radio-play in my catalog… I never want audiobook and radio-play type media in my catalog." |

## 14. As-built reconstruction and outstanding decisions

Not an as-built reconstruction.

Open follow-ups, deliberately not decided here:

1. **Existing catalog content.** 43 releases show the chapter-collapse signature,
   and further releases carry spoken-word genre tags or markers. Removing them is
   an owner-approved data operation; this record does not authorize or perform it.
2. **Improving recall.** Untagged spoken audio (a radio drama named only by series
   episode) is still admitted. Options — a duration-plus-chapter-count heuristic
   applied as a *review* signal rather than a rejection, a per-install extra marker
   list, or an external metadata lookup — each need their own decision.
3. **Chapter-collapse detection.** Independently of content class, a directory in
   which many files share one title should not become one Track with many
   memberships; that identity problem is unresolved and affects music compilations
   too (`Buffalo Springfield`, `Master Of Puppets`).
