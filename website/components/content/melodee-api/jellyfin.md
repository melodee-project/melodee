---
title: "Jellyfin compatibility adapter (music only)"
sidebar_label: "Jellyfin adapter"
slug: "/melodee-api/jellyfin/"
custom_edit_url: null
---

<div class="component-provenance" data-component="melodee-api" data-source-path="api">
<strong>Imported component documentation.</strong> Source: <a href="https://github.com/melodee-project/melodee/tree/main/api">melodee-project/melodee</a> under <code>api/</code>. No source commit is pinned; the exact imported content is recorded by SHA-256 in the component manifest. Version <code>1.16.0</code>. License MIT. Status: distribution 1.16.0 candidate; container image published to GHCR with a registry-confirmed pinned digest; not independently production-qualified or security-reviewed. This is the component's documentation, not proof of a distribution release or production qualification.
</div>

`melodee-api` exposes a deliberately **music-oriented** Jellyfin surface over the
shared canonical Artist/Release/Track services. It is not a general-purpose video
server: video, transcoding, live TV, sync and plugin endpoints are not implemented
and are not advertised.

## Authentication

Create a revocable per-device credential with an interactive native session:

```http
POST /api/v1/auth/compatibility-credentials
{ "protocol": "jellyfin", "label": "Living-room client" }
```

The one-time 64-hex secret is the Jellyfin access token (PostgreSQL stores only its
SHA-256 digest). Present it as:

* `X-Emby-Token: <secret>`, or
* `Authorization: Bearer <secret>`, or
* `Authorization: MediaBrowser Client="…", Device="…", Token="<secret>", Version="…"`, or
* `Authorization: Emby Token="<secret>"`, or
* `api_key=<secret>` in the query.

The adapter extracts only the `Token` value from the `MediaBrowser`/`Emby`
authorization forms; client/device metadata in that header is ignored and never
persisted. The compatibility surface is mounted at the origin root: there is no
`/jellyfin` or `/emby` path prefix. `GET /Users/Public` returns an empty list
(Melodee never enumerates accounts), so Jellyfin's sign-in screen falls back to
manual credential entry.

`POST /Users/AuthenticateByName` accepts `Username` = the account UUID without
hyphens and `Pw` = the credential secret, returning the same token. An interactive
Melodee session bearer is **not** a protocol credential and is rejected. Revocation
is immediate and disabled accounts are blocked.

## Supported endpoints

| Area | Endpoints |
|---|---|
| System | `GET /System/Info/Public`, `GET /System/Info` (authenticated with a protocol credential) |
| Authentication | `GET /Users/Public` (empty list), `POST /Users/AuthenticateByName`, `GET /Users/Me`, `GET /Users/{id}` |
| Library | `GET /Users/{id}/Views` (one music library), `GET /Items`, `GET /Items/{id}` |
| Artwork | `GET /Items/{id}/Images/Primary` (302 to the public artwork variant, or to the built-in owner placeholder when no artwork exists) |
| Playback | `GET /Audio/{id}/stream`, `GET /Audio/{id}/universal` (HTTP Range, `206`, ETag) |
| Favorites | `POST`/`DELETE /Users/{id}/FavoriteItems/{itemId}` |
| Ratings | `POST /Users/{id}/Items/{itemId}/Rating?likes=true|false` (maps to rating 5 / cleared) |
| Playback reporting | `POST /Sessions/Playing` (presence only), `POST /Sessions/Playing/Stopped` (canonical listening event only with a positive position and a verified positive duration) |
| Playlists | `GET /Playlists`, `GET /Playlists/{id}`, `POST /Playlists`, `DELETE /Playlists/{id}`, `POST /Playlists/{id}/Items?ids=` |

Artwork requests resolve an item id to its canonical owner and redirect to the
current immutable variant; when the owner has no registered image, the redirect
target serves the built-in placeholder. Requested `maxHeight` values map to the
nearest stored derivative (100/250/500), so an unlisted height is not a 404.

`GET /Items` supports `parentId` (library, artist, album), `includeItemTypes`
(`MusicAlbum`, `MusicArtist`, `Audio`), `searchTerm`, `limit` (≤500) and
`startIndex`. Items are `MusicAlbum`, `MusicArtist`, `Audio` and `Playlist`
`BaseItemDto`-shaped objects with `UserData` (favorite, qualified play count,
rating), `RunTimeTicks` (100 ns), image tags and album/artist links.

Canonical UUIDs are exposed as 32 lowercase hex characters (no hyphens), as Jellyfin
clients expect. The music library id is stable. Pagination is bounded and no
endpoint scans the whole catalog without a limit.

## Deliberately unsupported

Video, transcoding/remuxing, HLS, subtitles, live TV, DVR, plugins, scheduled
tasks, user administration, Quick Connect, WebSocket session notifications,
downloads/sync, play queues and resume-position persistence. Requests return `404`
unless a supported route handles them; nothing unsupported is reported as working.

Named clients (Finamp, Fintunes, Jellyfin Media Player music mode, …) have **not**
been tested. Verification is deterministic in-process HTTP fixtures only.

## Cross-protocol guarantees

* Favorites, likes and playback events are the same canonical facts as the native
  API; they are visible at `GET /api/v1/tracks/{id}/listener-state` and in history.
* Streaming serves the same immutable preferred asset with a strong SHA-256 ETag.
* Playlist entries preserve occurrence identity; the same Track may be added twice.
* A stream request or `POST /Sessions/Playing` never counts as a play.
  `/Sessions/Playing` records only operational Now Playing presence and is
  accepted even when the Track has no verified duration. `/Sessions/Playing/Stopped`
  ends that device's presence even when the report does not qualify; it records a
  canonical Jellyfin listening event only when a positive position and a verified
  positive duration are available, and the central policy then decides whether
  the event is a qualified play.
* Presence for an unknown-duration Track is reported for the two-minute grace
  window measured from the last observation rather than being hidden.

## Verification

`tests/api_v1.rs::jellyfin_music_surface_uses_canonical_items_and_revocable_credentials`
covers public server info, login/wrong password, token-header auth, rejection of an
interactive session bearer, views, album/artist/song listing, search, item detail,
missing artwork, ranged streaming, favorites and likes with native cross-checks,
`/Sessions/Playing` presence (no listening event), `/Sessions/Playing/Stopped`
listening-event storage, playlist create/add/detail/delete and cross-protocol
token consistency. `src/compat/jellyfin.rs` unit tests cover Bearer,
`MediaBrowser … Token=` and `Emby Token=` extraction and reject other schemes.
`/Users/Public` and authenticated `/System/Info` are implemented and mounted but
do not yet have a dedicated integration assertion; `/Users/Public` returns an
empty list and `/System/Info` requires a protocol credential and reuses the
bounded server-info projection. Named Jellyfin clients remain untested, and this
is not production or named-client qualification.
