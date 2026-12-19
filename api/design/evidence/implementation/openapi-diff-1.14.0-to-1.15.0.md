# OpenAPI contract comparison

From **1.14.0** (`v1.14.0`) to **1.15.0**.

## Result

**25 functional change(s) detected.**

| Item | Previous | New |
|---|---|---|
| Contract version | 1.14.0 | 1.15.0 |
| Artifact SHA-256 | `e1c94b77e850eecb950237bd7ea58475fa6114b6926bc6be4901de0a3fd489a8` | `8845ba3baac4e8615f55b4a8cf24433c73d53b21eb9eaf2246f0d38ea1c949b9` |
| Artifact bytes | 854,202 | 886,753 |
| Paths | 243 | 246 |
| Operations | 297 | 303 |
| Administrative operations | 134 | 134 |
| Functional SHA-256 | `8d92cd6a3adf2b54fc6dcb915be24f162b8c8e27e237cab9518a43fa6a53f02e` | `8af0e1a6f6da69cac8ae9792891bb819c94818beea0ca09a0482c942adc0213e` |

## Expected release-metadata changes

- `info.description`
- `info.version`
- `x-melodee-contract-provenance`

## Functional changes

- added operation DELETE /api/v1/profile/avatar
- added operation GET /api/v1/profile/settings
- added operation GET /api/v1/public/profiles/{identifier}
- added operation GET /api/v1/public/profiles/{identifier}/avatar
- added operation PATCH /api/v1/profile/settings
- added operation POST /api/v1/profile/avatar
- changed operation GET /api/v1/artists
- changed operation GET /api/v1/releases
- changed operation POST /api/v1/admin/artworks/{owner_kind}/{owner_id}
- changed operation POST /api/v1/admin/artworks/{owner_kind}/{owner_id}/fetch
- added schema ProfileSettings
- added schema ProfileSettingsUpdate
- added schema PublicProfile
- added schema PublicProfileActivity
- added schema PublicProfileArtist
- added schema PublicProfileCounts
- added schema PublicProfilePlaylist
- added schema PublicProfileRelease
- added schema PublicProfileStats
- added schema PublicProfileTrack
- changed schema Artist
- changed schema ArtworkFetchRequest
- changed schema PageArtist
- changed schema PageRelease
- changed schema Release

Machine-readable evidence: [`openapi-diff-1.14.0-to-1.15.0.json`](openapi-diff-1.14.0-to-1.15.0.json).

The previous artifact remains recoverable from Git history at the referenced revision; it is not a supported public API version.
