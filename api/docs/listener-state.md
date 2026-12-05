# Listener state, genres and autoplay

Favorite, rating, dislike and playback preferences are **separate facts** on the
canonical Track identity. They survive preferred-media replacement, membership
changes, metadata correction and accepted merges.

## Track facts

| Fact | API | Notes |
|---|---|---|
| Favorite | `GET/PUT/DELETE /api/v1/tracks/{id}/favorite` | Idempotent; account-scoped |
| Rating | `PUT` (body `{"rating":1..5}`) / `DELETE /api/v1/tracks/{id}/rating` | Clearing does not affect favorite/dislike |
| Dislike | `PUT` / `DELETE /api/v1/tracks/{id}/dislike` | Excludes the Track from **automatic** selection only |
| Combined view | `GET /api/v1/tracks/{id}/listener-state` | `{favorite, rating, disliked}` |

A rating does not imply a favorite, and a dislike does not erase a rating. Do not
synthesize one fact from another.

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

## Verification

`tests/api_v1.rs::listener_state_keeps_favorite_rating_dislike_and_genre_exclusions_separate`
covers independence, account isolation, the closed registry, exact canonical genre
assignment, autoplay exclusion/short-circuit, and that explicit search/streaming
remain available. MQL can query these facts (`preference.*`, `history.*`,
`genre.name`) — see [MQL](mql.md).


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
