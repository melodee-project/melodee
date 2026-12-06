---
id: ADR-0039
title: "Entity-level Artist and Release listener state"
status: Accepted
record_kind: decision
scope: cross-component
components:
  - api
  - cli
  - admin-ui
categories:
  - listener-state
  - catalog
  - portability
summary: "Adds account-scoped favorite and 1-5 rating facts on canonical Artists and Releases, with API list and query surfaces, while dislikes stay Track-only."
date_recorded: "2026-12-05"
date_proposed: "2026-12-05"
date_accepted: "2026-12-05"
date_rejected: null
date_superseded: null
decision_authority: "Project owner"
decision_reference: "Owner goal instruction on 2026-12-05: a user must be able to heart and rate Artists and Releases through the API, and list hearted Artists and Tracks."
status_authority: "Project owner"
status_reference: "Owner goal instruction on 2026-12-05."
supersedes: []
superseded_by: []
amends: []
amended_by: []
refines:
  - ADR-0011
related_adrs:
  - ADR-0007
  - ADR-0011
  - ADR-0040
legacy_ids: []
qualification: "Accepted 2026-12-05. Implementation, API contract and disposable-database tests accompany this record; no release, publication, production import or Admin UI screen is authorized or implied."
---

# ADR 0039 — Entity-level Artist and Release listener state

## 1. Context and problem statement

Listener state is currently Track-only. `track_favorite`, `track_rating` and
`track_dislike` attach to canonical Track identities, and the API exposes
`GET/PUT/DELETE /api/v1/tracks/{track_id}/favorite`, `PUT/DELETE
/api/v1/tracks/{track_id}/rating`, `GET /api/v1/favorites` and Track-oriented MQL
`preference.*` fields. The historical C# product also let a listener heart and
rate Albums and Artists, and the parity plan records that gap as `GAP-FAV-001`.

The owner has directed that Users must be able to heart and rate Artists and
Releases through the API and list hearted Artists and Tracks. Without a decision,
a client could only approximate entity state by aggregating Track rows, which
loses the independent fact, cannot represent an unrated-but-hearted Artist, and
makes rating queries ambiguous. The affected boundaries are the API contract,
catalog persistence, the CLI's generated operation surface and the Admin UI's
generated bindings.

## 2. Requirements and decision drivers

| Requirement or constraint | Source/reference | Impact on this decision |
|---|---|---|
| Heart and rate Artist and Release through the API | Owner goal instruction, 2026-12-05 | First-class entity facts, not aggregates |
| List hearted Artists and hearted Tracks | Owner goal instruction, 2026-12-05 | Artist favorites page and the existing Track favorites page |
| Rated entities must be listable and filterable | Owner goal instruction, 2026-12-05 | Bounded rating lists with inclusive min/max filters |
| State follows canonical identity | [ADR-0007](0007-canonical-catalog.md) | References use `artist.id` / `release.id` |
| State is portable and account-scoped | [ADR-0011](0011-query-and-user-state.md) | Account key comes from the session; no cross-account access |
| Favorite and rating are independent facts | Existing Track state semantics | Separate tables; a rating does not imply a favorite |
| No binary objects in the database | [ADR-0008](0008-headless-services-and-storage-boundary.md) | Scalar metadata only |
| Preserve existing Track behavior | Track API and tests | No change to Track routes or semantics |

## 3. Alternatives considered

| Alternative | Advantages | Disadvantages and risks | Disposition |
|---|---|---|---|
| Keep Track-only state and derive entity state | No schema work | Loses independent facts, cannot heart an unrated Artist, ambiguous aggregates | Rejected: does not meet the owner requirement |
| One polymorphic `entity_favorite`/`entity_rating` table with `(kind, id)` | One table pair | Cannot enforce real foreign keys per entity kind; kind/id drift | Rejected: weaker integrity |
| Store entity state as JSON on the account | Flexible | No relational queries, no rating filters, no integrity | Rejected |
| Separate typed tables per entity | Real foreign keys, simple indexes, clear queries | More tables and handlers | Selected |
| Add entity dislikes as well | Symmetry | Not requested; playback exclusion semantics are Track-only | Out of scope; Track dislike is unchanged |

## 4. Decision

Add four account-scoped, canonical-entity tables: `artist_favorite`,
`artist_rating`, `release_favorite` and `release_rating`. Each has a composite
primary key of `(account_id, entity_id)`, a source label, and a timestamp. Ratings
are constrained to 1–5.

Expose:

1. `GET`, `PUT` and `DELETE /api/v1/artists/{artist_id}/favorite`.
2. `PUT` and `DELETE /api/v1/artists/{artist_id}/rating`.
3. `GET`, `PUT` and `DELETE /api/v1/releases/{release_id}/favorite`.
4. `PUT` and `DELETE /api/v1/releases/{release_id}/rating`.
5. `GET /api/v1/favorites/artists` as a bounded public-id-cursor page.
6. `GET /api/v1/ratings/artists`, `/ratings/releases` and `/ratings/tracks` with
   inclusive `minRating`/`maxRating` filters (1–5) and the same bounded cursor.

Track favorites and ratings remain unchanged. Track dislikes remain Track-only.
Entity dislikes are explicitly out of scope. Artist and Release merge transfer
is not implemented in this decision; when an entity merge ships, it must move or
reconcile these facts under the same canonical-identity rules as Track merge.

## 5. Rationale

Typed tables preserve independent facts and let PostgreSQL enforce that a fact
points to a real Artist or Release. The composite primary key makes PUT and
DELETE idempotent without a transaction around a read-then-write. Rating indexes
support the bounded min/max lists and MQL lookups. Keeping Track state separate
avoids changing existing clients while making the new facts explicit rather than
an aggregate that cannot distinguish “no rating” from “no row”.

The owner selected entity-level state directly; the table/handler decomposition
is the implementation choice recorded here.

## 6. Binding architectural constraints and invariants

| Constraint ID | Required or prohibited behavior | Verification reference |
|---|---|---|
| ADR-0039-C01 | Artist and Release favorites/ratings MUST attach to canonical `artist.id`/`release.id`, never to a name or source identifier. | V01 |
| ADR-0039-C02 | Favorite and rating MUST be independent facts per account and entity; setting one MUST NOT create or delete the other. | V02 |
| ADR-0039-C03 | Ratings MUST be constrained to 1–5; invalid input MUST be rejected with a stable `invalid_rating` error. | V03 |
| ADR-0039-C04 | Every read and write MUST bind the authenticated account; no request body or query parameter may select another account. | V04 |
| ADR-0039-C05 | PUT and DELETE MUST be idempotent for the same account and entity. | V05 |
| ADR-0039-C06 | `GET /api/v1/favorites/artists` MUST return only the caller's hearted, non-retired Artists in stable order with a bounded cursor. | V06 |
| ADR-0039-C07 | Rating lists MUST filter inclusively on 1–5, reject `minRating > maxRating`, and return only non-retired entities. | V07 |
| ADR-0039-C08 | Existing Track favorite, rating and dislike behavior and routes MUST remain compatible. | V08 |
| ADR-0039-C09 | Entity favorites/ratings MUST NOT be stored as database binary objects or encoded payloads. | V09 |

## 7. Consequences and trade-offs

### Positive consequences

- Listeners can express Artist and Release preferences directly.
- Rating filters and hearted-Artist lists are simple indexed queries.
- Track state remains untouched, so existing clients and data are compatible.
- The facts are portable in a future document revision without re-deriving them.

### Negative consequences and risks

- Four new tables and their handlers increase the surface.
- State transfer on Artist/Release merge is still required work; until then a
  merge could leave entity facts pointing at a retired identity.
- The portable `melodee-user-state/1` document does not yet carry entity state;
  a legacy C# import of Album/Artist hearts/ratings remains a follow-up.
- Entity dislikes are unavailable by design in this decision.

### Compatibility and product behavior

The change is additive. Existing Track endpoints, pages and MQL `preference.*`
semantics are unchanged. New endpoints appear in the published OpenAPI artifact
and the generated CLI/Admin UI bindings. No stored data is rewritten.

## 8. Security, privacy and data integrity

Every handler derives the account from the authenticated session; the path only
selects the entity. The existing listener/catalog authorization scopes apply:
favorite writes use `catalog.favorite.write`, rating writes and all reads use
`listener.read`/`listener.write`. Database primary keys and rating checks keep
the facts unique and valid. Entity keys are resolved from public ids with
`retired_at IS NULL`, so a retired entity cannot accumulate new state. There are
no secrets, binary payloads or cross-account joins.

## 9. Performance, memory and operational implications

Each write is one indexed upsert or delete. Lists are bounded by the existing
page limits and use `(account_id, favorited_at)` / `(account_id, rating)`
indexes. Rating filters scan at most the caller's rows for the selected range.
No background work, cache or retention change is introduced. No benchmark is
claimed; the existing bounded page contract applies.

## 10. Implementation, migration and recovery

Migration `0083_entity_listener_state.sql` creates the four tables and indexes.
The store adds explicit Artist/Release favorite and rating functions; the query
layer adds the hearted-Artist page and the three rated pages. Migration is
forward-only and additive. Recovery is the normal migration ledger and backup
process; no destructive rewrite is performed. Detailed contract changes are in
`api/openapi/v1/openapi.json`; the CLI and Admin UI consume regenerated copies.

## 11. Verification and architectural fitness

| Verification ID | Constraint(s) | Test/check or review method | Expected result | Evidence/status |
|---|---|---|---|---|
| V01 | ADR-0039-C01 | Integration test writes state through public ids, then reads it back by the same entity | State survives and is absent for another entity | Passed — `artist_and_release_listener_state_is_toggleable_ratable_and_queryable` |
| V02 | ADR-0039-C02 | Set favorite without rating, then rate and clear the rating | Favorite remains set; clearing rating does not clear favorite | Planned — current test exercises both independently |
| V03 | ADR-0039-C03 | PUT rating 0 and 6 | 400 `invalid_rating`; no row stored | Passed — rating 0 case in the integration test |
| V04 | ADR-0039-C04 | Two accounts read the same Artist favorites list | Each sees only its own state | Passed — account isolation assertion |
| V05 | ADR-0039-C05 | Repeat PUT and DELETE | Same final state; no duplicate rows | Planned — store uses upsert/delete |
| V06 | ADR-0039-C06 | Heart an Artist and list favorites | Artist appears once; unhearted entity is absent | Passed — list assertions |
| V07 | ADR-0039-C07 | `minRating`/`maxRating` filters | Inclusive range; invalid range rejected; retired excluded | Passed — min/max assertions; invalid range review |
| V08 | ADR-0039-C08 | Existing Track favorite/rating tests | Unchanged pass | Passed — full `api_v1` suite |
| V09 | ADR-0039-C09 | Migration review and database-rule check | Only scalar types | Passed — database-rule check |

## 12. Related decisions and references

| Relationship | Reference | Explanation |
|---|---|---|
| Refines | [ADR-0011](0011-query-and-user-state.md) | Extends canonical listener state from Tracks to Artists and Releases |
| Related | [ADR-0007](0007-canonical-catalog.md) | Canonical identity the facts reference |
| Related | [ADR-0040](0040-mql-artist-release-listener-state.md) | MQL fields that expose the state for Track queries |
| Related | [ADR-0008](0008-headless-services-and-storage-boundary.md) | No binary objects; PostgreSQL metadata only |
| Requirement | `design/CSHARP-FEATURE-PARITY-PLAN.md` (`GAP-FAV-001`) | Parity gap this decision closes |

## 13. Decision authority and lifecycle history

| Date | Event | Authority | Reference / explanation |
|---|---|---|---|
| 2026-12-05 | Proposed | Project owner | Owner goal instruction requiring Artist/Release heart and rate API operations |
| 2026-12-05 | Accepted | Project owner | Same owner goal instruction; the decision records the implementation direction |

## 14. As-built reconstruction and outstanding decisions

This is not an as-built reconstruction. Outstanding work: Artist/Release merge
state transfer, portable user-state document support for entity facts, and an
Admin UI surface for entity hearts/ratings. The legacy C# Album/Artist state is
reported as unsupported by the current exporter until the portable document
carries entity facts.
