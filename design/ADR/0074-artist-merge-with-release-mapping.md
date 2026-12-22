---
id: ADR-0074
title: "Administrative Artist merge with explicit Release mapping"
status: Accepted
record_kind: decision
scope: cross-component
components:
  - api
  - admin-ui
  - cli
categories:
  - catalog
  - admin
  - identity
  - data-retention
summary: "Administrators can merge one Artist into another from the Artist page, map each source Release to a target Release or to a plain Artist move, merge same-title/same-position Tracks by audio quality, transfer credits, aliases, external IDs, artwork, listener state and relationships, and hard-delete the source Artist with a saved mapping report."
date_recorded: "2026-12-12"
date_proposed: "2026-12-12"
date_accepted: "2026-12-12"
date_rejected: null
date_superseded: null
decision_authority: "Project owner"
decision_reference: "Owner answers to the artist-merge design questions in the 2026-12-12 session: explicit Release mapping with title/year suggestions; target Release wins; same-title/same-position Tracks resolved by existing audio quality with the loser merged and retired; different-title position conflicts appended as additions; all credits rewritten; aliases and external IDs moved with target precedence; listener state and relationships transferred with target precedence; source Artist hard-deleted without redirect; one-way audited merge with a saved mapping report; several source Releases may map to one target Release."
status_authority: "Project owner"
status_reference: "Owner answers to the artist-merge design questions in the 2026-12-12 session."
supersedes: []
superseded_by: []
amends: []
amended_by:
  - ADR-0102
refines:
  - ADR-0048
  - ADR-0053
  - ADR-0063
related_adrs:
  - ADR-0007
  - ADR-0016
  - ADR-0039
  - ADR-0059
legacy_ids: []
qualification: "Owner-selected direction recorded 2026-12-12. Implemented with migration 0104, API/CLI/Admin UI surfaces, disposable-database tests and CLI mock tests; no production merge has been performed. The full repository gate passed for the implementing change, but Admin UI Playwright end-to-end coverage remains a local gap, so no real-stack UI evidence is claimed."
---

# ADR 0074 — Administrative Artist merge with explicit Release mapping

## 1. Context and problem statement

The catalog has Track merge, Track split, Artist editing, Artist aliases,
Artist relationships and destructive Artist deletion, but no Artist merge. An
administrator who finds two canonical rows for the same musical identity must
manually re-point every Release main Artist, every Track credit, artwork,
listener state and relationship, then delete the duplicate. The manual path is
slow, can leave mixed references, and offers no record of what was mapped.

The owner requires an Artist page action: **Merge**, a dialog that searches for
the target Artist, shows both Artists' Releases and lets the administrator align
each source Release with a target Release or leave it to move under the target
Artist. The merge must handle the Release contents, not merely change a foreign
key.

## 2. Requirements and decision drivers

| Requirement or constraint | Source/reference | Impact on this decision |
|---|---|---|
| Merge action on the Artist page | Owner direction 2026-12-12 | `POST` preview and merge operations, Admin UI dialog |
| Explicit Release pairing with suggestions | Owner direction 2026-12-12 | Admin maps every pair; suggestions use normalized title + original year; many-to-one allowed |
| Target Release survives; target metadata and artwork win | Owner direction 2026-12-12 | Source Release metadata is absorbed; source artwork becomes additional |
| No duplicate same-title/same-number Tracks | Owner direction 2026-12-12 | Same title + position resolves by existing audio quality; loser is merged into the winner and retired |
| Different-title position conflict | Owner direction 2026-12-12 | Source Track is appended as an addition after the highest position on that disc |
| All source-Artist references move | Owner direction 2026-12-12 | Release and Track credits, aliases, external IDs, artwork, listener state, relationships |
| Target wins conflicts | Owner direction 2026-12-12 | Duplicate credits/aliases/IDs/relationships and listener values keep the target |
| Source Artist hard-deleted, no redirect | Owner direction 2026-12-12 | No `artist_redirect`; old Artist IDs return not found |
| Source Release hard-deleted, no redirect | Owner direction 2026-12-12 | The target Release is the only surviving row |
| One-way, audited, saved mapping report | Owner direction 2026-12-12 | No split/undo; `artist_merge` report with the full mapping |
| Canonical identity and deletion discipline | [ADR-0007](0007-canonical-catalog.md), [ADR-0048](0048-administrative-catalog-deletion.md) | Reuse ordered deletion and Track merge semantics |
| Artist relationships are not identity | [ADR-0063](0063-artist-relationships.md) | Retarget relationships; never infer a merge from them |
| Additive `/api/v1` contract | [ADR-0016](0016-ecosystem-versioning.md) | Additive operations, no redefinition |

## 3. Alternatives considered

| Alternative | Advantages | Disadvantages and risks | Disposition |
|---|---|---|---|
| Keep the manual re-point procedure | No new code | Slow, error-prone, leaves mixed references | Rejected by owner |
| Auto-merge Releases only by title/year | Fewer clicks | Ambiguous editions and false matches; owner requires explicit mapping | Rejected |
| Only change `release.main_artist_id` | Simple | Leaves duplicate Releases, credits and Tracks; not a merge | Rejected |
| Merge Releases and delete all source Tracks | Simple cleanup | Loses Track identities, listener state and shared memberships | Rejected |
| Target wins and source Tracks are appended | No Track identity loss | Duplicates same-title/same-number Tracks, which the owner rejects | Rejected |
| Explicit mapping with quality-aware Track consolidation | Matches owner intent; auditable | Larger transaction and report | Selected |
| Retire source Artist and redirect | Preserves old links | Owner selected hard delete without redirect | Rejected by owner |

## 4. Decision

The owner selected the following behavior:

1. The Artist page exposes **Merge**. The dialog searches existing Artists,
   excludes the source and reserved system Artists, and requires a distinct,
   live target. It shows source and target Releases with track counts and years.
2. Every source Release has an explicit mapping: merge into a chosen target
   Release, or **Move under target Artist** (no release-level merge). Several
   source Releases may map to one target Release. Suggestions pre-select a target
   Release whose canonical title key and original year match; the administrator
   can change or clear any suggestion.
3. For a mapped Release pair, the target Release survives. Target title, year,
   classification, main Artist and primary artwork win. Source primary artwork
   becomes additional; if the target has no primary artwork, one source primary
   is promoted.
4. Source memberships move to the target Release. For a source Track whose disc
   and position are free, the membership keeps its position. If the position is
   occupied by a Track with the same normalized title, the Track with the better
   preferred-audio quality survives: lossless before lossy, then bitrate, sample
   rate and bit depth; a tie keeps the target Track. The losing Track is merged
   into the winner using Track merge semantics (memberships, assets, credits,
   favorites, ratings, history, locks and redirects) and retired; no duplicate
   same-title/same-number Track remains. If the position is occupied by a
   different title, the source Track is appended as an addition after the highest
   position on that disc.
5. A source Release with no mapping is moved under the target Artist by updating
   its main Artist; its Release and Track credits are rewritten like every other
   source-Artist reference.
6. Every source-Artist reference moves to the target: Release main Artist,
   `release_credit`, `track_artist_credit`, aliases, external identifiers,
   artwork, field locks, listener state (favorites, ratings, dislikes, pins),
   Artist relationships, playlist concert Artist and user-state references.
   Target values win where a target row already exists. The source display name is
   added as a listener-searchable `historical` alias. Source primary artwork
   becomes additional unless the target has no primary.
7. Release-level state follows the surviving Release: Release credits, field
   locks, favorites, ratings, dislikes, pins, artwork and public shares are
   retargeted; target values win conflicts.
8. The source Artist and every mapped source Release are hard-deleted with no
   redirect, after their data moves. The reserved system Artists are never
   mergeable. A source or target that is retired or redirected is rejected.
9. The merge is one-way and audited. A persisted `artist_merge` report records
   the source identity snapshot, target identity, actor, reason, every Release
   mapping, Track merges/additions and counts. The Admin UI can show the saved
   report after the merge and from a merge-history view.
10. The operation requires `admin_catalog` and recent interactive
    authentication. Preview is non-mutating. Release lists are bounded; an
    over-limit Artist is rejected with an actionable conflict rather than a
    partial merge.

## 5. Rationale

Explicit mapping is the only safe way to combine Release editions whose titles
are similar but whose contents differ. Keeping the target Release and its
metadata preserves the identity an administrator chose as canonical. Quality-
aware consolidation prevents the duplicate same-title/same-number Tracks the
owner rejected while preserving listener state through the existing Track merge
journal. Moving all remaining references and deleting the source avoids dangling
rows and makes the merge final. A persisted report gives the audit trail the
owner asked for without pretending the operation is reversible.

## 6. Binding architectural constraints and invariants

| Constraint ID | Required or prohibited behavior | Verification reference |
|---|---|---|
| ADR-0074-C01 | A merge MUST reject a source or target that is the reserved system Artist, retired, redirected, or the same Artist | V01 |
| ADR-0074-C02 | Every source Release MUST be mapped exactly once; target Releases MUST belong to the target Artist | V02 |
| ADR-0074-C03 | Target Release metadata/artwork MUST win; source artwork MUST become additional or promote only when the target has no primary | V03 |
| ADR-0074-C04 | Same-title/same-position Tracks MUST NOT both remain; the lower-quality Track MUST be merged and retired | V04 |
| ADR-0074-C05 | A different-title position conflict MUST append the source Track as an addition after the highest position on that disc | V05 |
| ADR-0074-C06 | All source-Artist references MUST be moved or removed before the source Artist is deleted; target rows win conflicts | V06 |
| ADR-0074-C07 | The source Artist and mapped source Releases MUST be hard-deleted with no redirect | V07 |
| ADR-0074-C08 | A persisted merge report MUST record the complete Release mapping and counts | V08 |
| ADR-0074-C09 | The operation MUST require `admin_catalog` and recent interactive authentication | V09 |

## 7. Consequences and trade-offs

### Positive consequences

- One guided operation replaces a long manual re-point procedure.
- Same-title duplicates are consolidated rather than duplicated.
- Release-level and Artist-level state survive the merge.
- The mapping is auditable and visible after the fact.

### Negative consequences and risks

- Old source Artist and source Release IDs return not found; external caches and
  links break.
- The merge is not reversible; only the report remains.
- A mis-mapped Release pair can combine incompatible editions. The dialog must
  make the mapping and its consequences explicit.
- Large Artists require a bounded preview; an over-limit merge is refused.
- Release source observations attached to the deleted source Release are removed
  with it; the target's observations are unchanged.

### Compatibility and product behavior

Additive `/api/v1` operations and Admin UI controls. The existing Track merge,
Artist editing, Artist deletion and Artist relationships remain. The source
Artist disappears from normal lists and ID lookups; no redirect is created.

## 8. Security, privacy and data integrity

The operation is administrative (`admin_catalog`), interactive-only in effect
(recent authentication), and transactional. Every identifier is parsed as its
public type. The report stores public identifiers, display names, mapping and
counts; it stores no binary object, credential, contact address or media bytes.
The source Artist's listener state and relationships are moved, not leaked to a
different account. A failed transaction leaves the catalog unchanged.

## 9. Performance, memory and operational implications

The preview reads both Artists' live Releases with track counts and computes
suggestions in memory. Merge work is bounded by the number of Releases, Tracks,
credits, aliases, identifiers, state rows and relationships of the source Artist.
The report payload is bounded. The operation runs in one transaction; large
Artists may hold locks for the duration. There is no background job for the first
version.

## 10. Implementation, migration and recovery

- Migration 0104 adds `artist_merge` (public id, source snapshot, target reference
  and snapshot, actor, reason, mapping/counts JSONB, merged timestamp).
- `store::artist_merge` implements preview, merge, report list/detail and the
  ordered Release/Track/state transfer inside one transaction, reusing
  `deletion` cleanup and `correction::merge_tracks_in_tx`.
- `http::api::artist_merge` exposes preview, merge and report operations.
- Admin UI adds the Artist **Merge** dialog, target search, Release mapping,
  confirmation and report/history views.
- CLI adds `admin catalog artist-merge-preview`, `admin catalog artist-merge
  --mappings FILE`, `admin catalog artist-merges` and
  `admin catalog artist-merge-show`.
- Recovery is a database restore or a new correction; there is no split.
- The contract, generated consumers, Admin UI, CLI parity, docs, changelog and ADR
  index are updated in the same change.

## 11. Verification and architectural fitness

| Verification ID | Constraint(s) | Test/check or review method | Expected result | Evidence/status |
|---|---|---|---|---|
| V01 | ADR-0074-C01 | `artist_merge_preview_suggests_title_year_and_rejects_invalid_requests` plus `validate_pair` review | 4xx for system/self; retired/redirected rejected by the same guard | Passed for system/self; retired/redirected code-reviewed |
| V02 | ADR-0074-C02 | validation test (empty mapping, self Release); mapping coverage code review | 422/400 with no rows changed | Passed |
| V03 | ADR-0074-C03 | `artist_merge_maps_releases_and_hard_deletes_source_artist` artwork assertions | target primary retained; two source rows become additional | Passed |
| V04 | ADR-0074-C04 | `artist_merge_prefers_the_better_same_title_track` and basic tie test | better source Track survives; loser retired; tie keeps target | Passed |
| V05 | ADR-0074-C05 | `artist_merge_appends_a_different_title_at_the_same_position` | addition at position 2 with `isAddition=true` | Passed |
| V06 | ADR-0074-C06 | `artist_merge_moves_unmapped_release_and_transfers_artist_state` and basic release-state assertions | credits/aliases/IDs/favorites/relationship moved; duplicate relationship deduplicated | Passed |
| V07 | ADR-0074-C07 | basic and unmapped tests | source Artist/Release 404; no redirect created | Passed |
| V08 | ADR-0074-C08 | basic test saved-report detail | mapping and counts persisted and returned | Passed |
| V09 | ADR-0074-C09 | validation test without `admin_catalog`; existing recent-auth route policy | 403 without capability; recent-auth policy covers mutations | Passed for capability; recent-auth by route policy |

## 12. Related decisions and references

| Relationship | Reference | Explanation |
|---|---|---|
| Refines | [ADR-0048](0048-administrative-catalog-deletion.md) | Reuses the ordered deletion semantics for the source Artist and absorbed Releases |
| Refines | [ADR-0053](0053-release-completeness-report.md) | Source observations leave with the deleted source Release; no fabricated target observation |
| Refines | [ADR-0063](0063-artist-relationships.md) | Relationships are retargeted and deduplicated, not treated as merge evidence |
| Related | [ADR-0007](0007-canonical-catalog.md) | Canonical identity and redirect model |
| Related | [ADR-0039](0039-entity-artist-release-listener-state.md) | Artist/Release listener state transfer |
| Related | [ADR-0059](0059-same-slot-preferred-audio-upgrade.md) | Preferred-audio quality comparison used for Track conflicts |
| Related | [ADR-0016](0016-ecosystem-versioning.md) | Additive contract operations |

## 13. Decision authority and lifecycle history

| Date | Event | Authority | Reference / explanation |
|---|---|---|---|
| 2026-12-12 | Proposed | Coding agent | Owner requested Artist merge and asked for design questions first |
| 2026-12-12 | Accepted | Project owner | Owner selected every material option in the artist-merge design questions, including hard deletes, target precedence, quality-aware Track consolidation, addition handling, state transfer and one-way audit |

## 14. As-built reconstruction and outstanding decisions

Not an as-built reconstruction; the owner selected the direction before
implementation. No decision is outstanding. The report remains one-way; a future
reversible Artist merge would require a new decision and journal.
