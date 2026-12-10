---
id: ADR-0061
title: "Canonical Track title edition-suffix folding"
status: Accepted
record_kind: decision
scope: component
components:
  - api
categories:
  - catalog
  - identity
  - ingestion
summary: "Track identity matches on a conservative edition-stripped canonical title key so remaster/reissue suffixes fold onto the canonical Track instead of being appended as duplicate additions, while performance and arrangement variants stay distinct."
date_recorded: "2026-12-09"
date_proposed: "2026-12-09"
date_accepted: "2026-12-09"
date_rejected: null
date_superseded: null
decision_authority: "owner (Steven)"
decision_reference: "Owner acceptance in the 2026-12-09 project conversation: 'proposals are accepted. proceed.'"
status_authority: "owner (Steven)"
status_reference: "Owner acceptance in the 2026-12-09 project conversation: 'proposals are accepted. proceed.'"
supersedes: []
superseded_by: []
amends: []
amended_by: []
refines:
  - ADR-0007
  - ADR-0056
  - ADR-0058
related_adrs:
  - ADR-0052
legacy_ids: []
qualification: "Accepted by the owner 2026-12-09. Implemented and verified by the API prechecks on 2026-12-09: migration 0095, canonical Track key, folded candidate matching and identity re-check. A populated production-size migration rehearsal and a retroactive Track fold remain open."
---

# ADR 0061 — Canonical Track title edition-suffix folding

## 1. Context and problem statement

Release identity already folds edition suffixes through
`melodee_canonical_release_key` (ADR-0058). Track identity does not. Track
resolution in `api/src/store/catalog.rs` (`track_candidates`) and the
post-publication re-check in `api/src/store/ingest.rs` (`commit_track`) match on
the raw `title_key` derived by `search_key(title)`.

Tags commonly encode the edition in the **Track** title as well as the release
title, for example `"Vienna - 2008 Remaster"`, `"Vienna (Remastered)"` or
`"Vienna [2013 Remastered]"`. Those do not match the canonical `"Vienna"` key,
so ADR-0056 routes the observation as a genuinely different song and appends it
as an `is_addition` duplicate on the same release. The resulting tracklist shows
the same song twice, once canonical and once as an edition-tagged addition.

A naive strip is unsafe: performance and arrangement markers (`Live`,
`Acoustic`, `Remix`, `Demo`, `Part 1`/`Part 2`) denote genuinely different
recordings that ADR-0007 requires to remain distinct. The decision is therefore
about a deliberately narrow vocabulary and protected markers.

## 2. Requirements and decision drivers

| Requirement or constraint | Source/reference | Impact on this decision |
|---|---|---|
| Distinct live/remix/part performances remain distinct Tracks | [ADR-0007](0007-canonical-catalog.md); owner 2026-12-10 direction in [ADR-0058](0058-release-edition-folding.md) | Strip only edition/remaster decoration; publish the protected vocabulary |
| Never duplicate a song inside a release | [ADR-0052](0052-membership-variant-conflict-review.md); [ADR-0056](0056-auto-variant-conflict-resolution.md) | Edition-tagged duplicates must fold instead of appending |
| Canonical identity is title + exact primary-Artist set | [ADR-0007](0007-canonical-catalog.md); ADR-0018 as built | Featured artists remain excluded |
| No wire exposure of internal identity keys | [ADR-0058](0058-release-edition-folding.md) C04; [ADR-0016](0016-ecosystem-versioning.md) | `canonical_title_key` stays internal |
| Ambiguity stays reviewable | [ADR-0052](0052-membership-variant-conflict-review.md) | Two or more canonical matches still route to review |

## 3. Alternatives considered

| Alternative | Advantages | Disadvantages and risks | Disposition |
|---|---|---|---|
| Status quo: exact `title_key` only | No change; zero false-merge risk from matching | Remaster-tagged tracks keep appending as duplicate additions; the release-level fold and the Track-level identity disagree | Rejected |
| Conservative `melodee_canonical_track_key` generated column with explicit strip/preserve vocabulary | Folds the observed remaster/reissue decoration; protected markers keep performances distinct; mirrors the ADR-0058 generated-column pattern; testable | New generated column and index; matching must prefer an exact key when unambiguous; a missed vocabulary entry still appends | Recommended |
| Fuzzy or Levenshtein title matching | Tolerates arbitrary decoration | Unacceptable false-merge risk (`Part 1` vs `Part 2`, distinct songs with similar titles) | Rejected |

## 4. Decision

Accepted by the owner on 2026-12-09 as proposed:

1. Add an `IMMUTABLE PARALLEL SAFE STRICT` SQL function
   `melodee_canonical_track_key(input text) RETURNS text` and a stored generated
   column `track.canonical_title_key` derived from `title_key`, with a partial
   index for non-retired Tracks.
2. The function strips only trailing parenthesized, bracketed or dash-separated
   **remaster/mastering/reissue** decoration: `remaster`, `remastered`,
   `YYYY remaster(ed)`, `mono/stereo remaster`, `reissue`, `bonus track`,
   `album version`, `LP version`, `original version`, `24-bit`, `hi-res`, `SHM`.
   The exact accepted vocabulary is recorded on acceptance.
3. The function MUST NOT strip markers that denote a different recording:
   `live`, `acoustic`, `unplugged`, `concert`, `tour`, `remix`, `mix`, `dub`,
   `edit`, `radio edit`, `extended`, `demo`, `instrumental`, `karaoke`,
   `a cappella`, `cover`, `reprise`, `part`/`pt`, `medley`, `alternate`,
   `session`, `bbc`, `mtv`.
4. `catalog::track_candidates`, `catalog::digest_owners` compatibility and the
   `commit_track` identity re-check match on `canonical_title_key` plus the exact
   sorted `primary_artist_ids`. An exact `title_key` match is preferred when it
   is unambiguous. Two or more canonical matches still route to
   `ingest.identity_ambiguous`.
5. `canonical_title_key` is internal; it never appears in any `/api/v1` schema.

Out of scope: fuzzy matching, release-level identity changes (ADR-0058),
cross-artist deduplication, and any wire contract change.

## 5. Rationale

Mirroring the accepted ADR-0058 release-key pattern keeps one folding model in
the catalog and makes the derivation a generated, indexable database fact rather
than a Rust-only convention. A closed strip/preserve vocabulary is auditable and
testable, and an explicit protected list prevents the catastrophic false merges
that fuzzy matching would permit. Requiring the exact primary-Artist set and
routing ambiguity to review preserves the ADR-0007 identity boundary.

## 6. Binding architectural constraints and invariants

These constraints are proposed and do not bind until the owner accepts this
record.

| Constraint ID | Required or prohibited behavior | Verification reference |
|---|---|---|
| ADR-0061-C01 | Track canonical matching MUST preserve distinct identities for live, acoustic, remix, demo, instrumental, radio/extended edit and numbered-part variants. | V01, V02 |
| ADR-0061-C02 | `canonical_title_key` MUST remain internal and MUST NOT appear in any `/api/v1` wire schema. | V03 |
| ADR-0061-C03 | Matching MUST still require the exact sorted `primary_artist_ids` set; featured artists remain excluded from identity. | V01 |
| ADR-0061-C04 | Ambiguity (two or more matching canonical Tracks) MUST still route to `ingest.identity_ambiguous` review rather than guessing. | V04 |

## 7. Consequences and trade-offs

### Positive consequences

- Remaster/reissue-tagged copies fold onto the canonical Track instead of
  appending duplicate additions.
- Release-level and Track-level folding use the same model.
- The protected vocabulary prevents performance merges.

### Negative consequences and risks

- A vocabulary miss keeps the duplicate behavior for that suffix; the list is
  deliberately conservative and reviewable.
- Generated-column changes require a careful migration on a populated database.
- A canonical key widening matching scope could surface more ambiguity; the
  explicit review path contains it.

### Compatibility and product behavior

No `/api/v1` change. Catalog identity becomes more coherent for edition-tagged
metadata. Existing Tracks and memberships are not rewritten by the migration;
only future resolution uses the key. Retroactive Track folding, if desired, is a
separate operator operation.

## 8. Security, privacy and data integrity

The change is a deterministic derivation from an already-stored internal key.
It adds no external input, authorization surface or binary storage. The
generated column cannot drift from the function unless the migration is
incomplete; the function is marked immutable so the database enforces a stable
derivation.

## 9. Performance, memory and operational implications

The generated column adds a small text value per Track and a partial index on
non-retired Tracks. Matching adds one indexed predicate. Migration time is
proportional to the Track table and must be measured on a populated disposable
database. No runtime background job is added.

## 10. Implementation, migration and recovery

Implementation requires a forward migration after the current highest migration
(re-verified at implementation time), the function and generated column,
matching changes in `catalog.rs` and `ingest.rs`, and unit/database/ingest
tests. Rollout is gated on owner acceptance and the Track A baseline. Recovery:
the generated column is derived data; the migration is forward-only and can be
superseded by a new migration if the vocabulary must change.

## 11. Verification and architectural fitness

| Verification ID | Constraint(s) | Test/check or review method | Expected result | Evidence/status |
|---|---|---|---|---|
| V01 | ADR-0061-C01, C03 | `api/tests/database.rs::track_canonical_key_folds_editions_and_preserves_performance_markers` | Remaster/bracket/dash forms fold; live/acoustic/demo/remix/instrumental/radio-edit and `Part 1`/`Part 2` stay distinct | Passed 2026-12-09 |
| V02 | ADR-0061-C01 | `api/tests/ingest.rs::adr_0061_remaster_suffix_folds_to_the_canonical_track_and_live_stays_distinct` | Canonical Track reused; no duplicate membership; `(Live)` remains a distinct Track | Passed 2026-12-09 |
| V03 | ADR-0061-C02 | `make contracts-check` | No `canonical_title_key` in any wire schema | Passed 2026-12-09 |
| V04 | ADR-0061-C04 | Pre-existing identity-ambiguity path; canonical matching only widens its candidate set | Two or more matches still route to `ingest.identity_ambiguous` | Not separately exercised; the ambiguity branch is unchanged |

## 12. Related decisions and references

| Relationship | Reference | Explanation |
|---|---|---|
| Refines | [ADR-0007](0007-canonical-catalog.md) | Adds a folding derivation to the canonical Track identity rules without changing the primary-Artist requirement. |
| Refines | [ADR-0056](0056-auto-variant-conflict-resolution.md) | Removes a class of false "genuinely new song" additions from the routing table. |
| Refines | [ADR-0058](0058-release-edition-folding.md) | Applies the accepted release-level folding model at Track scope. |
| Related | [ADR-0052](0052-membership-variant-conflict-review.md) | Ambiguity and slot conflicts still use the review path. |
| Evidence | `api/src/store/catalog.rs` (`track_candidates`), `api/src/store/ingest.rs` (`commit_track`) | Observed raw `title_key` matching (defect F-10). |

## 13. Decision authority and lifecycle history

| Date | Event | Authority | Reference / explanation |
|---|---|---|---|
| 2026-12-09 | Proposed | Coding agent (remediation plan DR-00) | Authored from the 2026-12-09 ingestion duplication detection review |
| 2026-12-09 | Accepted | Owner (Steven) | Owner instruction: 'proposals are accepted. proceed.' |

Accepted by the owner on 2026-12-09. Implementation and verification remain
tracked in section 11.

## 14. As-built reconstruction and outstanding decisions

This is not an as-built reconstruction. The owner accepted it on 2026-12-09 and
implementation landed the same day as migration 0095 plus the folded matching
covered by section 11; the API prechecks passed on a disposable database. A
populated production-size migration rehearsal and a decision on any retroactive
Track fold remain open.
