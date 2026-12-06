# Listener state, genres and autoplay

Favorite, rating, dislike and pin are **separate facts** on canonical Artist,
Release and Track identities. They survive preferred-media replacement,
membership changes, metadata correction and accepted merges.

## Entity facts

| Fact | Track API | Artist/Release API | Notes |
|---|---|---|---|
| Favorite | `GET/PUT/DELETE /api/v1/tracks/{id}/favorite` | `/api/v1/artists/{id}/favorite`, `/api/v1/releases/{id}/favorite` | Idempotent; account-scoped |
| Rating | `PUT` (body `{"rating":1..5}`) / `DELETE /api/v1/tracks/{id}/rating` | the same `rating` route on Artist/Release | Clearing does not affect favorite/dislike |
| Dislike | `PUT` / `DELETE /api/v1/tracks/{id}/dislike` | the same `dislike` route on Artist/Release | Track dislikes exclude the Track from **automatic** selection only |
| Pin | `GET/PUT/DELETE /api/v1/tracks/{id}/pin` | the same `pin` route on Artist/Release | Independent of favorite and rating |
| Combined view | `GET /api/v1/tracks/{id}/listener-state` | `/api/v1/artists/{id}/listener-state`, `/api/v1/releases/{id}/listener-state` | `{favorite, rating, disliked, pinned}` |

A rating does not imply a favorite, and a dislike does not erase a rating. Do not
synthesize one fact from another. A missing rating is returned as JSON `null`,
never as `0`.

## Catalog detail responses

`GET /api/v1/artists/{artist_id}`, `GET /api/v1/releases/{release_id}` and
`GET /api/v1/tracks/{track_id}` include the authenticated caller's state directly:

```json
"listenerState": {
  "favorite": true,
  "rating": 4,
  "disliked": false,
  "pinned": true
}
```

The shape is identical on all three details. State is read once per request from
the same account-scoped tables used by the individual routes; detail responses do
not make per-Track or per-Release state lookups.

All three detail routes are protected native routes. Anonymous requests receive
the existing `401 unauthenticated` envelope and never receive listener state; the
account comes only from the bearer token or session cookie, never from the path,
query or body. The `listenerState` property is additive and optional in the
OpenAPI schema for strict consumers, while the current server always emits it for
an authenticated request.

## Preferences

`GET /api/v1/auth/preferences` returns and `PUT` replaces:

```json
{
  "autoplayEnabled": true,
  "preferLossless": false,
  "scrobbleEnabled": true,
  "excludedGenreIds": ["…genre uuid…"]
}
```

Up to 200 excluded genres. Unknown genre ids are `404`.

## Genres

The registry is closed and versioned (`GET /api/v1/genres`,
`registryVersion: 1`): the 128-entry ID3 baseline (indices 0–127) plus the Melodee
**Christmas** extension (index 128). Ingestion maps observed tag text through
`normalize_key` and 45 controlled aliases (`XMAS`, `hip hop`, `drum and bass`, …).
Unknown text becomes `Other`; it never creates a canonical genre. Editorial
assignment uses `PUT /api/v1/admin/tracks/{id}/genres` with canonical names and is
capability-gated by `admin_catalog`.

The upstream ID3 list/version verification remains a validation item; the
baseline is version-controlled in `migrations/0051` and `src/genres.rs`, and
`tests/database.rs` fails if the two drift.

## Automatic playback versus explicit playback

`GET /api/v1/playback/autoplay?limit=25&seed=…` returns bounded, deterministic
candidates ordered by a seeded hash. It excludes:

* disliked Tracks,
* Tracks carrying an excluded canonical genre,
* Tracks without a playable preferred asset,
* everything when `autoplayEnabled` is false (the response says so explicitly).

Search, Track detail, favorite lists and explicit streaming **never** apply these
filters. An excluded genre must not hide music the listener asks for directly.

## Random eligible Tracks

`GET /api/v1/tracks/random` is the explicit, non-paged counterpart to autoplay.
It returns `{"items": [Track…]}` with up to `limit` distinct Tracks (1–100,
default 50) in uniformly random order. The same eligibility policy applies: a
playable preferred asset, no caller-excluded canonical genre, and no caller
dislike when `excludeDisliked=true` (the default). Optional filters narrow the
eligible set:

| Parameter | Meaning |
|---|---|
| `limit` | 1–100, default 50; the response may contain fewer Tracks |
| `genre` | canonical genre name, exact match (case-insensitive); unknown names are `400 invalid_genre` |
| `fromYear` / `toYear` | inclusive Release original-year range, 1877–2200; `fromYear > toYear` is `400 invalid_year_range` |
| `excludeDisliked` | `true` (default) excludes the caller's disliked Tracks; `false` includes them |

The route requires the same authorization as
`GET /api/v1/playback/autoplay` (`listener.read` for automation credentials;
anonymous requests get `401 unauthenticated`), reports the caller's own
`favorite` flag, and always sets `Cache-Control: no-store`. `{ "items": [] }` is
a valid result when the eligible set is empty. Selection samples a bounded set
of random Track primary-key ids and applies eligibility only to that set rather
than sorting the whole catalog with `ORDER BY random()`.

## Verification

`tests/api_v1.rs::listener_state_keeps_favorite_rating_dislike_and_genre_exclusions_separate`
covers Track independence, account isolation, the closed registry, exact canonical
genre assignment, autoplay exclusion/short-circuit, and that explicit
search/streaming remain available. `tests/api_v1.rs::catalog_details_embed_account_scoped_listener_state` covers all three detail
responses, two-account isolation, the explicit null rating, anonymous `401`
behavior, unknown-id `404`s and the published schema. MQL can query these facts
(`preference.*`, `history.*`, `genre.name`) — see [MQL](mql.md).


## Community rating-sharing consent

`GET /api/v1/listener/community-sharing` returns
`{shareRatingsWithCommunity, revision, updatedAtMillis}` for the authenticated
account. `PUT` accepts the desired Boolean and the expected revision; a first
write uses revision `0`. The resource is current-account only, requires
`listener.read`/`listener.write`, and retains cookie/origin/CSRF requirements.
A repeated equal value at the current revision is a no-op; a stale revision is
`409 revision_conflict`. Consent writes and account status changes increment the
singleton privacy epoch in the same transaction so older community-dependent
evaluations return `409 evaluation_privacy_changed` on their next read.
