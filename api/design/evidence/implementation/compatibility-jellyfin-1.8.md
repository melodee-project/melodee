# D2 Jellyfin music adapter evidence (candidate 1.8.0)

**Date:** 2026-11-30 (America/Chicago)
**Scope:** music-only Jellyfin compatibility over the shared canonical services.

## Implemented

* `/System/Info/Public`, `/Users/AuthenticateByName`, `/Users/Me`,
  `/Users/{id}`, `/Users/{id}/Views`.
* `/Items` (library, artist→albums, album→songs, search across artists/albums/songs,
  bounded `limit`/`startIndex`), `/Items/{id}` and `/Items/{id}/Images/Primary`
  (302 to the public artwork variant).
* `/Audio/{id}/stream` and `/Audio/{id}/universal` with canonical byte ranges,
  `206`, strong SHA-256 ETag and no play counting.
* Favorites (`/FavoriteItems`), likes (`/Items/{id}/Rating?likes=`) and
  `/Sessions/Playing[/Stopped]` recording a canonical Jellyfin listening event under
  central qualification.
* Playlists: list, detail, create, delete and add items through the shared
  occurrence-preserving playlist store.
* Auth uses revocable `jellyfin` compatibility credentials (`X-Emby-Token`,
  Bearer or `api_key`); login maps `Pw` to the credential secret and returns the
  same token; interactive session bearers are rejected; revocation is immediate.
* Canonical UUIDs are exposed as 32 lowercase hex characters; durations use Jellyfin
  ticks (100 ns).

## Verified

`tests/api_v1.rs::jellyfin_music_surface_uses_canonical_items_and_revocable_credentials`:

* public server info without auth; credential login success and wrong-password 401;
* `X-Emby-Token` identity; native session bearer refused; playlists require the
  protocol credential;
* one music library view; album listing from the library and from an artist;
  songs from an album; title search; item detail with `RunTimeTicks` and
  `UserData`; missing-artwork `404`;
* ranged stream `206` with 64 bytes;
* favorite add/remove cross-checked through native listener state; like sets
  rating 5;
* stopped-session playback stores exactly one `jellyfin` listening event;
* playlist create/add/detail/delete with canonical item ids.

## Not implemented / qualification

Video, transcoding/remuxing/HLS, subtitles, live TV/DVR, plugins, downloads/sync,
play queues, resume-position persistence, Quick Connect, WebSocket notifications and
user administration are out of scope and return `404`. Named clients (Finamp,
Fintunes, Jellyfin Media Player music mode, …) have not been tested and are not
claimed compatible. Multi-user server administration is intentionally absent.
