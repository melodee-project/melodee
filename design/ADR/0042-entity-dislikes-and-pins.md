---
id: ADR-0042
title: "Entity dislikes and listener pins"
status: Accepted
record_kind: decision
scope: cross-component
components:
  - api
  - cli
  - admin-ui
categories:
  - listener-state
  - portability
  - migration
summary: "Adds Artist/Release dislikes and Track/Artist/Release pins to native storage, the API and the portable document, and imports the legacy C# IsHated and UserPins rows."
date_recorded: "2026-12-06"
date_proposed: "2026-12-06"
date_accepted: "2026-12-06"
date_rejected: null
date_superseded: null
decision_authority: "Project owner"
decision_reference: "Owner instruction on 2026-12-06: all exported legacy user data, including dislikes and pins, must import properly into the rewrite."
status_authority: "Project owner"
status_reference: "Owner instruction on 2026-12-06."
supersedes: []
superseded_by: []
amends: []
amended_by: []
refines:
  - ADR-0039
  - ADR-0041
related_adrs:
  - ADR-0011
  - ADR-0039
  - ADR-0041
legacy_ids: []
qualification: "Accepted 2026-12-06. Native storage, API, portable document, exporter and disposable-database tests accompany this record; no production import or release is claimed."
---

# ADR 0042 — Entity dislikes and listener pins

## 1. Context and problem statement

The legacy C# database exports three listener facts that the rewrite did not
carry: `UserSongs.IsHated`, `UserArtists.IsHated`, `UserAlbums.IsHated`, and
`UserPins` rows typed as Artist, Album/Release or Track. The rewrite had Track
dislikes only and no pin concept. ADR-0039 explicitly deferred entity dislikes,
and ADR-0041 left pins unsupported. The owner has now directed that all exported
user data, including dislikes and pins, import properly.

Dropping the rows silently is not acceptable: a dislike affects automatic
playback eligibility for Tracks, and a pin is a distinct listener organization
fact. The decision must add native storage, API read/write, portable import/export
and exporter coverage without confusing a pin with a favorite.

## 2. Requirements and decision drivers

| Requirement or constraint | Source/reference | Impact on this decision |
|---|---|---|
| Import exported dislikes and pins | Owner instruction 2026-12-06 | Native tables, API and portable arrays |
| Track dislike already exists | ADR-0039 / current API | Reuse it; add Artist/Release dislikes |
| Pin is not a favorite | Legacy UserPins semantics | Separate pin tables and endpoints |
| Preserve C# pin sort order | `UserPins.SortOrder` | `sort_order` column and portable `sortOrder` |
| Canonical identity | ADR-0007 | Foreign keys to artist/release/track |
| Account scope | ADR-0011 | Server-injected account only |
| Additive portable document | ADR-0041 | Optional arrays, no schema bump |

## 3. Alternatives considered

| Alternative | Advantages | Disadvantages and risks | Disposition |
|---|---|---|---|
| Map dislikes onto ratings or favorites | No new tables | Destroys semantics; playback exclusion wrong | Rejected |
| Store pins as favorites | Reuses tables | Pin and favorite become indistinguishable | Rejected |
| Generic `entity_state` polymorphic table | Fewer tables | No per-entity foreign keys | Rejected |
| Typed dislike and pin tables | Real integrity, simple queries | Six new tables | Selected |
| Skip pins as cosmetic | Less work | Fails the owner requirement and loses data | Rejected |

## 4. Decision

Add `artist_dislike`, `release_dislike`, `track_pin`, `artist_pin` and
`release_pin` tables. Dislikes are idempotent facts like favorites. Pins retain
the source `sort_order` and are independent of favorites and ratings.

Expose:

1. `PUT/DELETE /api/v1/artists/{artist_id}/dislike` and the Release equivalent.
2. `GET/PUT/DELETE /api/v1/tracks/{track_id}/pin`, `/artists/{artist_id}/pin`
   and `/releases/{release_id}/pin`.
3. `disliked` and `pinned` in the Artist/Release listener-state response, and
   `pinned` in the Track listener-state response.

Extend `melodee-user-state/1` with optional `artistDislikes`, `releaseDislikes`,
`trackPins`, `artistPins` and `releasePins` arrays and plan kinds
`artist_dislike`, `release_dislike`, `track_pin`, `artist_pin` and `release_pin`.
The exporter maps `UserArtists`/`UserAlbums.IsHated` and `UserPins` by
`PinType` (1 Artist, 2 Release/Album, 3 Track), preserving `SortOrder` and
`CreatedAt`.

Track dislikes continue to exclude Tracks from automatic playback. Entity
dislikes are recorded facts; this decision does not claim that they affect
automatic playback selection.

## 5. Rationale

Typed tables keep the same integrity and idempotency as the existing favorite
and rating tables. Keeping pins separate prevents a UI or migration from
silently turning a pin into a heart. Optional portable arrays preserve every
existing document and digest, while `sortOrder` retains the legacy ordering that
the C# UI presented.

## 6. Binding architectural constraints and invariants

| Constraint ID | Required or prohibited behavior | Verification reference |
|---|---|---|
| ADR-0042-C01 | Dislikes and pins MUST reference canonical, non-retired entity ids. | V01 |
| ADR-0042-C02 | A pin MUST remain independent of a favorite and rating. | V02 |
| ADR-0042-C03 | PUT/DELETE MUST be idempotent; duplicate imports MUST NOT add rows. | V03 |
| ADR-0042-C04 | Imported pin sort order MUST be preserved. | V04 |
| ADR-0042-C05 | The portable document MUST remain `melodee-user-state/1` with optional arrays. | V05 |
| ADR-0042-C06 | The exporter MUST map IsHated and UserPins by PinType without inventing targets. | V06 |
| ADR-0042-C07 | Unresolved entity dislikes/pins MUST remain reviewable with entity kind and hints. | V07 |
| ADR-0042-C08 | Entity dislikes MUST NOT be claimed to affect automatic playback. | V08 |

## 7. Consequences and trade-offs

### Positive consequences

- Exported dislikes and pins no longer disappear in the rewrite.
- Pin ordering and timestamps survive migration.
- API clients can read and toggle the facts.

### Negative consequences and risks

- Six new tables and five portable arrays increase the surface.
- C# `PinType` mapping must stay aligned with the legacy vocabulary.
- Entity dislikes are recorded but not yet playback-exclusion inputs.
- Pin updates from a later import keep the first local row (idempotent skip).

### Compatibility and product behavior

Additive. Existing documents parse unchanged; new documents are rejected by
older strict readers only if they contain the new arrays. Track dislike behavior
is unchanged.

## 8. Security, privacy and data integrity

The account is server-injected. Tables use real foreign keys and source/sort
checks. Pins and dislikes are account-scoped and never exposed across accounts.
No binary objects or provider credentials are involved.

## 9. Performance, memory and operational implications

Writes are indexed upserts/deletes. The export adds five indexed queries. Pin
lists use `(account_id, sort_order, pinned_at)` indexes. No new background work
or cache is introduced.

## 10. Implementation, migration and recovery

Migration `0085_entity_dislikes_and_pins.sql` creates the tables and extends the
plan kind constraint. The API adds store functions, handlers and routes; the
portable document/CLI/exporter and plan kinds are extended; the admin UI import
page continues to use the same preview/apply path. Migration is forward-only and
additive.

## 11. Verification and architectural fitness

| Verification ID | Constraint(s) | Test/check or review method | Expected result | Evidence/status |
|---|---|---|---|---|
| V01 | ADR-0042-C01 | API writes through public ids; listener-state reads back | State appears for the entity | Passed — entity integration test |
| V02 | ADR-0042-C02 | Pin an entity without hearting it | `pinned:true`, `favorite:false` | Passed — pin assertions |
| V03 | ADR-0042-C03 | Repeat PUT/DELETE and import | Same final state, one row | Planned — upsert/delete design |
| V04 | ADR-0042-C04 | Import `trackPins[0].sortOrder=2` | Export returns 2 | Passed — portable dislikes/pins test |
| V05 | ADR-0042-C05 | Legacy document without arrays | Parses and digests unchanged | Passed — existing portable tests |
| V06 | ADR-0042-C06 | Re-export production sample | One Release pin from `UserPins` | Passed — exporter sample |
| V07 | ADR-0042-C07 | Unresolved entity dislike | Reviewable unresolved row | Passed — portable test |
| V08 | ADR-0042-C08 | Review of playback selection | Dislikes not used as exclusion | Passed — design review |

## 12. Related decisions and references

| Relationship | Reference | Explanation |
|---|---|---|
| Refines | [ADR-0039](0039-entity-artist-release-listener-state.md) | Extends entity state to dislikes |
| Refines | [ADR-0041](0041-portable-entity-listener-state.md) | Extends portable state to dislikes and pins |
| Related | [ADR-0011](0011-query-and-user-state.md) | Portable canonical listener state |
| Requirement | `api/openapi/v1/openapi.json` | API and portable document schemas |

## 13. Decision authority and lifecycle history

| Date | Event | Authority | Reference / explanation |
|---|---|---|---|
| 2026-12-06 | Proposed | Project owner | Owner instruction that dislikes and pins must import |
| 2026-12-06 | Accepted | Project owner | Same instruction; implementation direction recorded |

## 14. As-built reconstruction and outstanding decisions

This is not an as-built reconstruction. Outstanding: using entity dislikes in
automatic playback selection, a pin-order editor in the Admin UI, and a distinct
pin list endpoint if a client needs one beyond listener-state.
