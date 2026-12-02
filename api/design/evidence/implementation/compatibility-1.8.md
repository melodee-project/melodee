# D1 OpenSubsonic adapter evidence (candidate 1.8.0)

**Date:** 2026-11-30 (America/Chicago)
**Scope:** OpenSubsonic 1.16.1 compatibility over the shared canonical services.

## Implemented

* `/rest/{operation}[.view]` (GET/POST), JSON (`f=json`) and default XML envelopes
  with `status`, `version`, `type`, `serverType`, `serverVersion`, `openSubsonic`.
* Revocable per-device credentials (`0056`, `store::compat`) created through
  `POST /api/v1/auth/compatibility-credentials`, stored only as a SHA-256 digest,
  listed without the secret and revoked immediately; at most 20 active per
  protocol; disabled accounts are blocked.
* Authentication: `apiKey` (advertised `apiKeyAuthentication` v1) and
  `u`+`p` / `p=enc:<hex>`; `t`/`s` returns protocol error 40 with an explanation.
* Operations: ping, license, user, extensions, scan status, now-playing (empty),
  music folders, artists/artist/album, album list (newest/recent/frequent/
  alphabetical by name/artist/random), random songs, search3, genres, songs by
  genre, starred2, star/unstar, setRating, scrobble, ranged stream, cover art
  redirect, and playlist list/get/create/update/delete.
* Bounded pages (500) and playlist entries (500); no unbounded scans.
* Unsupported operations fail explicitly instead of pretending to work.

## Verified

`tests/api_v1.rs::opensubsonic_adapter_uses_canonical_services_and_revocable_credentials`:

* credential creation, inventory without secret, 64-hex one-time secret;
* JSON ping envelope and XML ping envelope with correct content types;
* `p=enc:` authentication and missing-credential/token-auth failures (401, code 40);
* artists/artist/album/search3/albumList2 responses;
* ranged stream `206` with the canonical strong SHA-256 ETag;
* star/starred, `setRating` visible through the native listener-state endpoint;
* scrobble stored as a canonical `opensubsonic` listening event (not counted from a
  stream);
* playlist create/get/update with an intentional repeated Track occurrence, delete;
* cross-account private-playlist isolation (protocol error 70) and immediate
  credential revocation (401).

## Capability matrix and remaining qualification

The supported and deliberately unsupported operations are listed in
`docs/compatibility-opensubsonic.md`. Named clients (DSub, Symfonium, Feishin,
Sonixd, Android Auto) have **not** been tested; no such compatibility is claimed.
Cover art uses a `302` redirect to the public artwork variant, so a client that does
not follow redirects will not see artwork. Transcoding, album/artist stars, play
queue, shares, lyrics/bookmarks/radio/podcasts and Jellyfin remain out of this
packet. Real-device qualification and any client-specific quirks are external.
