# OpenAPI contract comparison

From **1.20.2** (`v1.20.2`) to **1.21.0**.

## Result

**5 functional change(s) detected.**

| Item | Previous | New |
|---|---|---|
| Contract version | 1.20.2 | 1.21.0 |
| Artifact SHA-256 | `920caa9d4cabb3983df0f601c2219c18189cdc10d0d0adc4caa52c4629c49ead` | `53e3c0f518a3a12d312bcfffd3219ced971483e68ebb2edc1d7a44056f5d93b4` |
| Artifact bytes | 1,229,963 | 1,238,504 |
| Paths | 319 | 320 |
| Operations | 387 | 390 |
| Administrative operations | 216 | 219 |
| Functional SHA-256 | `4469df0ada4e9992111ba90e0c4d063ab88edb936c2a03be45d74e9701dd40bc` | `eb997e948ed48505f23647b73793cc08efdbf6c92b273b3754c3f607d398a1da` |

## Expected release-metadata changes

- `info.description`
- `info.version`
- `x-melodee-contract-provenance`

## Functional changes

- added operation DELETE /api/v1/admin/artists/{artist_id}/aliases/{alias_id}
- added operation GET /api/v1/admin/artists/{artist_id}/aliases
- added operation PATCH /api/v1/admin/artists/{artist_id}/aliases/{alias_id}
- added schema AdminArtistAlias
- added schema AdminArtistAliasPage

Machine-readable evidence: [`openapi-diff-1.20.2-to-1.21.0.json`](openapi-diff-1.20.2-to-1.21.0.json).

The previous artifact remains recoverable from Git history at the referenced revision; it is not a supported public API version.
