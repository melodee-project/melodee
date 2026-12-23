# OpenAPI contract comparison

From **1.17.0** (`v1.17.0`) to **1.18.0**.

## Result

**63 functional change(s) detected.**

| Item | Previous | New |
|---|---|---|
| Contract version | 1.17.0 | 1.18.0 |
| Artifact SHA-256 | `62b9fa6e141eb48f19d6a8a4fe965560a818d994f2c974c25568057bd1247362` | `46cd07dcd63431fba34b412c2fdc867dfb03f42d928f3538e9607839cb936fe3` |
| Artifact bytes | 1,001,077 | 1,032,807 |
| Paths | 267 | 274 |
| Operations | 328 | 336 |
| Administrative operations | 159 | 165 |
| Functional SHA-256 | `09514509bca977bea777f9d3021537a2c76a6f8e3a23c4d6a860c9ad4d9d3fed` | `4c4cbf2deb7ab69c9a9e6f84cd8875b7b59b545d9f1fc5f698ec2bd3005e01fc` |

## Expected release-metadata changes

- `info.description`
- `info.version`
- `x-melodee-contract-provenance`

## Functional changes

- added operation DELETE /api/v1/playback/presence
- added operation GET /api/v1/admin/logs
- added operation GET /api/v1/admin/musicbrainz/artists
- added operation GET /api/v1/admin/musicbrainz/artists/{artist_mbid}/releases
- added operation GET /api/v1/admin/musicbrainz/status
- added operation POST /api/v1/admin/musicbrainz/sync
- added operation POST /api/v1/admin/releases/{release_id}/musicbrainz
- added operation PUT /api/v1/playback/presence
- changed operation GET /api/v1/admin/accounts
- changed operation GET /api/v1/admin/accounts/invitations
- changed operation GET /api/v1/admin/artist-merges
- changed operation GET /api/v1/admin/artworks
- changed operation GET /api/v1/admin/dynamic-playlists
- changed operation GET /api/v1/admin/merges
- changed operation GET /api/v1/admin/release-merges
- changed operation GET /api/v1/admin/releases/{release_id}/aliases
- changed operation GET /api/v1/admin/reviews
- changed operation GET /api/v1/artists/{artist_id}
- changed operation GET /api/v1/favorites/artists
- changed operation GET /api/v1/favorites/releases
- changed operation GET /api/v1/history
- changed operation GET /api/v1/history/recent
- changed operation GET /api/v1/notifications
- changed operation GET /api/v1/playback/autoplay
- changed operation GET /api/v1/playlist-evaluations/{evaluation_id}
- changed operation GET /api/v1/playlists
- changed operation GET /api/v1/playlists/definitions
- changed operation GET /api/v1/playlists/{playlist_id}
- changed operation GET /api/v1/public/shares/{token}
- changed operation GET /api/v1/ratings/artists
- changed operation GET /api/v1/ratings/releases
- changed operation GET /api/v1/ratings/tracks
- changed operation GET /api/v1/search
- changed operation GET /api/v1/shares
- changed operation GET /api/v1/stats/listening
- changed operation GET /api/v1/tracks
- changed operation GET /api/v1/tracks/random
- changed operation GET /api/v1/tracks/{track_id}/stream
- changed operation GET /api/v1/user-state/imports
- changed operation GET /api/v1/user-state/imports/{plan_id}
- changed operation GET /api/v1/user-state/unresolved
- added schema AdminLogEntry
- added schema AdminLogsPage
- added schema MusicbrainzActiveSyncJob
- added schema MusicbrainzArtist
- added schema MusicbrainzArtistList
- added schema MusicbrainzLinkReleaseRequest
- added schema MusicbrainzLinkReleaseResult
- added schema MusicbrainzMirrorCounts
- added schema MusicbrainzMirrorStatus
- added schema MusicbrainzRelease
- added schema MusicbrainzReleaseList
- added schema MusicbrainzSyncRequest
- added schema MusicbrainzSyncStarted
- added schema PlaybackPresenceUpdate
- changed schema ArtistDetail
- changed schema ArtistEditRequest
- changed schema Capabilities
- changed schema NowPlayingItem
- changed schema PageTrack
- changed schema Playlist
- changed schema ReleaseDetail
- changed schema ReleaseEditRequest

Machine-readable evidence: [`openapi-diff-1.17.0-to-1.18.0.json`](openapi-diff-1.17.0-to-1.18.0.json).

The previous artifact remains recoverable from Git history at the referenced revision; it is not a supported public API version.
