---
id: ADR-0040
title: "Artist and Release listener state in MQL"
status: Accepted
record_kind: decision
scope: component
components:
  - api
categories:
  - query
  - listener-state
  - mql
summary: "Adds Track-scoped MQL fields for the Track's credited Artist and containing Release favorite/rating, with deterministic fallback rules."
date_recorded: "2026-12-05"
date_proposed: "2026-12-05"
date_accepted: "2026-12-05"
date_rejected: null
date_superseded: null
decision_authority: "Project owner"
decision_reference: "Owner goal instruction on 2026-12-05: rated Artists, Releases and Tracks must be queryable through search/MQL."
status_authority: "Project owner"
status_reference: "Owner goal instruction on 2026-12-05."
supersedes: []
superseded_by: []
amends: []
amended_by: []
refines:
  - ADR-0011
related_adrs:
  - ADR-0011
  - ADR-0019
  - ADR-0039
legacy_ids: []
qualification: "Accepted 2026-12-05. Compiler and API tests accompany this record; no release or external client qualification is claimed."
---

# ADR 0040 — Artist and Release listener state in MQL

## 1. Context and problem statement

MQL is the server-owned, typed query language used by Dynamic Playlists and
`/api/v1/mql/execute`. It returns canonical Tracks and exposes Track-scoped
fields such as `preference.favorite`, `preference.rating` and
`preference.disliked`. With entity-level Artist/Release state (ADR-0039), a
listener also needs to ask “which Tracks belong to an Artist or Release I rated
highly?” and “which of my rated Tracks are above 3?” without a new query
language.

The problem is semantic: an MQL row is a Track, while the new facts belong to
Artists and Releases. A Track may have several Releases and several credited
Artists. The decision must define which related entity a Track-scoped field
reads, how missing facts are represented, and what remains out of scope.

## 2. Requirements and decision drivers

| Requirement or constraint | Source/reference | Impact on this decision |
|---|---|---|
| Rated Artists, Releases and Tracks must be queryable | Owner goal instruction, 2026-12-05 | Add related-entity fields; keep Track result rows |
| MQL stays typed, bounded and server-owned | [ADR-0011](0011-query-and-user-state.md), [ADR-0019](0019-mql-engine-as-built.md) | No arbitrary SQL, no client-supplied account |
| Existing `preference.*` fields remain compatible | Current MQL registry and tests | New fields are additive |
| Entity facts are new and nullable | [ADR-0039](0039-entity-artist-release-listener-state.md) | Ratings are nullable; favorites are boolean |
| Deterministic results | MQL execute contract | One fixed related Release/Artist per Track |

## 3. Alternatives considered

| Alternative | Advantages | Disadvantages and risks | Disposition |
|---|---|---|---|
| Add an `entityType` to execution and return Artists/Releases | Direct entity rows | Duplicates the compiler and pagination; breaks the Track-returning contract | Rejected for this increment; REST rating lists cover entity rows |
| Aggregate all credited Artists/Releases | “Any” semantics | Non-deterministic row values, ambiguous null/rating | Rejected |
| Only REST lists, no MQL fields | Small compiler change | Cannot filter Tracks by related entity state; fails the query requirement | Rejected |
| Track-scoped fields with explicit related-entity rules | Additive, deterministic, reuses compiler | Per-row correlated subqueries | Selected |

## 4. Decision

Add four MQL `mql/1` fields:

- `artist.preference.favorite` — boolean; true when the Track's **primary
  credited Artist** is hearted. When the Track has no primary Artist credit, the
  Release main Artist is used.
- `artist.preference.rating` — integer 1–5 or null; the requesting account's
  rating of that same related Artist.
- `release.preference.favorite` — boolean; true when any Release containing the
  Track is hearted.
- `release.preference.rating` — integer 1–5 or null; the requesting account's
  rating of the **lowest-id Release membership** containing the Track.

The fields remain Track-scoped: execution still returns canonical Tracks. The
server injects the account key; the client cannot select another account.
Existing `preference.rating` continues to query the Track's own rating, so
“Tracks rated greater than 3” is `preference.rating > 3`. Entity-row queries are
served by the bounded REST rating lists in ADR-0039. MQL remains read-only.

## 5. Rationale

The Track is the unit that playback, Dynamic Playlists and the existing MQL
engine already operate on. Related-entity fields let a listener combine catalog
and entity preference predicates in one query without introducing a second
result type or a second compiler. The primary-credit fallback matches the
catalog's own Artist-credit model; the lowest-release-id rule gives a stable
value when a Track belongs to several Releases. Null ratings preserve the
distinction between “unrated” and “rated 1”.

The owner selected MQL as the query surface; the field names and related-entity
rules are the implementation decision recorded here.

## 6. Binding architectural constraints and invariants

| Constraint ID | Required or prohibited behavior | Verification reference |
|---|---|---|
| ADR-0040-C01 | The four fields MUST be registered in `mql/1` with typed, documented specs. | V01 |
| ADR-0040-C02 | `artist.preference.*` MUST read the Track's primary credited Artist, falling back to the Release main Artist only when no primary credit exists. | V02 |
| ADR-0040-C03 | `release.preference.*` MUST read a deterministic Release membership (lowest `release.id`) when several contain the Track. | V03 |
| ADR-0040-C04 | MQL execution MUST remain Track-returning and MUST NOT add an entity result type in this decision. | V04 |
| ADR-0040-C05 | Account identity MUST be server-injected; no MQL field may read another account's state. | V05 |
| ADR-0040-C06 | Ratings MUST be nullable; a missing rating MUST NOT be coerced to zero. | V06 |
| ADR-0040-C07 | MQL MUST remain read-only and MUST NOT expose compiled SQL. | V07 |
| ADR-0040-C08 | Existing `preference.*` fields, including `preference.rating > 3`, MUST remain compatible. | V08 |

## 7. Consequences and trade-offs

### Positive consequences

- One query can combine Track, Artist, Release and catalog predicates.
- The Track-returning MQL contract and cursor stay unchanged.
- The fields reuse the same account-scoped state exposed by ADR-0039.

### Negative consequences and risks

- Related-entity fields use correlated subqueries; the query planner cost must be
  watched on large catalogs.
- A Track in several Releases exposes only one deterministic Release rating.
- Entity-row MQL results are not provided; clients use the REST rating lists.
- A Track with no primary credit and no Release membership yields false/null.

### Compatibility and product behavior

Additive. Existing MQL text and Dynamic Playlists are unchanged. The registry
gains four fields and the published `mql/1` registry document grows.

## 8. Security, privacy and data integrity

The compiler binds the internal account key as `$1`; no field accepts an account
argument. State tables are account-scoped and filtered by that key. MQL remains
read-only and the endpoint returns only public Track rows. Null semantics are
explicit and rating values are constrained by the database and the existing
condition type checks.

## 9. Performance, memory and operational implications

The new fields add indexed correlated subqueries to `artist_favorite`,
`artist_rating`, `release_favorite` and `release_rating`. Execution keeps the
existing page bound and timeout. No new cache or durable state is introduced.
Performance is not claimed without measurement; the existing benchmark harness
remains the place to record it.

## 10. Implementation, migration and recovery

The fields are added to `api/src/mql/parser.rs` and compiled in
`api/src/mql/compile.rs`. The database tables are created by migration 0083 in
ADR-0039. No data migration is required for the fields themselves. Recovery is
the normal API deployment rollback; the additivity means older servers ignore
the new state tables but older clients cannot send the new field names.

## 11. Verification and architectural fitness

| Verification ID | Constraint(s) | Test/check or review method | Expected result | Evidence/status |
|---|---|---|---|---|
| V01 | ADR-0040-C01 | `GET /api/v1/mql/fields` and registry unit review | Four new typed fields present | Passed — registry spec and compile test |
| V02 | ADR-0040-C02 | Create a Track with a primary credit and a different release main Artist; rate both | `artist.preference.*` reads the primary credit | Planned — primary-credit path exercised; divergence case remains |
| V03 | ADR-0040-C03 | Track in two Releases with different ratings | Lowest-id Release rating is returned deterministically | Planned — implementation rule under review |
| V04 | ADR-0040-C04 | Execute with the new fields | Response remains Track rows | Passed — integration test |
| V05 | ADR-0040-C05 | Two accounts execute the same query | Each sees only its own state | Planned — account binding follows existing pattern |
| V06 | ADR-0040-C06 | Query an unrated Artist/Release | Field is null, not zero | Planned — explicit SQL null |
| V07 | ADR-0040-C07 | Review and endpoint inspection | No SQL in response | Passed — existing MQL contract tests |
| V08 | ADR-0040-C08 | `preference.rating > 3` test | Existing result unchanged | Passed — compile and integration tests |

## 12. Related decisions and references

| Relationship | Reference | Explanation |
|---|---|---|
| Refines | [ADR-0011](0011-query-and-user-state.md) | Extends the canonical user-state query surface |
| Related | [ADR-0019](0019-mql-engine-as-built.md) | As-built MQL engine and bounds |
| Related | [ADR-0039](0039-entity-artist-release-listener-state.md) | Entity state these fields read |
| Requirement | `design/CSHARP-FEATURE-PARITY-PLAN.md` (`GAP-FAV-001`) | Query requirement for entity ratings |

## 13. Decision authority and lifecycle history

| Date | Event | Authority | Reference / explanation |
|---|---|---|---|
| 2026-12-05 | Proposed | Project owner | Owner goal instruction requiring MQL access to rated entities |
| 2026-12-05 | Accepted | Project owner | Same owner goal instruction; the decision records the field semantics |

## 14. As-built reconstruction and outstanding decisions

This is not an as-built reconstruction. Outstanding: entity-type MQL result
rows (Artists/Releases) if a later requirement needs them, a measured query-plan
review for the correlated fields, and the divergence case where a Track's
primary Artist differs from the Release main Artist.
