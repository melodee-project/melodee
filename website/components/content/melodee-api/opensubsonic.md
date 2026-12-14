---
title: "OpenSubsonic compatibility adapter"
sidebar_label: "OpenSubsonic adapter"
slug: "/melodee-api/opensubsonic/"
custom_edit_url: null
---

<div class="component-provenance" data-component="melodee-api" data-source-path="api">
<strong>Imported component documentation.</strong> Source: <a href="https://github.com/melodee-project/melodee/tree/main/api">melodee-project/melodee</a> under <code>api/</code>. No source commit is pinned; the exact imported content is recorded by SHA-256 in the component manifest. Version <code>1.11.1</code>. License MIT. Status: distribution 1.11.1 candidate; container image published to GHCR with a registry-confirmed pinned digest; not independently production-qualified or security-reviewed. This is the component's documentation, not proof of a distribution release or production qualification.
</div>

`melodee-api` exposes a headless OpenSubsonic 1.16.1 surface at `/rest/{operation}`
(`.view` suffix accepted) over the **shared canonical services**. It does not keep a
second catalog, listener store or playlist model: favorites, ratings, playbacks and
playlists are the same facts the native API uses, and streaming is the same ranged
asset response.

## Authentication and credentials

Create a per-device credential with an interactive session:

```http
POST /api/v1/auth/compatibility-credentials
{ "protocol": "subsonic", "label": "Android phone" }
```

The response contains a one-time 64-hex `secret` and the `username` (the account
public id). PostgreSQL stores only a SHA-256 digest. Present either:

* `apiKey=<secret>` (OpenSubsonic extension `apiKeyAuthentication` v1), or
* `u=<username>&p=<secret>` / `p=enc:<hex(secret)>`.

`t`/`s` token authentication is **not supported**: the server stores a digest and
cannot verify `md5(secret+salt)` without the cleartext secret. This is recorded in
the capability matrix rather than emulated insecurely. Wrong, revoked or disabled-
account credentials return protocol error `40`; revocation is immediate
(`DELETE /api/v1/auth/compatibility-credentials/{id}`); at most 20 active
credentials per account/protocol. The secret is never returned again.

## Supported operations

| Area | Operations |
|---|---|
| System | `ping`, `getLicense`, `getUser`, `getOpenSubsonicExtensions`, `getScanStatus`, `getNowPlaying` (the authenticated caller's active account/device sessions) |
| Library | `getMusicFolders`, `getArtists`, `getArtist`, `getAlbum`, `getAlbumList2` (`newest`, `recent`, `frequent`, `alphabeticalByName`, `alphabeticalByArtist`, `random`), `getRandomSongs` |
| Search | `search3` (artists, albums, songs) |
| Genres | `getGenres`, `getSongsByGenre` |
| Playback | `stream` (HTTP Range, `206`, strong SHA-256 ETag), `getCoverArt` (302 to the public artwork variant, or to the built-in owner placeholder when no artwork exists; clients must follow redirects) |
| Listener state | `star`/`unstar` (songs), `setRating` (0 clears), `scrobble`, `getStarred2` (songs) |
| Playlists | `getPlaylists`, `getPlaylist`, `createPlaylist`, `updatePlaylist` (rename, comment, add, remove by index), `deletePlaylist` |

`coverArt` values are requestable catalog owner ids (the Release for an Album or
song, the Artist for an artist) rather than internal artwork row ids. An owner
with no registered image resolves to the built-in placeholder, so a missing cover
never becomes a client-side image failure. Submitted `size` values are mapped to
the nearest stored derivative (100/250/500) before redirecting.

Responses honour `f=json` or default XML (`subsonic-response` envelope with
`status`, `version`, `type`, `serverVersion`, `openSubsonic`). Protocol errors use
HTTP `200` (except authentication, which is `401`) with `status="failed"` and a
numeric `error.code`. Pages are bounded to 500 items; playlist responses to 500
entries.

## Deliberately unsupported

Album/artist stars, `getStarred`/`search2`/`getAlbumList` (v1), `getIndexes`,
`getMusicDirectory`, `getSong`, `download`, artist/album info (`getArtistInfo2`,
`getAlbumInfo2`), similar/top songs, lyrics, bookmarks, play queue, shares,
internet radio, podcasts, jukebox, avatars and on-the-fly transcoding (`maxBitRate`,
`format`, `size` are not applied). Requesting one returns a protocol `0` error with
an explicit message; no unsupported endpoint is advertised as working.

Named third-party clients (DSub, Symfonium, Feishin, Sonixd, …) have **not** been
tested. The adapter is verified by deterministic in-process HTTP fixtures only.

## cross-protocol guarantees

* A `star` is the native favorite; `setRating` updates the native rating and is
  visible at `GET /api/v1/tracks/{id}/listener-state`.
* `scrobble` with `submission=true` (the default) stores a listening event under
  canonical identity with source `opensubsonic` and central qualification; it
  cannot count as a play merely by fetching a stream. `submission=false`
  (`false`, `0` or `no`, compared case-insensitively after trimming) records
  operational now-playing presence only and never creates a listening event.
  When both are present, a query parameter wins over the same form-encoded POST
  field; form parameters are otherwise merged into the query map, so a client
  that sends every operation as a form POST works without a second parsing path.
* An authenticated native `GET /api/v1/tracks/{id}/stream` refreshes the
  account/device's Now Playing presence without creating a play. Presence is
  bounded operational state; `listening_event` remains the authoritative history.
* A Track without a verified duration is still shown as likely playing: its
  presence window is the last observation plus the two-minute grace instead of
  being hidden. A completed scrobble or a stopped Jellyfin session clears that
  device's presence.
* `getNowPlaying` returns the caller's own active sessions only. The
  instance-wide view is the `admin_reports`-gated
  `GET /api/v1/admin/now-playing`; a listener never enumerates another account.
* Playlist entries preserve occurrence identity; the same Track may appear twice.
* Playlist visibility and ownership are enforced by the shared store; another
  account receives protocol error `70`, never the private playlist.
* Streaming serves the same immutable preferred asset with the same SHA-256 ETag.

## Verification

`tests/api_v1.rs::opensubsonic_adapter_uses_canonical_services_and_revocable_credentials`
covers credential creation/inventory/revocation, JSON and XML envelopes,
username/password and `apiKey` auth, missing/token auth failures, artists/album/
search/album-list, ranged streaming with ETag, star/starred, rating cross-protocol
visibility, scrobble storage, playlist create/get/update-with-repeat/delete,
cross-account playlist isolation and immediate revocation.
`src/compat/subsonic.rs::scrobble_falsey_values_select_now_playing` covers the
case-insensitive `false`/`0`/`no` parsing, and the adapter's parameter tests cover
form-encoded POST merging with query precedence.
`tests/api_v1.rs::now_playing_uses_scrobble_presence_for_all_accounts_and_devices`
covers `submission=false` presence, caller-scoped `getNowPlaying`, the
administrative instance-wide view, completed-scrobble cleanup and expiry;
`tests/api_v1.rs::native_stream_records_now_playing_presence_without_a_play_fact`
covers native stream presence with no play fact.
