# OpenAPI contract comparison

From **1.13.0** (`v1.13.0`) to **1.14.0**.

## Result

**25 functional change(s) detected.**

| Item | Previous | New |
|---|---|---|
| Contract version | 1.13.0 | 1.14.0 |
| Artifact SHA-256 | `878a2aee90edaae99712b4a678e087bc590cd14649b8f0ebdb94dd78dbab0ae1` | `1c92b65274964af38b63d325e81ae6fe83a28531e59a714b383165b894c9ab9b` |
| Artifact bytes | 849,484 | 883,711 |
| Paths | 242 | 246 |
| Operations | 296 | 303 |
| Administrative operations | 133 | 134 |
| Functional SHA-256 | `d648f90faa454a4c04d48e1eded13ef5731adb5f3c8b933b2ae4ab23b9e6929c` | `6f3d46833e4e92f91e66cd0589bec71b6bde41f3816724c75a2dcbac9afc036e` |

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
- added operation POST /api/v1/admin/storage/inbound/actions
- added operation POST /api/v1/profile/avatar
- changed operation POST /api/v1/admin/artworks/{owner_kind}/{owner_id}
- changed operation POST /api/v1/admin/artworks/{owner_kind}/{owner_id}/fetch
- added schema InboundAction
- added schema InboundActionBody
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
- changed schema ArtworkFetchRequest
- changed schema InboundIngestState
- changed schema InboundLatestScan
- changed schema Release

Machine-readable evidence: [`openapi-diff-1.13.0-to-1.14.0.json`](openapi-diff-1.13.0-to-1.14.0.json).

The previous artifact remains recoverable from Git history at the referenced revision; it is not a supported public API version.
