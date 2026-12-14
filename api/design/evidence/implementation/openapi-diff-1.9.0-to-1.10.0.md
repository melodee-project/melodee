# OpenAPI contract comparison

From **1.9.0** (`v1.9.0`) to **1.10.0**.

## Result

**10 functional change(s) detected.**

| Item | Previous | New |
|---|---|---|
| Contract version | 1.9.0 | 1.10.0 |
| Artifact SHA-256 | `41b7668baab7f339999e9e4589806349c1ab93665ee6399100293373361a4e3c` | `ca705e1af918d2ac043e58443881469fce0233322c38fb42e70a0f69b973868e` |
| Artifact bytes | 798,784 | 811,777 |
| Paths | 234 | 236 |
| Operations | 287 | 289 |
| Administrative operations | 126 | 126 |
| Functional SHA-256 | `d6a6f61a6b73f3fce3d1ac056b343ebc9409e38c69af3048661421076cd72d9f` | `c616beafa4e65f363edc26bd746d4240cbf62e5c65e58d03e268c95e3341956d` |

## Expected release-metadata changes

- `info.description`
- `info.version`
- `x-melodee-contract-provenance`

## Functional changes

- added operation GET /api/v1/favorites/releases
- added operation GET /api/v1/profile/avatar
- changed operation GET /api/v1/artworks/{owner_kind}/{owner_id}
- changed operation GET /api/v1/tracks/random
- changed schema Capabilities
- changed schema PlaylistEntry
- changed schema PortableTrackRef
- changed schema Principal
- changed schema RecentTrack
- changed schema Track

Machine-readable evidence: [`openapi-diff-1.9.0-to-1.10.0.json`](openapi-diff-1.9.0-to-1.10.0.json).

The previous artifact remains recoverable from Git history at the referenced revision; it is not a supported public API version.
