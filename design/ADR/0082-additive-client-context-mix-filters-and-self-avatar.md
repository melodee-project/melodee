---
id: ADR-0082
title: "Additive client context, mix filters and self-service avatar in contract 1.10.0"
status: Accepted
record_kind: decision
scope: "cross-component"
components:
  - "api"
  - "cli"
categories:
  - "api-contract"
  - "client-context"
  - "listener-state"
summary: "Contract 1.10.0 adds Track display context, mix filters, a favorite-Releases listing, a self avatar route, deterministic user-state references, artwork fallback and capabilities flags, all additively."
date_recorded: "2026-12-14"
date_proposed: "2026-12-14"
date_accepted: "2026-12-14"
date_rejected: null
date_superseded: null
decision_authority: "Project owner"
decision_reference: "Owner instruction in the 2026-12-14 session: 'yes do that - what a pain in the ass. lets merge it get it working and then see what else we can add to 1.10.0 before we release it'."
status_authority: "Project owner"
status_reference: "Owner instruction in the 2026-12-14 session: 'yes do that - what a pain in the ass. lets merge it get it working and then see what else we can add to 1.10.0 before we release it'."
supersedes: []
superseded_by: []
amends: []
amended_by: []
refines:
  - ADR-0016
related_adrs:
  - ADR-0007
  - ADR-0024
  - ADR-0039
  - ADR-0040
  - ADR-0041
  - ADR-0042
  - ADR-0049
  - ADR-0061
legacy_ids: []
qualification: "Accepted by the project owner on 2026-12-14. Implemented and verified by the api_v1 suite (123 tests, disposable PostgreSQL), 265 lib tests and the CLI contract/catalog tests. Version 1.10.0 is not yet released; nothing is deployed."
---

# ADR 0082 — Additive client context, mix filters and self-service avatar in contract 1.10.0

## 1. Context and problem statement

The released Android client (`melodee-android-app` 2026.12.2) is written against a
server surface that does not exist on the published `1.9.0` contract:

| Client expectation | 1.9.0 contract |
|---|---|
| `GET /api/v1/favorites/releases` | absent |
| `GET /api/v1/profile/avatar` | absent |
| `Track.artistId/artistName/releaseId/releaseTitle/releaseYear` | absent (Track had 4 fields) |
| capabilities `trackContext`, `mixFilters`, `communityRatings`, `favoritesReleases`, `accountAvatar` | absent |

The client enforces this in its own `ContractGuardTest`, so those features are dead
against a 1.9.0 server while degrading safely. The server-side implementation
existed only as an unreviewed branch (`d64a6fb`), built before ADR-0078/0079/0080/
0081, committed under a leaked test identity, with no governing record and no CI run.
This record is the decision that authorizes that surface, on the record, as an
additive MINOR contract.

## 2. Requirements and decision drivers

| Requirement or constraint | Source/reference | Impact on this decision |
|---|---|---|
| Never remove or redefine a published `/api/v1` operation | [ADR-0016](0016-ecosystem-versioning.md), AGENTS.md | Every change is additive |
| Native clients need Track context without extra round trips | owner's Android work | Five nullable fields on Track-bearing responses |
| Community ratings are consent-based and never identify listeners | [ADR-0022](0022-community-rating-membership.md), [ADR-0042](0042-entity-dislikes-and-pins.md) | Aggregation only, opt-in accounts, minimum contributor count |
| The CLI is API-only and pins the contract | [ADR-0024](0024-api-only.md), [ADR-0029](0029-openapi-client.md) | CLI re-pins and the generated catalog must track 289 operations |
| Artwork roles are storage-owned | [ADR-0054](0054-legacy-multi-image-artwork-ingestion.md), [ADR-0049](0049-account-profile-and-avatar.md) | Avatar reuses `OwnerKind::Account` storage; no new store |
| Contract changes are versioned and evidenced | [ADR-0016](0016-ecosystem-versioning.md) | MINOR bump to 1.10.0 with a reviewed diff |

## 3. Alternatives considered

| Alternative | Advantages | Disadvantages and risks | Disposition |
|---|---|---|---|
| Keep the client features unreleased/off | No contract change | The released app loses its screens against the server | Rejected |
| Add endpoints and let clients make extra calls for context | No contract change | N+1 requests per page on mobile networks | Rejected |
| Return Track context inline (nullable) | One bounded query per page | Adds fields to established schemas | **Selected** |
| Expose community ratings as raw values | Simplest | Leaks individual listener state | Rejected (privacy) |
| Serve the avatar from a general artwork route | Reuses one route | Would expose account artwork through an unscoped owner kind | Rejected |

## 4. Decision

Contract `1.10.0`, additive over `1.9.0` (diff: 2 added operations, 5 changed
schemas, 126 administrative operations unchanged, 236 paths / 289 operations):

1. **Track display context.** `Track`, `RecentTrack` and `PlaylistEntry` gain the
   nullable fields `artistId`, `artistName`, `releaseId`, `releaseTitle` and
   `releaseYear`, filled with one bounded query per page across track lists,
   `/tracks/random`, search, favorites, dynamic playlist evaluation, MQL execution,
   recently played and playlist entries. The representative Release is the first
   non-addition membership (an addition is the fallback); the representative
   performing Artist is the `primary_artist` credit by position.
2. **Mix filters.** `GET /api/v1/tracks/random` accepts `favoriteOnly`,
   `minRating`, `ratingSource` (`mine`|`community`),
   `minCommunityRatingCount`, `excludeDislikedReleases` and
   `excludeDislikedArtists`. `minRating` is inclusive. Community aggregation uses
   only active accounts that opted in through `account_playlist_rating_sharing`,
   never returns an identity or an individual value, and enforces the minimum
   contributing count.
3. **Favorite Releases.** `GET /api/v1/favorites/releases` returns the
   authenticated account's favorite Release page in the existing storage order.
4. **Self avatar.** `GET /api/v1/profile/avatar` serves the authenticated account's
   custom avatar (or `404`) from existing `OwnerKind::Account` artwork storage, for
   interactive sessions and device credentials holding `listener.read`, with
   `Cache-Control: private, max-age=60`, a strong `ETag` and `If-None-Match`
   support. `Principal` adds nullable `avatarRevision`.
5. **Portable state references.** `PortableTrackRef` adds nullable `releaseId`,
   `releaseYear` and `artistId` for the favorites, ratings and dislikes sections of
   `/api/v1/user-state/export`.
6. **Artwork fallback.** `GET /api/v1/artworks/track/{id}` serves the
   representative containing Release cover when the Track has no own artwork, and
   the existing placeholder only when no containing Release has artwork.
7. **Capabilities.** `GET /api/v1/capabilities` advertises `trackContext`,
   `mixFilters`, `communityRatings`, `favoritesReleases` and `accountAvatar`.

Out of scope: any removal or redefinition, any new stored media format, any new
service, and any change to authentication semantics.

## 5. Rationale

The client is already released and expects this surface; the choice is between
serving it additively or shipping an app whose screens fail. Every item is a field,
a query parameter, a read-only route or a flag — no operation is removed, no
semantics change, and the diff is machine-verified as additive (`openapi-diff-1.9.0-to-1.10.0.md`).

Two constraints shaped the design. Context is filled server-side with one bounded
query per page because the alternative is a per-row fetch on a mobile connection.
Community ratings are aggregated, never enumerated, because ADR-0022/0042 treat
listener state as consent-based and private; a minimum contributor count prevents
de-anonymisation by subtraction.

The avatar route is deliberately a scoped `profile` route rather than a general
artwork owner kind: account artwork must not become readable through a generic
owner-scoped read.

## 6. Binding architectural constraints and invariants

| Constraint ID | Required or prohibited behavior | Verification reference |
|---|---|---|
| ADR-0082-C01 | The change MUST be additive: no operation removed or redefined, `/api/v1` major unchanged. | V01 |
| ADR-0082-C02 | Track context fields MUST be nullable and filled with a bounded number of queries per page (no per-row query). | V02 |
| ADR-0082-C03 | Community rating aggregation MUST NOT expose an identity or an individual value, MUST include only opted-in active accounts, and MUST enforce the minimum contributor count. | V03 |
| ADR-0082-C04 | `/api/v1/profile/avatar` MUST be authorized for interactive sessions and `listener.read` device credentials, MUST set a private cache policy, MUST support `If-None-Match`, and MUST NOT be reachable through unscoped artwork owner kinds. | V04 |
| ADR-0082-C05 | `minRating` MUST be inclusive; dislike exclusions MUST apply to containing Releases and credited Artists. | V02 |
| ADR-0082-C06 | The CLI and generated artifacts MUST track the pinned contract (289 operations, 126 administrative). | V05 |
| ADR-0082-C07 | No migration, no new service, no new stored media format. | V05 |

## 7. Consequences and trade-offs

### Positive consequences

- The released Android client becomes fully functional.
- Mobile clients get Track context in one round trip.
- Mix filters and the favorites listing are server-side and share listener-state rules.

### Negative consequences and risks

- Five new nullable fields widen several established schemas; clients must tolerate
  nulls (the representative Release or Artist may not resolve).
- Community aggregation costs a join over opt-in accounts; bounded by the minimum
  contributor count and the existing page limits.
- The artwork fallback changes what `/artworks/track/{id}` returns for Tracks with
  no own artwork.

### Compatibility and product behavior

Additive for every existing operation; existing `/api/v1` clients are unaffected.
New behavior is opt-in via query parameters or new routes.

## 8. Security, privacy and data integrity

Anonymous visitor access is unchanged. The avatar route is account-scoped and
private-cached. Community ratings never expose listener identity, and the
contributor floor blocks single-account inference. No new database storage and no
change to authorization semantics beyond the new scoped routes.

## 9. Performance, memory and operational implications

One bounded query per page for context; the filters use existing indexes over
favorite/rating/dislike joins. The avatar route serves existing stored bytes through
the artwork path with no transform. No new background work.

## 10. Implementation, migration and recovery

- Contract artifact reset to `1.10.0` via `openapi-baseline.py --release-baseline`;
  consumers re-vendored, client bindings and the native operation catalog
  regenerated, website reference regenerated.
- No migration; schema unchanged.
- Recovery: the 1.9.0 artifact remains recoverable from Git history at `v1.9.0`.

## 11. Verification and architectural fitness

| Verification ID | Constraint(s) | Test/check or review method | Expected result | Evidence/status |
|---|---|---|---|---|
| V01 | C01 | `openapi-diff-1.9.0-to-1.10.0` review of all 10 functional entries | 2 added operations, 5 schema additions, nothing removed/redefined | Passed (reviewed) |
| V02 | C02, C05 | `api/tests/api_v1.rs` (123-test secured suite) incl. context-on-lists, mix filters, inclusive rating, dislike exclusion | fields present and correct; filters behave | Passed |
| V03 | C03 | api_v1 community-rating cases | aggregates only, opt-in only, minimum count enforced, no identity exposed | Passed |
| V04 | C04 | api_v1 avatar cases (interactive + device credential, ETag/If-None-Match, 404) | private cache, revisions honoured, no unscoped exposure | Passed |
| V05 | C06, C07 | `python3 cli/scripts/do-prechecks.py` (17/17), `make -C api prechecks`, `make contracts-check`, `release-version.py --check` | catalog tracks 289 operations; no drift; no migration | Passed |

## 12. Related decisions and references

| Relationship | Reference | Explanation |
|---|---|---|
| Refines | [ADR-0016](0016-ecosystem-versioning.md) | Applies the additive-MINOR rule to 1.10.0 |
| Related | [ADR-0022](0022-community-rating-membership.md), [ADR-0042](0042-entity-dislikes-and-pins.md) | Consent-based community state and dislikes used by the filters |
| Related | [ADR-0049](0049-account-profile-and-avatar.md) | Account artwork storage the avatar route serves |
| Related | [ADR-0054](0054-legacy-multi-image-artwork-ingestion.md) | Artwork roles the track-artwork fallback reads |
| Related | [ADR-0029](0029-openapi-client.md), [ADR-0031](0031-generated-operation-catalog.md) | CLI pin and generated catalog that must track 289 operations |
| Evidence | `api/design/evidence/implementation/openapi-diff-1.9.0-to-1.10.0.md` | Machine-readable additivity evidence |

## 13. Decision authority and lifecycle history

| Date | Event | Authority | Reference / explanation |
|---|---|---|---|
| 2026-12-14 | Proposed | Release session (agent-authored) | Written while rebasing the unreviewed branch onto `main` |
| 2026-12-14 | Accepted | Project owner | "yes do that … lets merge it get it working and then see what else we can add to 1.10.0 before we release it" |

## 14. As-built reconstruction and outstanding decisions

Not an as-built reconstruction.

Outstanding: 1.10.0 is intentionally **not released**. Further additive work may be
added before the release; that work needs its own record or an amendment here.
