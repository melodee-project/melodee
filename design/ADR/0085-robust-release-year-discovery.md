---
id: ADR-0085
title: "Robust release-year discovery from sidecars, tags, the directory and its ancestors"
status: Accepted
record_kind: decision
scope: "component"
components:
  - "api"
categories:
  - "ingestion"
  - "metadata"
summary: "Release-year evidence covers the accepted name shapes ([YYYY], (YYYY), trailing brackets, -YYYY, _YYYY, a plausible trailing year) and falls back one or two ancestor directories, always as low-confidence evidence after CUE, NFO and embedded tags."
date_recorded: "2026-12-14"
date_proposed: "2026-12-14"
date_accepted: "2026-12-14"
date_rejected: null
date_superseded: null
decision_authority: "Project owner"
decision_reference: "Owner instruction in the 2026-12-14 session: '4. clearly without a year is a problem as that is a required tag element. I expect there to be more robust year discovery; sidecar files, directory, parent directory, etc.'"
status_authority: "Project owner"
status_reference: "Owner instruction in the 2026-12-14 session: '4. clearly without a year is a problem as that is a required tag element. I expect there to be more robust year discovery; sidecar files, directory, parent directory, etc.'"
supersedes: []
superseded_by: []
amends: []
amended_by: []
refines:
  - ADR-0079
related_adrs:
  - ADR-0061
  - ADR-0079
  - ADR-0084
legacy_ids: []
qualification: "Accepted by the project owner on 2026-12-14. Implemented and unit-verified; end-to-end ingestion verified by the disposable-database suite. Not released."
---

# ADR 0085 — Robust release-year discovery from sidecars, tags, the directory and its ancestors

## 1. Context and problem statement

A release year is a required tag element: without one, ingestion refuses the release
and opens a `source.incomplete` review (2,404 of the 2,984 open reviews on
production were exactly this field).

Those rows all pre-date the first directory-year fallback, which shipped in 1.8.0
(commit `62108aa`, 2026-12-13T05:19Z): every one of the 2,404 was created on or
before 2026-12-12T14:36Z, and none since. The owner nevertheless wants more robust
discovery than a single `[YYYY]` prefix:

> "I expect there to be more robust year discovery; sidecar files, directory,
> parent directory, etc."

The fallback previously accepted only a **leading** `[YYYY]` bracket on the release
root itself. The owner's own directories commonly use other shapes
(`(2024) Title`, `Title (1998)`, `Title - 1990`, `Title_1995`), and in a nested drop
the year may sit in an ancestor directory rather than on the candidate root.

## 2. Requirements and decision drivers

| Requirement or constraint | Source/reference | Impact on this decision |
|---|---|---|
| A year is required; never fabricate one | [ADR-0079](0079-spoken-word-exclusion.md), admission policy | Discovery broadens evidence, not the requirement |
| Existing evidence order is CUE > NFO > tags | `api/src/ingest/source.rs` | Directory/ancestor years stay lowest-confidence, applied with `.or()` |
| Weak evidence must never create a conflict | existing directory-year behaviour | Same rule for every new shape |
| A decorated date is not a year | existing parser contract | `[2023-05-01]` and `(2026.11.13)` remain non-evidence |
| A five-digit id is not a year | owner's `Artist [17422]` convention | Only exact four-digit runs are candidates |
| Never read a year out of the inbound/drop root | inbound boundary (ADR-0047) | Ancestor walk stops at `complete`/`incoming`/`inbound`/`media` |

## 3. Alternatives considered

| Alternative | Advantages | Disadvantages and risks | Disposition |
|---|---|---|---|
| Keep the leading `[YYYY]` only | Narrowest | Misses shapes the owner's library actually uses, and ancestor years | Rejected |
| Use any four-digit number anywhere | Simplest | Matches `2049` in a title, `2023-05-01`, five-digit ids | Rejected |
| Accept bracketed, parenthesised and separator-delimited years, plus a plausible trailing year, then walk two ancestors | Covers the real shapes, stays bounded | A four-digit artist id in an ancestor could still be misread | **Selected** |
| Read the year from an external lookup when local evidence is absent | Highest recall | External dependency, privacy, silent invention | Rejected |

## 4. Decision

1. **Evidence order is unchanged**: CUE `REM DATE`, then NFO, then embedded tags, then
   the directory name, then ancestor directories. Directory and ancestor years are
   applied with `.or()`: they never participate in conflict detection and never
   override stronger evidence.
2. **Accepted name shapes** (in priority order):
   - bracketed or parenthesised `[YYYY]` / `(YYYY)` anywhere in the name (the leading
     `[YYYY] Title` convention stays the canonical form);
   - a year introduced by `-`, `–`, `—` or `_`;
   - the name being exactly a four-digit year;
   - a trailing year after whitespace, restricted to `1900..=2030` so a title such
     as `Blade Runner 2049` is not evidence.
3. **A decorated date is never a year**: a digit group adjacent to `-`, `.` or `/`
   with a digit on the other side (`[2023-05-01]`, `(2026.11.13)`) is rejected.
4. **Ancestor fallback**: when the directory name carries no year, up to two
   ancestor directories are examined; the walk stops at the inbound boundary names
   (`complete`, `incoming`, `inbound`, `media`).
5. **Range check** is unchanged (`1877..=2200`); longer digit runs are never years.

## 5. Rationale

The gap was never a missing rule about years being required — it was that the
evidence surface was a single shape on a single path component, while real folders
use half a dozen shapes and arbitrary nesting. Widening the parser to recognised
shapes and letting it look one or two levels up keeps the requirement intact and
stays entirely local, deterministic and explainable: no lookup, no guess.

The bounds matter as much as the shapes. `Artist [17422]` shows an id in brackets;
a full date `(2026.11.13)` is a date, not a release year; `Blade Runner 2049` is a
title. Each of those is explicitly excluded, and every rejection is covered by a
unit test.

Ancestor walking stops at the drop names so a year-like token in an unrelated
parent directory cannot attach itself to a release.

## 6. Binding architectural constraints and invariants

| Constraint ID | Required or prohibited behavior | Verification reference |
|---|---|---|
| ADR-0085-C01 | Directory and ancestor years MUST remain low-confidence `.or()` evidence and MUST NOT create a `release_year` conflict. | V01 |
| ADR-0085-C02 | The accepted shapes MUST include leading `[YYYY]`, `(YYYY)`, trailing brackets/parentheses, `-`/`–`/`—`/`_` separators, and an all-digit name. | V01 |
| ADR-0085-C03 | A decorated date MUST NOT be accepted as a year. | V01 |
| ADR-0085-C04 | A four-digit run longer than four digits, or outside `1877..=2200`, MUST NOT be accepted; a bare trailing year MUST be restricted to `1900..=2030`. | V01 |
| ADR-0085-C05 | The ancestor walk MUST stop at the inbound boundary names and MUST examine at most two ancestors. | V02 |

## 7. Consequences and trade-offs

### Positive consequences

- Releases whose year lives only in `(YYYY)`, `-YYYY`, `_YYYY` or a parent folder now
  ingest instead of opening a review.
- The evidence chain stays explainable and offline.

### Negative consequences and risks

- A four-digit artist identifier in an ancestor directory could be misread as a
  year. The year is the lowest-confidence evidence and the requirement is that a
  year exists, so the impact is a wrong year on an otherwise ingestible release
  rather than a refusal.
- A release with no local year anywhere still opens a review; the requirement was
  explicitly kept.

### Compatibility and product behavior

No API, schema or contract change. Release metadata improves for previously
refused releases.

## 8. Security, privacy and data integrity

No filesystem access beyond the release root's own path names, no network, no new
storage. The parser only reads directory names already inspected by the walk.

## 9. Performance, memory and operational implications

One bounded name scan per directory, plus at most two ancestor names — negligible
next to probing and decoding the audio files.

## 10. Implementation, migration and recovery

- `api/src/ingest/source.rs`: `parse_year_from_name` (replacing
  `parse_directory_year`) and `ancestor_directory_year`, wired into the release-year
  chain as `.or(directory_year).or(ancestor_year)`.
- No migration. Existing reviews are unaffected; the stale ones are closed by
  ADR-0083.

## 11. Verification and architectural fitness

| Verification ID | Constraint(s) | Test/check or review method | Expected result | Evidence/status |
|---|---|---|---|---|
| V01 | C01–C04 | `ingest::source::tests::year_is_read_from_bracketed_separated_and_parent_directory_shapes` | each shape yields its year; dates, `2049`, `[17422]` and `2023 Title` do not | Passed |
| V02 | C05 | `ingest::source::tests::a_release_year_can_come_from_an_ancestor_directory` | ancestor year read; walk stops at `complete` | Passed |
| V03 | C01 | existing `release_directory_year_prefix_is_a_low_confidence_fallback` and precedence tests | no conflict raised; stronger evidence wins | Passed |
| V04 | all | `cargo test --lib`, `make -C api test-ingest`, `make -C api prechecks` | suites pass | Passed |

## 12. Related decisions and references

| Relationship | Reference | Explanation |
|---|---|---|
| Refines | [ADR-0079](0079-spoken-word-exclusion.md) | Year requirement and evidence context used by that record |
| Related | [ADR-0061](0061-track-edition-suffix-folding.md) | Title normalization that runs on the same directory names |
| Related | [ADR-0084](0084-inbound-drop-resolution-outcomes.md) | The drop-resolution model this serves |
| Evidence | `design/evidence/2026-12-13-junk-source-deletion.md` | Measurement of the source.incomplete queue |

## 13. Decision authority and lifecycle history

| Date | Event | Authority | Reference / explanation |
|---|---|---|---|
| 2026-12-14 | Proposed | Session (agent-authored) | Written from the owner's instruction |
| 2026-12-14 | Accepted | Project owner | "clearly without a year is a problem as that is a required tag element. I expect there to be more robust year discovery; sidecar files, directory, parent directory, etc." |

## 14. As-built reconstruction and outstanding decisions

Not an as-built reconstruction.

Open follow-up: EAC `.log` and other text sidecars are still not parsed for a
year; only CUE and NFO carry sidecar year evidence today.
