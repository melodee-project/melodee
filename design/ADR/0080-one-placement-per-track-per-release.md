---
id: ADR-0080
title: "A Track is placed in a Release at most once"
status: Accepted
record_kind: decision
scope: "component"
components:
  - "api"
categories:
  - "ingestion"
  - "catalog-identity"
  - "duplicate-resolution"
summary: "A canonical Track may have at most one membership in a Release, whatever position a source file declares, so the duplicate workflow runs on every duplicate instead of only on an occupied slot."
date_recorded: "2026-12-13"
date_proposed: "2026-12-13"
date_accepted: "2026-12-13"
date_rejected: null
date_superseded: null
decision_authority: "Project owner"
decision_reference: "Owner instruction in the 2026-12-13 session: 'that is clearly a bug. When ingesting tracks ANY time there is a duplicated detected the duplicate workflow (which is best? which gets deleted?) should happen.'"
status_authority: "Project owner"
status_reference: "Owner instruction in the 2026-12-13 session: 'that is clearly a bug. When ingesting tracks ANY time there is a duplicated detected the duplicate workflow (which is best? which gets deleted?) should happen.'"
supersedes: []
superseded_by: []
amends: []
amended_by: []
refines:
  - ADR-0056
related_adrs:
  - ADR-0052
  - ADR-0056
  - ADR-0058
  - ADR-0059
  - ADR-0061
legacy_ids: []
qualification: "Accepted by the project owner on 2026-12-13. Implemented in both membership write paths and verified by the 58-test disposable-database ingest suite (new invariant test), plus 265 lib and 11 media tests. Not yet released or deployed. Existing duplicate placements are not removed by this record."
---

# ADR 0080 — A Track is placed in a Release at most once

## 1. Context and problem statement

Production carried **4,734 extra membership rows**: the same canonical Track placed
more than once inside a single Release (1,212 releases with exactly two, up to 327
placements for one Track). A second copy was still being created on the day of the
investigation, so this was not a historical artefact.

The duplicate workflow (ADR-0052 review, ADR-0056 identity-first auto-resolution)
was not failing — it was **never engaged**:

```rust
if let Some(occupant) = slot_occupant.filter(|occ| target_track != Some(*occ)) {
    // ADR-0052 / ADR-0056 duplicate handling lives here
}
```

That branch requires the requested `(release, disc, position)` to be **occupied by
a different Track**. The duplicated placements all sat at *different, free*
positions (a soundtrack reprise at 16, 19, 21, 23; a folded edition at 59, 103,
109), so every file found a free slot and took the normal insert path. Identity
matching correctly reused the canonical Track — the *Track* was never duplicated —
but each file added its own placement.

The schema only enforced one membership per `(release, disc, position)`
(`ON CONFLICT … DO NOTHING`), never one per `(release, Track)`.

Consequence: release tracklists were inflated by repeated songs, and the duplicate
decision the operator expects ("which copy is best, which is dropped?") never ran.

## 2. Requirements and decision drivers

| Requirement or constraint | Source/reference | Impact on this decision |
|---|---|---|
| Duplicate handling must run on every duplicate | Owner instruction 2026-12-13 | The trigger cannot be slot occupancy alone |
| The duplicate outcome is a quality decision | [ADR-0056](0056-auto-variant-conflict-resolution.md), [ADR-0059](0059-same-slot-preferred-audio-upgrade.md) | Keep the better audio; the losing file is quarantined |
| Canonical Track identity is title + primary artists | [ADR-0061](0061-track-edition-suffix-folding.md) | Several files may legitimately resolve to one Track |
| Editions fold into one canonical Release | [ADR-0058](0058-release-edition-folding.md) | Folding contributes repeated songs at new positions |
| Placement uniqueness is currently slot-scoped | schema `release_membership` unique index | The gap this record closes |
| Veto on data loss | [ADR-0078](0078-junk-source-deletion-on-ingest.md) separation of "unusable" vs "excluded" | Suppression must not delete audio |

## 3. Alternatives considered

| Alternative | Advantages | Disadvantages and risks | Disposition |
|---|---|---|---|
| Leave it (placement multiples are "valid") | No change | Tracklists inflate; the duplicate decision never runs; owner calls it a bug | Rejected |
| Deduplicate existing rows only | Cleans today's catalog | Recurs on the next soundtrack/discography/folded edition | Rejected as sole fix |
| Make every placement a distinct Track by adding position to identity | No duplicate placements | Two copies of one recording become two Tracks, defeating ADR-0059 quality upgrade and splitting listener state | Rejected |
| **One membership per (Release, Track), enforced in the store** | Duplicates always resolve; identity and quality rules unchanged | A deliberate reprise becomes a single placement | **Selected** |

## 4. Decision

**A canonical Track may have at most one membership in a Release.**

1. Both membership write paths — `commit_track` (normal publication) and
   `ensure_membership` (used by the duplicate workflow's "keep incumbent" branch) —
   MUST refuse to insert a second placement for a Track already placed in that
   Release, and MUST return the existing membership with `added = false`.
2. The check is unconditional: it applies to declared positions, appended
   additions and every other path. Position is not part of the test.
3. The **audio decision is unchanged and runs first**. When a file resolves to a
   Track already placed in the Release, ADR-0056/ADR-0059 still compare quality:
   better audio still replaces the preferred asset, equal or lower quality keeps
   the incumbent and the losing source is quarantined, never deleted.
4. Reporting stays truthful: the duplicate is reported as `Reused`, and
   `memberships_added` is not incremented.
5. No schema change, no API change, no data migration.

Out of scope: removing the placements that already exist (section 14), and
inventing a separate identity for deliberate reprises.

## 5. Rationale

The operator's mental model is simple and it was right: if Melodee already has this
song in this album, it must decide which copy is better rather than storing both
and calling it two tracks. The implementation had the decision logic already
(ADR-0056) — it was simply gated on a signal that duplicate *placements* never
produce. Enforcing the uniqueness where the row is written fixes every caller at
once, including future ones, instead of patching the one branch known today.

The accepted trade-off is deliberate: a soundtrack that reprises a theme in four
places now stores it once. That is the lesser evil against inflating every release
with artefacts from discography drops and folded editions, and it matches the
decision the owner asked for ("which is best, which gets deleted?"). The tracklist
remains reconstructible from the source directory, which is unchanged.

## 6. Binding architectural constraints and invariants

| Constraint ID | Required or prohibited behavior | Verification reference |
|---|---|---|
| ADR-0080-C01 | A Release MUST NOT contain two memberships for the same Track, for any position or path. | V01 |
| ADR-0080-C02 | Both `commit_track` and `ensure_membership` MUST enforce the rule transactionally. | V01 |
| ADR-0080-C03 | The audio quality decision MUST still run before suppression; better audio still becomes preferred. | V02 |
| ADR-0080-C04 | A suppressed placement MUST NOT delete or quarantine the winner's audio, and MUST NOT increment `memberships_added`. | V01 |
| ADR-0080-C05 | Genuinely distinct recordings MUST remain distinct Tracks; the rule MUST NOT merge different titles or credit sets. | V03 |

## 7. Consequences and trade-offs

### Positive consequences

- The duplicate workflow engages whenever a duplicate exists, not just on slot
  collisions.
- Release tracklists stop inflating; track counts become trustworthy.
- No new concepts: the existing ADR-0056 decision produces the outcome.

### Negative consequences and risks

- **Deliberate reprises collapse to one placement.** A soundtrack that reuses a
  cue at four positions stores one membership; the source directory keeps the
  full evidence.
- Existing duplicates remain until cleaned (section 14).
- Two genuinely different performances with the *same* title and credit set are
  still one Track — a limitation of identity, not of this rule.

### Compatibility and product behavior

No API contract, schema, client or migration change. Operator-visible: duplicate
placements stop appearing; a duplicate ingest reports `Reused`.

## 8. Security, privacy and data integrity

Nothing is deleted by this rule. It reduces the write surface (fewer membership
rows) and keeps the transaction boundaries unchanged: the existence check, the
insert and the attempt-fence verification run in the same transaction, so a
superseded attempt cannot append a placement afterwards.

## 9. Performance, memory and operational implications

One indexed lookup per membership write (`release_id, track_id`), inside a
transaction that already performs several. Negligible against decode and
publication, and it *reduces* total work by preventing redundant placements and
their downstream reporting.

## 10. Implementation, migration and recovery

- `api/src/store/ingest.rs`: the uniqueness check is added to `commit_track`
  (before the membership insert) and to `ensure_membership`, both returning the
  existing membership id with `added = false`.
- No migration and no schema change; `(release_id, disc_number, position)`
  uniqueness remains as the slot-level guard.
- Recovery: the audio decision still runs, so a rejected duplicate is quarantined
  under `.quarantine-variant-conflicts` and can be re-ingested after a decision.

## 11. Verification and architectural fitness

| Verification ID | Constraint(s) | Test/check or review method | Expected result | Evidence/status |
|---|---|---|---|---|
| V01 | C01, C02, C04 | `api/tests/ingest.rs::a_track_is_placed_in_a_release_at_most_once` (two files, same title+artists, positions 1 and 2) | one membership, one Track, `memberships_added = 1`, second file reported `Reused` | Passed |
| V02 | C03 | ADR-0056/0059 suites in `cargo test --lib` and `make -C api test-ingest` | quality upgrade and incumbent-retained paths unchanged | Passed |
| V03 | C05 | `same_title_with_a_different_performance_artist_is_a_new_track` and identity suites | distinct credit sets remain distinct Tracks | Passed |
| V04 | all | `make -C api test-ingest` (58 tests), `--lib` (265), `--test media` (11), prechecks | suites pass | Passed |

## 12. Related decisions and references

| Relationship | Reference | Explanation |
|---|---|---|
| Refines | [ADR-0056](0056-auto-variant-conflict-resolution.md) | Extends the duplicate decision's trigger from slot conflicts to any placement duplicate |
| Related | [ADR-0052](0052-membership-variant-conflict-review.md) | Review path for an occupied slot held by a different Track, unchanged |
| Related | [ADR-0059](0059-same-slot-preferred-audio-upgrade.md) | Quality upgrade still selects the better audio |
| Related | [ADR-0058](0058-release-edition-folding.md) | Folding editions is the main producer of repeated songs |
| Requirement | [docs/operations.md](../../docs/operations.md) | Operator documentation states the one-placement rule |
| Evidence | `design/evidence/2026-12-13-junk-source-deletion.md` | Chronology and shape of the duplicate placements |

## 13. Decision authority and lifecycle history

| Date | Event | Authority | Reference / explanation |
|---|---|---|---|
| 2026-12-13 | Proposed | Release session (agent-authored) | Drafted after tracing the trigger condition |
| 2026-12-13 | Accepted | Project owner | "that is clearly a bug. When ingesting tracks ANY time there is a duplicated detected the duplicate workflow… should happen." |

## 14. As-built reconstruction and outstanding decisions

Not an as-built reconstruction.

Open follow-up: **4,734 existing extra placements** remain. The rule now prevents
growth, so a cleanup is stable rather than recurrent. Options, not decided here:
(a) keep the earliest/lowest legitimate position per (release, Track) and remove
the rest, after a fresh backup; (b) leave them and surface them in a report.
Option (a) is destructive for deliberate reprises and therefore needs its own
explicit owner approval.
